use std::collections::HashMap;
use std::fs;
use std::io::{self, BufRead, Write};

use base64::Engine as _;
use serde_json::{json, Value as JsonValue};

use crate::builtins;
use crate::examples;
use crate::export::{export_mesh, Exported};
use crate::loader::{find_package_root, MAX_SOURCE_BYTES};
use crate::model::{build_model, BuildOptions, ModelFailure, ModelSuccess};
use crate::render::{encode_png, render_png, render_turntable, RenderOptions};
use crate::value::Value;

struct Session {
    source: Option<String>,
    params: HashMap<String, Value>,
    last: Option<ModelSuccess>,
}

impl Session {
    fn new() -> Self {
        Self {
            source: None,
            params: HashMap::new(),
            last: None,
        }
    }
}

fn parse_params(value: Option<&JsonValue>) -> Result<HashMap<String, Value>, String> {
    let mut map = HashMap::new();
    let Some(value) = value else {
        return Ok(map);
    };
    let Some(obj) = value.as_object() else {
        return Err("params 必须是一个对象。".to_string());
    };
    for (key, raw) in obj {
        map.insert(key.clone(), Value::from_json(raw).map_err(|e| e.message)?);
    }
    Ok(map)
}

fn failure_missing_source() -> ModelFailure {
    ModelFailure {
        json: json!({
            "ok": false,
            "errors": [{
                "code": "NO_SOURCE",
                "message": "还没有当前模型源码。",
                "hint": "先调用 ling_run 并提供 source，或者调用 ling_examples 获取示例。"
            }]
        }),
    }
}

/// Build the session's current source. Source and params are only committed on
/// success; source is remembered even on failure so it can be corrected.
fn execute_build(
    session: &mut Session,
    source: Option<String>,
    params: Option<HashMap<String, Value>>,
    replace_params: bool,
) -> Result<(), ModelFailure> {
    if let Some(source) = &source {
        if source.len() > MAX_SOURCE_BYTES {
            return Err(ModelFailure {
                json: json!({
                    "ok": false,
                    "errors": [{
                        "code": "SOURCE_TOO_LARGE",
                        "message": format!("源码超过 {MAX_SOURCE_BYTES} 字节。"),
                        "hint": "请把可复用组件放进库文件。"
                    }]
                }),
            });
        }
        session.source = Some(source.clone());
    }
    let Some(current_source) = session.source.clone() else {
        return Err(failure_missing_source());
    };
    let previous_params = session.params.clone();
    if let Some(new_params) = params {
        if replace_params {
            session.params = new_params;
        } else {
            for (key, value) in new_params {
                session.params.insert(key, value);
            }
        }
    }
    let result = build_model(BuildOptions {
        source: Some(current_source),
        file: None,
        base_dir: None,
        params: session.params.clone(),
        part_transforms: HashMap::new(),
    });
    match result {
        Ok(success) => {
            session.last = Some(success);
            Ok(())
        }
        Err(failure) => {
            session.params = previous_params;
            session.last = None;
            Err(failure)
        }
    }
}

fn current_summary(session: &Session) -> JsonValue {
    match &session.last {
        Some(success) => {
            let mut out = json!({
                "ok": true,
                "id": success.id,
                "model": success.result["model"],
                "kernel": success.result["kernel"],
                "timing": success.result["timing"],
                "irVersion": success.result["irVersion"],
            });
            if let Some(model) = success.result.get("model") {
                out["warnings"] = model.get("warnings").cloned().unwrap_or_else(|| json!([]));
            }
            out
        }
        None => {
            json!({ "ok": false, "errors": [{ "code": "NO_MODEL", "message": "还没有成功构建的模型。" }] })
        }
    }
}

#[derive(Clone)]
struct RenderRequest {
    view: String,
    width: usize,
    height: usize,
    sheet: bool,
    render: bool,
    transparent: bool,
    material: String,
    environment: String,
    gradient: bool,
    shadow: bool,
    turntable: bool,
    frames: usize,
    azimuth: Option<f64>,
    elevation: Option<f64>,
}

