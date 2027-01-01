use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use base64::Engine as _;
use serde_json::{json, Value as JsonValue};
use tiny_http::{Header, Request, Response, Server, StatusCode};

use crate::builtins;
use crate::examples;
use crate::export::export_mesh;
use crate::loader::find_package_root;
use crate::model::{build_model, BuildOptions, Mesh, ModelSuccess, PartRange, PartTransform};
use crate::render::{encode_png, render_png, render_turntable, RenderOptions};
use crate::store::Store;
use crate::value::Value;

const UI_INDEX: &str = include_str!("../web/index.html");
const UI_STYLES: &str = include_str!("../web/styles.css");
const UI_APP: &str = include_str!("../web/app.js");
const UI_THREE: &str = include_str!("../web/vendor/three.module.js");
const UI_ORBIT: &str = include_str!("../web/vendor/OrbitControls.js");
const UI_THREE_LICENSE: &str = include_str!("../web/vendor/LICENSE-three.txt");

fn static_asset(path: &str) -> Option<(&'static str, &'static [u8])> {
    match path {
        "/" | "/index.html" => Some(("text/html; charset=utf-8", UI_INDEX.as_bytes())),
        "/styles.css" => Some(("text/css; charset=utf-8", UI_STYLES.as_bytes())),
        "/app.js" => Some(("text/javascript; charset=utf-8", UI_APP.as_bytes())),
        "/vendor/three.module.js" => Some(("text/javascript; charset=utf-8", UI_THREE.as_bytes())),
        "/vendor/OrbitControls.js" => Some(("text/javascript; charset=utf-8", UI_ORBIT.as_bytes())),
        "/vendor/LICENSE-three.txt" => {
            Some(("text/plain; charset=utf-8", UI_THREE_LICENSE.as_bytes()))
        }
        _ => None,
    }
}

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

fn read_json_body(request: &mut Request, limit: usize) -> Result<JsonValue, String> {
    let mut body = String::new();
    request
        .as_reader()
        .read_to_string(&mut body)
        .map_err(|err| format!("无法读取请求体：{err}"))?;
    if body.len() > limit {
        return Err(format!("请求体过大（上限 {limit} 字节）。"));
    }
    serde_json::from_str(&body).map_err(|err| format!("请求体不是合法 JSON：{err}"))
}

fn chat_content(value: &JsonValue) -> String {
    let content = &value["choices"][0]["message"]["content"];
    if let Some(text) = content.as_str() {
        return text.to_string();
    }
    if let Some(parts) = content.as_array() {
        let mut out = String::new();
        for part in parts {
            if let Some(text) = part["text"].as_str() {
                out.push_str(text);
            } else if let Some(text) = part.as_str() {
                out.push_str(text);
            }
        }
        return out;
    }
    String::new()
}

fn parse_part_transforms(value: &JsonValue) -> Result<HashMap<String, PartTransform>, String> {
    let Some(map) = value.as_object() else {
        return Err("partTransforms 必须是按分件名索引的对象。".to_string());
    };
    let mut out = HashMap::new();
    for (name, edit) in map {
        if name.trim().is_empty() {
            return Err("partTransforms 的分件名不能为空。".to_string());
        }
        let Some(edit) = edit.as_object() else {
            return Err(format!("分件 '{name}' 的变换必须是对象。"));
        };
        let vector = |key: &str, default: [f64; 3]| -> Result<[f64; 3], String> {
            let Some(value) = edit.get(key) else {
                return Ok(default);
            };
            let Some(items) = value.as_array() else {
                return Err(format!("分件 '{name}' 的 {key} 必须是 3 个数的数组。"));
            };
            if items.len() != 3 {
                return Err(format!("分件 '{name}' 的 {key} 必须包含 3 个数。"));
            }
            let mut result = [0.0; 3];
            for (axis, item) in items.iter().enumerate() {
                let Some(number) = item.as_f64().filter(|number| number.is_finite()) else {
                    return Err(format!("分件 '{name}' 的 {key} 含非法数字。"));
                };
                result[axis] = number;
            }
            Ok(result)
        };
        let translate = vector("translate", [0.0, 0.0, 0.0])?;
        let rotate = vector("rotate", [0.0, 0.0, 0.0])?;
        let scale = vector("scale", [1.0, 1.0, 1.0])?;
        if scale.iter().any(|value| *value <= 0.0) {
            return Err(format!("分件 '{name}' 的缩放必须是正数。"));
        }
        out.insert(
            name.clone(),
            PartTransform {
                translate,
                rotate,
                scale,
            },
        );
    }
    Ok(out)
}

