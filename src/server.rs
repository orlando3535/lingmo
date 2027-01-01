use std::collections::HashMap;
use std::fs;
use std::sync::Arc;
use std::thread;

use serde_json::{json, Value as JsonValue};
use tiny_http::{Header, Request, Response, Server, StatusCode};

use crate::builtins;
use crate::examples;
use crate::export::export_mesh;
use crate::loader::find_package_root;
use crate::model::{build_model, BuildOptions, Mesh, ModelSuccess};
use crate::render::{encode_png, render_png, render_turntable, RenderOptions};
use crate::store::Store;
use crate::value::Value;

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("valid header")
}

fn send(
    request: Request,
    status: u16,
    content_type: &str,
    data: Vec<u8>,
    extra_headers: Vec<(String, String)>,
) {
    let mut response = Response::from_data(data).with_status_code(StatusCode(status));
    response.add_header(header("Content-Type", content_type));
    response.add_header(header("Access-Control-Allow-Origin", "*"));
    response.add_header(header("Access-Control-Allow-Methods", "GET, POST, OPTIONS"));
    response.add_header(header("Access-Control-Allow-Headers", "Content-Type"));
    response.add_header(header("Cache-Control", "no-store"));
    for (name, value) in extra_headers {
        response.add_header(header(&name, &value));
    }
    if let Err(err) = request.respond(response) {
        eprintln!("[lingmo] failed to send response: {err}");
    }
}

fn send_json(request: Request, status: u16, value: &JsonValue) {
    let data = serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec());
    send(
        request,
        status,
        "application/json; charset=utf-8",
        data,
        vec![],
    );
}

fn send_error(request: Request, status: u16, code: &str, message: &str) {
    send_json(
        request,
        status,
        &json!({ "ok": false, "errors": [{ "code": code, "message": message }] }),
    );
}

fn parse_query(query: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(key.to_string(), value.to_string());
    }
    map
}

fn read_manual() -> Option<String> {
    let root = find_package_root();
    fs::read_to_string(root.join("docs").join("ai-manual.md")).ok()
}

fn mesh_json(mesh: &Mesh) -> JsonValue {
    json!({
        "positions": mesh.positions,
        "indices": mesh.indices,
        "normals": mesh.normals,
        "vertexCount": mesh.vertex_count(),
        "triangleCount": mesh.triangle_count(),
    })
}