impl Default for RenderRequest {
    fn default() -> Self {
        Self {
            view: "iso".to_string(),
            width: 900,
            height: 675,
            sheet: false,
            render: true,
            transparent: false,
            material: "product".to_string(),
            environment: "studio".to_string(),
            gradient: true,
            shadow: true,
            turntable: false,
            frames: 12,
            azimuth: None,
            elevation: None,
        }
    }
}

fn render_current(session: &Session, request: &RenderRequest) -> Result<Vec<u8>, String> {
    let Some(success) = &session.last else {
        return Err("还没有成功构建的模型。先调用 ling_run。".to_string());
    };
    let color = success
        .result
        .get("model")
        .and_then(|m| m.get("color"))
        .and_then(|c| c.as_str())
        .unwrap_or("#5b8def")
        .to_string();
    let mut options = RenderOptions {
        width: request.width,
        height: request.height,
        color,
        material: request.material.clone(),
        environment: request.environment.clone(),
        gradient: request.gradient,
        shadow: request.shadow,
        transparent: request.transparent,
        azimuth: request.azimuth,
        elevation: request.elevation,
        ..RenderOptions::default()
    };
    if request.turntable {
        options.view = "custom".to_string();
        let result = render_turntable(
            &success.mesh,
            &options,
            request.frames,
            request.elevation.unwrap_or(20.0),
        )?;
        return encode_png(result.sheet.width, result.sheet.height, &result.sheet.rgba);
    }
    options.view = if request.sheet {
        "iso".to_string()
    } else if request.azimuth.is_some() || request.elevation.is_some() {
        "custom".to_string()
    } else {
        request.view.clone()
    };
    let (png, _, _, _) = render_png(&success.mesh, &options, request.sheet)?;
    Ok(png)
}

fn text_content(text: impl Into<String>) -> JsonValue {
    json!({ "type": "text", "text": text.into() })
}

fn image_content(png: &[u8]) -> JsonValue {
    json!({
        "type": "image",
        "data": base64::engine::general_purpose::STANDARD.encode(png),
        "mimeType": "image/png",
    })
}

fn tool_success(session: &Session, render: bool) -> JsonValue {
    let mut content = vec![text_content(
        serde_json::to_string_pretty(&current_summary(session))
            .unwrap_or_else(|_| "{}".to_string()),
    )];
    if render {
        let mut request = RenderRequest::default();
        request.render = false;
        if let Ok(png) = render_current(session, &request) {
            content.push(image_content(&png));
        }
    }
    json!({ "content": content, "isError": false })
}

fn tool_failure(failure: &ModelFailure) -> JsonValue {
    let text = serde_json::to_string_pretty(&failure.json).unwrap_or_else(|_| "{}".to_string());
    json!({
        "content": [text_content(text)],
        "isError": true
    })
}

fn tool_text(text: impl Into<String>, is_error: bool) -> JsonValue {
    json!({
        "content": [text_content(text)],
        "isError": is_error
    })
}

fn tool_image(image: Vec<u8>, text: JsonValue) -> JsonValue {
    let mut content = vec![text_content(
        serde_json::to_string_pretty(&text).unwrap_or_else(|_| "{}".to_string()),
    )];
    content.push(image_content(&image));
    json!({ "content": content, "isError": false })
}

fn parse_render_args(args: &JsonValue) -> RenderRequest {
    let view = args
        .get("view")
        .and_then(|v| v.as_str())
        .unwrap_or("iso")
        .to_string();
    let sheet = args.get("sheet").and_then(|v| v.as_bool()).unwrap_or(false) || view == "sheet";
    let turntable = args
        .get("turntable")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        || args.get("frames").is_some();
    let frames = args
        .get("frames")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(12)
        .clamp(3, 72);
    let width = args
        .get("width")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(if sheet || turntable { 1400 } else { 900 })
        .clamp(64, 2400);
    let height = args
        .get("height")
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(if sheet || turntable { 1050 } else { 675 })
        .clamp(64, 2400);
    let render = args.get("render").and_then(|v| v.as_bool()).unwrap_or(true);
    let transparent = args
        .get("transparent")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let material = args
        .get("material")
        .and_then(|v| v.as_str())
        .unwrap_or("product")
        .to_string();
    let environment = args
        .get("environment")
        .and_then(|v| v.as_str())
        .unwrap_or("studio")
        .to_string();
    let gradient = args
        .get("gradient")
        .and_then(|v| v.as_bool())
        .unwrap_or(true);
    let shadow = args.get("shadow").and_then(|v| v.as_bool()).unwrap_or(true);
    let azimuth = args.get("azimuth").and_then(|v| v.as_f64());
    let elevation = args.get("elevation").and_then(|v| v.as_f64());
    RenderRequest {
        view,
        width,
        height,
        sheet,
        render,
        transparent,
        material,
        environment,
        gradient,
        shadow,
        turntable,
        frames,
        azimuth,
        elevation,
    }
}