fn from_workbench(request: &Request) -> bool {
    request.headers().iter().any(|header| {
        header
            .field
            .as_str()
            .as_str()
            .eq_ignore_ascii_case("x-lingmo-ui")
            && header.value.as_str() == "1"
    })
}

fn handle_asset_upload(mut request: Request) {
    const MAX_ASSET_BYTES: usize = 32 * 1024 * 1024;
    if !from_workbench(&request) {
        send_json(
            request,
            403,
            &json!({ "ok": false, "error": "资产上传只接受本地工作台请求（缺少 X-LingMo-UI 头）。" }),
        );
        return;
    }
    let parsed = match read_json_body(&mut request, 48_000_000) {
        Ok(value) => value,
        Err(message) => {
            send_json(request, 400, &json!({ "ok": false, "error": message }));
            return;
        }
    };
    let raw_name = parsed["name"].as_str().unwrap_or("asset");
    let Some(encoded) = parsed["data"].as_str() else {
        send_json(
            request,
            400,
            &json!({ "ok": false, "error": "缺少 base64 编码的 data 字段。" }),
        );
        return;
    };
    let bytes = match base64::engine::general_purpose::STANDARD.decode(encoded) {
        Ok(bytes) => bytes,
        Err(error) => {
            send_json(
                request,
                400,
                &json!({ "ok": false, "error": format!("资产数据不是合法 base64：{error}") }),
            );
            return;
        }
    };
    if bytes.is_empty() {
        send_json(
            request,
            400,
            &json!({ "ok": false, "error": "资产文件为空。" }),
        );
        return;
    }
    if bytes.len() > MAX_ASSET_BYTES {
        send_json(
            request,
            413,
            &json!({ "ok": false, "error": "资产文件超过 32 MB 上限。" }),
        );
        return;
    }
    let (stem, extension) = match safe_asset_name(raw_name) {
        Ok(value) => value,
        Err(message) => {
            send_json(request, 400, &json!({ "ok": false, "error": message }));
            return;
        }
    };
    let uploads = find_package_root().join("out").join("uploads");
    if let Err(error) = fs::create_dir_all(&uploads) {
        send_json(
            request,
            500,
            &json!({ "ok": false, "error": format!("无法创建上传目录：{error}") }),
        );
        return;
    }
    let mut candidate = uploads.join(format!("{stem}.{extension}"));
    let mut suffix = 2u32;
    while candidate.exists() {
        candidate = uploads.join(format!("{stem}-{suffix}.{extension}"));
        suffix += 1;
    }
    if let Err(error) = fs::write(&candidate, &bytes) {
        send_json(
            request,
            500,
            &json!({ "ok": false, "error": format!("写入资产失败：{error}") }),
        );
        return;
    }
    let stored_name = candidate
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("asset");
    send_json(
        request,
        200,
        &json!({
            "ok": true,
            "name": stored_name,
            "path": format!("out/uploads/{stored_name}"),
            "kind": extension,
            "bytes": bytes.len()
        }),
    );
}

fn safe_asset_name(raw: &str) -> Result<(String, String), String> {
    let file_name = raw
        .rsplit(|character| character == '/' || character == '\\')
        .next()
        .unwrap_or(raw);
    let path = Path::new(file_name);
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if extension != "glb" && extension != "obj" {
        return Err("工作台只支持上传 .glb 或 .obj 网格资产。".to_string());
    }
    let safe_stem: String = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("asset")
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                character
            } else {
                '_'
            }
        })
        .collect();
    let mut safe_stem = if safe_stem.trim_matches('_').is_empty() {
        "asset".to_string()
    } else {
        safe_stem
    };
    if safe_stem.len() > 80 {
        safe_stem.truncate(80);
    }
    Ok((safe_stem, extension))
}