fn handle_request(mut request: Request, store: Arc<Store>) {
    let method = request.method().as_str().to_ascii_uppercase();
    let raw_url = request.url().to_string();
    let (path, query) = raw_url
        .split_once('?')
        .map(|(p, q)| (p, q))
        .unwrap_or((raw_url.as_str(), ""));
    let params = parse_query(query);

    if method == "OPTIONS" {
        send(request, 204, "text/plain", Vec::new(), vec![]);
        return;
    }

    if method == "GET" && path == "/api/health" {
        send_json(
            request,
            200,
            &json!({
                "ok": true,
                "name": "lingmo",
                "version": crate::VERSION,
                "kernel": crate::model::kernel_version_string(),
                "kernelName": crate::model::selected_kernel().name(),
                "supportsStep": crate::model::selected_kernel().supports_step(),
                "runtimes": { "rust": true, "engine": "lingmo-rust" },
            }),
        );
        return;
    }

    if method == "GET" && path == "/api/capabilities" {
        send_json(request, 200, &builtins::capabilities());
        return;
    }

    if method == "GET" && path == "/api/manual" {
        match read_manual() {
            Some(text) => send(
                request,
                200,
                "text/markdown; charset=utf-8",
                text.into_bytes(),
                vec![],
            ),
            None => send_error(request, 404, "NO_MANUAL", "找不到 docs/ai-manual.md。"),
        }
        return;
    }

    if method == "GET" && path == "/api/examples" {
        let list: Vec<JsonValue> = examples::list_examples()
            .into_iter()
            .map(|ex| json!({ "name": ex.name, "title": ex.title }))
            .collect();
        send_json(request, 200, &json!({ "ok": true, "examples": list }));
        return;
    }

    if method == "GET" && path.starts_with("/api/examples/") {
        let name = path.trim_start_matches("/api/examples/");
        match examples::get_example(name) {
            Some(ex) => send_json(
                request,
                200,
                &json!({ "ok": true, "name": ex.name, "title": ex.title, "source": ex.source }),
            ),
            None => send_error(request, 404, "NO_EXAMPLE", "找不到这个示例。"),
        }
        return;
    }

    if method == "POST" && path == "/api/run" {
        let mut body = String::new();
        if let Err(err) = request.as_reader().read_to_string(&mut body) {
            send_error(
                request,
                400,
                "BAD_REQUEST",
                &format!("无法读取请求体：{err}"),
            );
            return;
        }
        let parsed: JsonValue = match serde_json::from_str(&body) {
            Ok(value) => value,
            Err(err) => {
                send_error(
                    request,
                    400,
                    "BAD_JSON",
                    &format!("请求体不是合法 JSON：{err}"),
                );
                return;
            }
        };
        let source = parsed
            .get("source")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let mut overrides = HashMap::new();
        if let Some(map) = parsed.get("params").and_then(|v| v.as_object()) {
            for (key, value) in map {
                match Value::from_json(value) {
                    Ok(v) => {
                        overrides.insert(key.clone(), v);
                    }
                    Err(err) => {
                        send_error(request, 400, "PARAMS_INVALID", &err.message);
                        return;
                    }
                }
            }
        }
        let options = BuildOptions {
            source,
            file: None,
            base_dir: None,
            params: overrides,
        };
        match build_model(options) {
            Ok(success) => {
                let result = register_success(&store, success);
                send_json(request, 200, &result);
            }
            Err(failure) => {
                send_json(request, 200, &failure.json);
            }
        }
        return;
    }

    if method == "GET" && path.starts_with("/api/model/") {
        let rest = path.trim_start_matches("/api/model/");
        let mut parts = rest.splitn(2, '/');
        let id = parts.next().unwrap_or("");
        let action = parts.next().unwrap_or("");
        let Some(entry) = store.get(id) else {
            send_error(
                request,
                404,
                "MODEL_NOT_FOUND",
                "模型已过期或不存在，请重新运行。",
            );
            return;
        };
        match action {
            "mesh" => {
                send_json(request, 200, &mesh_json(&entry.mesh));
            }
            "render" => {
                let view = params
                    .get("view")
                    .cloned()
                    .unwrap_or_else(|| "iso".to_string());
                let sheet = params
                    .get("sheet")
                    .map(|v| v == "1" || v == "true")
                    .unwrap_or(false)
                    || view == "sheet";
                let turntable = params
                    .get("turntable")
                    .map(|v| v == "1" || v == "true")
                    .unwrap_or(false)
                    || params.contains_key("frames");
                let frames = params
                    .get("frames")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(12)
                    .clamp(3, 72);
                let width = params
                    .get("w")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(if sheet || turntable { 1400 } else { 900 });
                let height = params
                    .get("h")
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or(if sheet || turntable { 1050 } else { 675 });
                let color = params
                    .get("color")
                    .cloned()
                    .or_else(|| {
                        entry
                            .result
                            .get("model")
                            .and_then(|m| m.get("color"))
                            .and_then(|c| c.as_str())
                            .map(|s| s.to_string())
                    })
                    .unwrap_or_else(|| "#5b8def".to_string());
                let views = params
                    .get("views")
                    .map(|v| {
                        v.split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_else(|| {
                        vec![
                            "iso".to_string(),
                            "front".to_string(),
                            "top".to_string(),
                            "right".to_string(),
                        ]
                    });
                let azimuth = params.get("azimuth").and_then(|v| v.parse::<f64>().ok());
                let elevation = params.get("elevation").and_then(|v| v.parse::<f64>().ok());
                let transparent = params
                    .get("transparent")
                    .map(|v| v == "1" || v == "true")
                    .unwrap_or(false);
                let material = params
                    .get("material")
                    .cloned()
                    .unwrap_or_else(|| "product".to_string());
                let environment = params
                    .get("environment")
                    .cloned()
                    .unwrap_or_else(|| "studio".to_string());
                let gradient = params
                    .get("gradient")
                    .map(|v| v != "0" && v != "false")
                    .unwrap_or(true);
                let shadow = params
                    .get("shadow")
                    .map(|v| v != "0" && v != "false")
                    .unwrap_or(true);
                let opts = RenderOptions {
                    view: if view == "sheet" {
                        "iso".to_string()
                    } else if azimuth.is_some() || elevation.is_some() {
                        "custom".to_string()
                    } else {
                        view
                    },
                    width,
                    height,
                    color,
                    views,
                    edges: params
                        .get("edges")
                        .map(|v| v != "0" && v != "false")
                        .unwrap_or(true),
                    azimuth,
                    elevation,
                    transparent,
                    material,
                    environment,
                    gradient,
                    shadow,
                    ..RenderOptions::default()
                };
                if turntable {
                    match render_turntable(&entry.mesh, &opts, frames, elevation.unwrap_or(20.0)) {
                        Ok(result) => match encode_png(
                            result.sheet.width,
                            result.sheet.height,
                            &result.sheet.rgba,
                        ) {
                            Ok(png) => send(request, 200, "image/png", png, vec![]),
                            Err(err) => send_error(request, 500, "PNG_ERROR", &err),
                        },
                        Err(err) => send_error(request, 500, "RENDER_ERROR", &err),
                    }
                } else {
                    match render_png(&entry.mesh, &opts, sheet) {
                        Ok((png, _, _, _)) => send(request, 200, "image/png", png, vec![]),
                        Err(err) => send_error(request, 500, "RENDER_ERROR", &err),
                    }
                }
            }
            "export" => {
                let format = params
                    .get("format")
                    .cloned()
                    .unwrap_or_else(|| "stl".to_string());
                let name = entry
                    .result
                    .get("model")
                    .and_then(|m| m.get("name"))
                    .and_then(|n| n.as_str())
                    .unwrap_or("model");
                if format.eq_ignore_ascii_case("step") {
                    match crate::model::global_engine()
                        .kernel()
                        .export_step(&[&entry.solid])
                    {
                        Ok(data) => {
                            let filename = format!("{name}.step");
                            send(
                                request,
                                200,
                                "model/step",
                                data,
                                vec![(
                                    "Content-Disposition".to_string(),
                                    format!("attachment; filename=\"{filename}\""),
                                )],
                            );
                        }
                        Err(err) => send_error(request, 400, err.code, &err.message),
                    }
                    return;
                }
                if format.eq_ignore_ascii_case("svg") || format.eq_ignore_ascii_case("drawing") {
                    match crate::drawing::drawing_svg(
                        crate::model::global_engine().kernel(),
                        &entry.solid,
                        name,
                        &entry.params,
                    ) {
                        Ok(svg) => {
                            let filename = format!("{name}.svg");
                            send(
                                request,
                                200,
                                "image/svg+xml",
                                svg.into_bytes(),
                                vec![(
                                    "Content-Disposition".to_string(),
                                    format!("attachment; filename=\"{filename}\""),
                                )],
                            );
                        }
                        Err(err) => send_error(request, 400, "EXPORT_ERROR", &err),
                    }
                    return;
                }
                match export_mesh(&entry.mesh, &format, name) {
                    Ok(exported) => {
                        let filename = format!("{name}.{}", exported.extension);
                        send(
                            request,
                            200,
                            exported.mime,
                            exported.data,
                            vec![(
                                "Content-Disposition".to_string(),
                                format!("attachment; filename=\"{filename}\""),
                            )],
                        );
                    }
                    Err(err) => send_error(request, 400, "EXPORT_ERROR", &err),
                }
            }
            _ => send_error(request, 404, "NOT_FOUND", "未知的模型接口。"),
        }
        return;
    }

    send_error(
        request,
        404,
        "NOT_FOUND",
        "接口不存在。LingMo 是无头引擎：请使用 /api/*、CLI 或 MCP；不提供 Web UI。",
    );
}

fn register_success(store: &Store, success: ModelSuccess) -> JsonValue {
    let id = success.id.clone();
    let entry = crate::store::ModelEntry {
        id,
        result: success.result.clone(),
        mesh: success.mesh,
        params: success.params.clone(),
        solid: success.solid,
    };
    store.insert(entry);
    let mut result = success.result;
    let id = result["id"].as_str().unwrap_or("").to_string();
    let mut links = json!({
        "mesh": format!("/api/model/{id}/mesh"),
        "render": format!("/api/model/{id}/render?view=iso"),
        "sheet": format!("/api/model/{id}/render?sheet=1"),
        "svg": format!("/api/model/{id}/export?format=svg"),
        "stl": format!("/api/model/{id}/export?format=stl"),
        "obj": format!("/api/model/{id}/export?format=obj"),
    });
    if crate::model::global_engine().kernel().supports_step() {
        links["step"] = json!(format!("/api/model/{id}/export?format=step"));
    }
    result["links"] = links;
    result
}

pub fn serve(host: &str, port: u16) -> Result<(), String> {
    let addr = format!("{host}:{port}");
    let server = Server::http(&addr).map_err(|e| format!("无法监听 {addr}：{e}"))?;
    let store = Arc::new(Store::new(32));
    println!("LingMo 灵模 v{} — 无头 HTTP API 已启动", crate::VERSION);
    println!("  内核: {}", crate::model::kernel_version_string());
    println!("  API:  http://{addr}/api/health");
    println!("  说明: 无 Web UI；AI 请优先使用 MCP/CLI，程序化客户端使用 /api/*。");
    for request in server.incoming_requests() {
        let store = Arc::clone(&store);
        let _ = thread::Builder::new()
            .name("lingmo-http".to_string())
            .spawn(move || handle_request(request, store));
    }
    Ok(())
}