fn tool_run(session: &mut Session, args: &JsonValue) -> JsonValue {
    let source = args
        .get("source")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let params = match parse_params(args.get("params")) {
        Ok(params) => params,
        Err(err) => return tool_text(err, true),
    };
    let request = parse_render_args(args);
    if source.is_some() {
        let params = if args.get("params").is_some() {
            Some(params)
        } else {
            Some(HashMap::new())
        };
        if let Err(failure) = execute_build(session, source, params, true) {
            return tool_failure(&failure);
        }
    } else {
        let params = if args.get("params").is_some() {
            Some(params)
        } else {
            None
        };
        if let Err(failure) = execute_build(session, None, params, false) {
            return tool_failure(&failure);
        }
    }
    if request.render {
        match render_current(session, &request) {
            Ok(png) => tool_image(png, current_summary(session)),
            Err(_) => tool_success(session, false),
        }
    } else {
        tool_success(session, false)
    }
}

fn tool_set(session: &mut Session, args: &JsonValue) -> JsonValue {
    let params = match parse_params(args.get("params")) {
        Ok(params) => params,
        Err(err) => return tool_text(err, true),
    };
    if params.is_empty() {
        return tool_text(
            "ling_set 需要 params，例如 {\"w\": 120}；也可以加 replace:true 来替换全部参数。",
            true,
        );
    }
    let replace = args
        .get("replace")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    if let Err(failure) = execute_build(session, None, Some(params), replace) {
        return tool_failure(&failure);
    }
    let request = parse_render_args(args);
    if request.render {
        match render_current(session, &request) {
            Ok(png) => tool_image(png, current_summary(session)),
            Err(_) => tool_success(session, false),
        }
    } else {
        tool_success(session, false)
    }
}

fn tool_render(session: &mut Session, args: &JsonValue) -> JsonValue {
    let source = args
        .get("source")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    let params = match parse_params(args.get("params")) {
        Ok(params) => params,
        Err(err) => return tool_text(err, true),
    };
    if source.is_some() {
        let params = if args.get("params").is_some() {
            Some(params)
        } else {
            Some(HashMap::new())
        };
        if let Err(failure) = execute_build(session, source, params, true) {
            return tool_failure(&failure);
        }
    } else if session.last.is_none() {
        if let Err(failure) = execute_build(session, None, None, false) {
            return tool_failure(&failure);
        }
    }
    let request = parse_render_args(args);
    match render_current(session, &request) {
        Ok(png) => {
            let meta = json!({
                "ok": true,
                "id": session.last.as_ref().map(|s| s.id.clone()),
                "view": request.view,
                "width": request.width,
                "height": request.height,
                "sheet": request.sheet,
                "turntable": request.turntable,
                "frames": request.frames,
                "transparent": request.transparent,
                "material": request.material,
                "environment": request.environment,
                "gradient": request.gradient,
                "shadow": request.shadow,
                "azimuth": request.azimuth,
                "elevation": request.elevation,
            });
            tool_image(png, meta)
        }
        Err(err) => tool_text(err, true),
    }
}

fn sanitize_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "model".to_string()
    } else {
        cleaned
    }
}