fn handle_ai_chat(mut request: Request) {
    if !from_workbench(&request) {
        send_json(
            request,
            403,
            &json!({ "ok": false, "error": "AI 代理只接受本地工作台请求（缺少 X-LingMo-UI 头）。" }),
        );
        return;
    }
    let parsed = match read_json_body(&mut request, 2_000_000) {
        Ok(value) => value,
        Err(message) => {
            send_json(request, 400, &json!({ "ok": false, "error": message }));
            return;
        }
    };
    let base_url = parsed["baseUrl"].as_str().unwrap_or("").trim().to_string();
    let model = parsed["model"].as_str().unwrap_or("").trim().to_string();
    let api_key = parsed["apiKey"].as_str().unwrap_or("");
    let messages = parsed["messages"].clone();
    let temperature = parsed["temperature"]
        .as_f64()
        .unwrap_or(0.2)
        .clamp(0.0, 2.0);
    if base_url.is_empty()
        || model.is_empty()
        || !messages.as_array().is_some_and(|v| !v.is_empty())
    {
        send_json(
            request,
            400,
            &json!({ "ok": false, "error": "AI 请求需要 baseUrl、model 和非空 messages。" }),
        );
        return;
    }
    if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
        send_json(
            request,
            400,
            &json!({ "ok": false, "error": "Base URL 必须以 http:// 或 https:// 开头。" }),
        );
        return;
    }
    let endpoint = if base_url
        .trim_end_matches('/')
        .ends_with("/chat/completions")
    {
        base_url.trim_end_matches('/').to_string()
    } else {
        format!("{}/chat/completions", base_url.trim_end_matches('/'))
    };
    let payload = json!({
        "model": model,
        "messages": messages,
        "temperature": temperature,
        "stream": false,
    });
    let mut builder = ureq::post(&endpoint)
        .timeout(Duration::from_secs(120))
        .set("Content-Type", "application/json");
    if !api_key.is_empty() {
        builder = builder.set("Authorization", &format!("Bearer {api_key}"));
    }
    match builder.send_json(payload) {
        Ok(response) => match response.into_json::<JsonValue>() {
            Ok(value) => {
                let content = chat_content(&value);
                if content.trim().is_empty() {
                    send_json(
                        request,
                        502,
                        &json!({ "ok": false, "error": "上游模型返回了空内容或无法识别的响应结构。" }),
                    );
                } else {
                    let returned_model = value["model"].as_str().unwrap_or(&model).to_string();
                    send_json(
                        request,
                        200,
                        &json!({ "ok": true, "content": content, "model": returned_model }),
                    );
                }
            }
            Err(err) => send_json(
                request,
                502,
                &json!({ "ok": false, "error": format!("上游响应不是合法 JSON：{err}") }),
            ),
        },
        Err(ureq::Error::Status(code, response)) => {
            let body = response.into_string().unwrap_or_default();
            let message = serde_json::from_str::<JsonValue>(&body)
                .ok()
                .and_then(|value| {
                    value["error"]["message"]
                        .as_str()
                        .or_else(|| value["message"].as_str())
                        .map(|text| text.to_string())
                })
                .unwrap_or_else(|| {
                    if body.is_empty() {
                        format!("上游返回 HTTP {code}")
                    } else {
                        body.chars().take(500).collect()
                    }
                });
            send_json(
                request,
                502,
                &json!({ "ok": false, "error": format!("上游模型返回 HTTP {code}：{message}") }),
            );
        }
        Err(err) => send_json(
            request,
            502,
            &json!({ "ok": false, "error": format!("无法连接上游模型：{err}") }),
        ),
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                out.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        if bytes[index] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[index]);
        }
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query(query: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(percent_decode(key), percent_decode(value));
    }
    map
}

fn read_manual() -> Option<String> {
    let root = find_package_root();
    fs::read_to_string(root.join("docs").join("ai-manual.md")).ok()
}