fn tool_export(session: &mut Session, args: &JsonValue) -> JsonValue {
    let source = args
        .get("source")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    if source.is_some() {
        if let Err(failure) = execute_build(session, source, Some(HashMap::new()), true) {
            return tool_failure(&failure);
        }
    } else if session.last.is_none() {
        if let Err(failure) = execute_build(session, None, None, false) {
            return tool_failure(&failure);
        }
    }
    let Some(success) = &session.last else {
        return tool_text("还没有成功构建的模型。", true);
    };
    let format = args
        .get("format")
        .and_then(|v| v.as_str())
        .unwrap_or("stl")
        .to_string();
    let model_name = success
        .result
        .get("model")
        .and_then(|m| m.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or("model");
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .map(sanitize_name)
        .unwrap_or_else(|| sanitize_name(model_name));
    let exported = if format.eq_ignore_ascii_case("step") {
        match success.solid.as_ref() {
            Some(solid) => match crate::model::global_engine().export_step(&[solid]) {
                Ok(data) => Exported {
                    data,
                    mime: "model/step",
                    extension: "step",
                },
                Err(err) => return tool_text(err.message, true),
            },
            None => {
                return tool_text(
                    "场景包含 OBJ 网格资产，没有 B-rep 实体；STEP 导出只支持 CAD 实体。"
                        .to_string(),
                    true,
                )
            }
        }
    } else if format.eq_ignore_ascii_case("svg") || format.eq_ignore_ascii_case("drawing") {
        match success.solid.as_ref() {
            Some(solid) => match crate::drawing::drawing_svg(
                crate::model::global_engine().kernel(),
                solid,
                &name,
                &success.params,
            ) {
                Ok(svg) => Exported {
                    data: svg.into_bytes(),
                    mime: "image/svg+xml",
                    extension: "svg",
                },
                Err(err) => return tool_text(err, true),
            },
            None => {
                return tool_text(
                    "场景包含 OBJ 网格资产，没有 B-rep 实体；工程图 SVG 导出只支持 CAD 实体。"
                        .to_string(),
                    true,
                )
            }
        }
    } else {
        match export_mesh(&success.mesh, &format, &name) {
            Ok(e) => e,
            Err(err) => return tool_text(err, true),
        }
    };
    let root = find_package_root();
    let out_dir = root.join("out");
    if let Err(err) = fs::create_dir_all(&out_dir) {
        return tool_text(format!("无法创建输出目录：{err}"), true);
    }
    let path = out_dir.join(format!("{name}.{}", exported.extension));
    if let Err(err) = fs::write(&path, &exported.data) {
        return tool_text(format!("写入导出文件失败：{err}"), true);
    }
    tool_text(
        serde_json::to_string_pretty(&json!({
            "ok": true,
            "format": format,
            "bytes": exported.data.len(),
            "path": path.to_string_lossy(),
            "hint": "文件已写入 LingMo 的 out 目录。"
        }))
        .unwrap_or_else(|_| "{}".to_string()),
        false,
    )
}

fn tool_examples(args: &JsonValue) -> JsonValue {
    if let Some(name) = args.get("name").and_then(|v| v.as_str()) {
        match examples::get_example(name) {
            Some(ex) => tool_text(
                serde_json::to_string_pretty(&json!({
                    "ok": true,
                    "name": ex.name,
                    "title": ex.title,
                    "source": ex.source,
                }))
                .unwrap_or_else(|_| "{}".to_string()),
                false,
            ),
            None => tool_text(format!("找不到示例 '{name}'。"), true),
        }
    } else {
        let list: Vec<JsonValue> = examples::list_examples()
            .into_iter()
            .map(|ex| json!({ "name": ex.name, "title": ex.title }))
            .collect();
        tool_text(
            serde_json::to_string_pretty(&json!({ "ok": true, "examples": list }))
                .unwrap_or_else(|_| "{}".to_string()),
            false,
        )
    }
}

fn tool_manual() -> JsonValue {
    match fs::read_to_string(find_package_root().join("docs").join("ai-manual.md")) {
        Ok(text) => tool_text(text, false),
        Err(err) => tool_text(format!("找不到 docs/ai-manual.md：{err}"), true),
    }
}

fn tool_capabilities() -> JsonValue {
    tool_text(
        serde_json::to_string_pretty(&builtins::capabilities())
            .unwrap_or_else(|_| "{}".to_string()),
        false,
    )
}

fn call_tool(session: &mut Session, name: &str, args: &JsonValue) -> JsonValue {
    match name {
        "ling_run" => tool_run(session, args),
        "ling_set" => tool_set(session, args),
        "ling_render" => tool_render(session, args),
        "ling_export" => tool_export(session, args),
        "ling_examples" => tool_examples(args),
        "ling_manual" => tool_manual(),
        "ling_capabilities" => tool_capabilities(),
        other => tool_text(format!("未知工具 '{other}'。"), true),
    }
}

fn tools_list() -> JsonValue {
    json!({
        "tools": [
            {
                "name": "ling_manual",
                "description": "读取 Ling 建模语言的 AI 速查手册。第一次使用建模引擎时先读它。",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "ling_capabilities",
                "description": "列出全部 Ling 操作、签名、别名与约定。",
                "inputSchema": { "type": "object", "properties": {} }
            },
            {
                "name": "ling_examples",
                "description": "列出内置示例；提供 name 时返回该示例的完整 Ling 源码。",
                "inputSchema": {
                    "type": "object",
                    "properties": { "name": { "type": "string", "description": "示例文件名（不带 .ling）" } }
                }
            },
            {
                "name": "ling_run",
                "description": "构建/修改模型。提供 source 时用 Ling 源码新建模型；省略 source 时重跑当前模型。params 可覆盖模型参数。成功时返回指标并附渲染图（默认 ISO；可选 turntable 生成 360° 拼图），失败时返回结构化错误、提示和代码片段。",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "source": { "type": "string", "description": "完整 Ling 源代码，例如 (part \"box\" (box [10 20 30]))" },
                        "params": { "type": "object", "description": "参数覆盖，例如 {\"w\": 120}", "additionalProperties": true },
                        "render": { "type": "boolean", "description": "是否返回渲染图，默认 true" },
                        "view": { "type": "string", "description": "iso/front/right/top 等，默认 iso" },
                        "width": { "type": "integer", "description": "渲染宽度；turntable/sheet 时为拼图宽度" },
                        "height": { "type": "integer", "description": "渲染高度；turntable/sheet 时为拼图高度" },
                        "sheet": { "type": "boolean", "description": "是否输出四视图拼图" },
                        "turntable": { "type": "boolean", "description": "是否输出 360° 转台拼图" },
                        "frames": { "type": "integer", "description": "转台帧数，默认 12，范围 3..72" },
                        "elevation": { "type": "number", "description": "相机仰角（度），turntable 默认 20" },
                        "azimuth": { "type": "number", "description": "自定义相机水平方位角（度）" },
                        "transparent": { "type": "boolean", "description": "透明背景" },
                        "material": { "type": "string", "description": "渲染材质：product/plastic、matte、metal、chrome、rubber、glossy" },
                        "environment": { "type": "string", "description": "环境反射预设：studio、soft、dark、none" },
                        "gradient": { "type": "boolean", "description": "是否绘制背景渐变，默认 true" },
                        "shadow": { "type": "boolean", "description": "是否绘制地面投影，默认 true" }
                    }
                }
            },
            {
                "name": "ling_set",
                "description": "在当前模型上修改参数并重新构建，无需重发源码。默认合并到现有参数；replace=true 时整体替换。成功返回新指标和渲染图。",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "params": { "type": "object", "additionalProperties": true },
                        "replace": { "type": "boolean" },
                        "render": { "type": "boolean" },
                        "view": { "type": "string" },
                        "width": { "type": "integer" },
                        "height": { "type": "integer" },
                        "sheet": { "type": "boolean" },
                        "turntable": { "type": "boolean" },
                        "frames": { "type": "integer" },
                        "elevation": { "type": "number" },
                        "azimuth": { "type": "number" },
                        "transparent": { "type": "boolean" },
                        "material": { "type": "string", "description": "渲染材质：product/plastic、matte、metal、chrome、rubber、glossy" },
                        "environment": { "type": "string", "description": "环境反射预设：studio、soft、dark、none" },
                        "gradient": { "type": "boolean", "description": "是否绘制背景渐变，默认 true" },
                        "shadow": { "type": "boolean", "description": "是否绘制地面投影，默认 true" }
                    },
                    "required": ["params"]
                }
            },
            {
                "name": "ling_render",
                "description": "渲染当前模型。支持单视图、四视图拼图、360° 转台拼图（turntable + frames）、自定义 azimuth/elevation 和透明背景。提供 source 时会先构建新模型。",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "view": { "type": "string" },
                        "width": { "type": "integer" },
                        "height": { "type": "integer" },
                        "sheet": { "type": "boolean" },
                        "turntable": { "type": "boolean", "description": "输出 360° 转台拼图" },
                        "frames": { "type": "integer", "description": "转台帧数，默认 12" },
                        "azimuth": { "type": "number", "description": "相机水平方位角（度）" },
                        "elevation": { "type": "number", "description": "相机仰角（度）" },
                        "transparent": { "type": "boolean", "description": "透明背景" },
                        "material": { "type": "string", "description": "渲染材质：product/plastic、matte、metal、chrome、rubber、glossy" },
                        "environment": { "type": "string", "description": "环境反射预设：studio、soft、dark、none" },
                        "gradient": { "type": "boolean", "description": "是否绘制背景渐变，默认 true" },
                        "shadow": { "type": "boolean", "description": "是否绘制地面投影，默认 true" },
                        "source": { "type": "string" },
                        "params": { "type": "object", "additionalProperties": true }
                    }
                }
            },
            {
                "name": "ling_export",
                "description": "把当前模型导出为 STL、OBJ、STEP（B-rep，需 OCCT 内核）或工程图 SVG，写入 LingMo 的 out 目录并返回文件路径。",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "format": { "type": "string", "enum": ["stl", "obj", "glb", "step", "svg"], "description": "默认 stl；glb 导出带顶点色的 glTF 2.0 二进制；step 需要 OCCT 内核；svg 是可见 HLR 轮廓三视图工程图" },
                        "name": { "type": "string", "description": "输出文件名（不含扩展名）" },
                        "source": { "type": "string" }
                    }
                }
            }
        ]
    })
}

fn send_json_line(value: &JsonValue) -> Result<(), String> {
    let line = serde_json::to_string(value).map_err(|e| e.to_string())?;
    let stdout = io::stdout();
    let mut lock = stdout.lock();
    writeln!(lock, "{line}").map_err(|e| e.to_string())?;
    lock.flush().map_err(|e| e.to_string())
}

fn handle_message(message: &JsonValue, session: &mut Session) -> Option<JsonValue> {
    let method = message.get("method").and_then(|m| m.as_str()).unwrap_or("");
    let id = message.get("id").cloned();
    let params = message.get("params").cloned().unwrap_or_else(|| json!({}));
    let has_id = id.is_some();
    let response = match method {
        "initialize" => {
            let requested = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2025-06-18");
            Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": {
                    "protocolVersion": requested,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "lingmo", "version": crate::VERSION },
                    "instructions": "LingMo 灵模是一个 AI 原生的产品建模引擎。开始前先调用 ling_manual 阅读 Ling 语言，再用 ling_run 建模；引擎会返回体积/包围盒等指标和渲染图，错误会带 code/hint/snippet 以便自纠正。"
                }
            }))
        }
        "notifications/initialized" | "notifications/cancelled" => None,
        "ping" => Some(json!({ "jsonrpc": "2.0", "id": id, "result": {} })),
        "tools/list" => Some(json!({ "jsonrpc": "2.0", "id": id, "result": tools_list() })),
        "tools/call" => {
            let tool_name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let result = if tool_name.is_empty() {
                json!({
                    "content": [text_content("tools/call 缺少 name。")],
                    "isError": true
                })
            } else {
                call_tool(session, tool_name, &args)
            };
            Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
        }
        "" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32600, "message": "Invalid Request: 缺少 method。" }
        })),
        _ => {
            if has_id {
                Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "error": { "code": -32601, "message": format!("Method not found: {method}") }
                }))
            } else {
                None
            }
        }
    };
    response
}

pub fn run_stdio() -> Result<(), String> {
    let stdin = io::stdin();
    let mut session = Session::new();
    for line in stdin.lock().lines() {
        let line = match line {
            Ok(line) => line,
            Err(err) => {
                eprintln!("[lingmo-mcp] stdin error: {err}");
                break;
            }
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let message: JsonValue = match serde_json::from_str(trimmed) {
            Ok(message) => message,
            Err(err) => {
                let _ = send_json_line(&json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": { "code": -32700, "message": format!("Parse error: {err}") }
                }));
                continue;
            }
        };
        if let Some(response) = handle_message(&message, &mut session) {
            send_json_line(&response)?;
        }
    }
    Ok(())
}