fn mesh_json(mesh: &Mesh, part_ranges: &[PartRange]) -> JsonValue {
    json!({
        "positions": mesh.positions,
        "indices": mesh.indices,
        "normals": mesh.normals,
        "colors": mesh.colors,
        "materials": mesh.materials,
        "materialPalette": mesh.material_palette,
        "vertexCount": mesh.vertex_count(),
        "triangleCount": mesh.triangle_count(),
        "partRanges": part_ranges.iter().map(|range| json!({
            "vertexStart": range.vertex_start,
            "vertexCount": range.vertex_count,
            "indexStart": range.index_start,
            "indexCount": range.index_count,
        })).collect::<Vec<_>>(),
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

    if method == "GET" {
        if let Some((content_type, data)) = static_asset(path) {
            send(request, 200, content_type, data.to_vec(), vec![]);
            return;
        }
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

    if method == "POST" && path == "/api/assets" {
        handle_asset_upload(request);
        return;
    }

    if method == "POST" && path == "/api/ai/chat" {
        handle_ai_chat(request);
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
        let part_transforms = match parsed.get("partTransforms") {
            Some(value) => match parse_part_transforms(value) {
                Ok(transforms) => transforms,
                Err(message) => {
                    send_error(request, 400, "PART_TRANSFORM_INVALID", &message);
                    return;
                }
            },
            None => HashMap::new(),
        };
        let options = BuildOptions {
            source,
            file: None,
            base_dir: None,
            params: overrides,
            part_transforms,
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
                send_json(request, 200, &mesh_json(&entry.mesh, &entry.part_ranges));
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
                    let Some(solid) = entry.solid.as_ref() else {
                        send_error(
                            request,
                            400,
                            "STEP_UNSUPPORTED",
                            "场景包含 OBJ 网格资产，没有 B-rep 实体；STEP 导出只支持 CAD 实体。",
                        );
                        return;
                    };
                    match crate::model::global_engine().kernel().export_step(&[solid]) {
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
                    let Some(solid) = entry.solid.as_ref() else {
                        send_error(
                            request,
                            400,
                            "DRAWING_UNSUPPORTED",
                            "场景包含 OBJ 网格资产，没有 B-rep 实体；工程图 SVG 导出只支持 CAD 实体。",
                        );
                        return;
                    };
                    match crate::drawing::drawing_svg(
                        crate::model::global_engine().kernel(),
                        solid,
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
        "接口不存在。请访问 / 打开 LingMo CG 工作台，或使用 /api/*、CLI 或 MCP。",
    );
}

fn register_success(store: &Store, success: ModelSuccess) -> JsonValue {
    let id = success.id.clone();
    let has_solid = success.solid.is_some();
    let entry = crate::store::ModelEntry {
        id,
        result: success.result.clone(),
        mesh: success.mesh,
        params: success.params.clone(),
        solid: success.solid,
        part_ranges: success.part_ranges,
    };
    store.insert(entry);
    let mut result = success.result;
    let id = result["id"].as_str().unwrap_or("").to_string();
    let mut links = json!({
        "mesh": format!("/api/model/{id}/mesh"),
        "render": format!("/api/model/{id}/render?view=iso"),
        "sheet": format!("/api/model/{id}/render?sheet=1"),
        "stl": format!("/api/model/{id}/export?format=stl"),
        "obj": format!("/api/model/{id}/export?format=obj"),
        "glb": format!("/api/model/{id}/export?format=glb"),
    });
    if has_solid {
        links["svg"] = json!(format!("/api/model/{id}/export?format=svg"));
        if crate::model::global_engine().kernel().supports_step() {
            links["step"] = json!(format!("/api/model/{id}/export?format=step"));
        }
    }
    result["links"] = links;
    result
}

pub fn serve(host: &str, port: u16) -> Result<(), String> {
    let addr = format!("{host}:{port}");
    let server = Server::http(&addr).map_err(|e| format!("无法监听 {addr}：{e}"))?;
    let store = Arc::new(Store::new(32));
    println!(
        "LingMo 灵模 v{} — CG 工作台与 HTTP API 已启动",
        crate::VERSION
    );
    println!("  内核: {}", crate::model::kernel_version_string());
    println!("  工作台: http://{addr}/");
    println!("  API:    http://{addr}/api/health");
    println!("  说明: 浏览器打开工作台；AI 可继续使用 MCP/CLI，程序化客户端使用 /api/*。");
    for request in server.incoming_requests() {
        let store = Arc::clone(&store);
        let _ = thread::Builder::new()
            .name("lingmo-http".to_string())
            .spawn(move || handle_request(request, store));
    }
    Ok(())
}
