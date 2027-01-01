#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::process::exit;

use clap::{Parser, Subcommand};

use lingmo::builtins;
use lingmo::compiler::Compiler;
use lingmo::examples;
use lingmo::export::{export_mesh, Exported};
use lingmo::loader::{find_package_root, Loader};
use lingmo::model::{build_model, BuildOptions, ModelFailure, ModelSuccess};
use lingmo::parser::parse;
use lingmo::render::{encode_png, render_png, render_turntable, RenderOptions};
use lingmo::value::Value;

#[derive(Parser)]
#[command(
    name = "lingmo",
    version,
    about = "LingMo 灵模 — AI 原生的产品建模引擎（Rust）",
    long_about = "LingMo 是一个面向 AI 的产品建模引擎。AI 用 Ling 语言描述模型，通过 CLI / HTTP / MCP 直接指挥引擎，并得到结构化指标、错误提示与渲染图。"
)]
struct Cli {
    /// 几何内核：occt（B-rep/STEP，默认启用 occt feature 时）或 manifold（网格 CSG）
    #[arg(long, global = true, value_name = "NAME")]
    kernel: Option<String>,
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 构建并检查一个 .ling 模型
    Run {
        /// 模型文件路径
        file: PathBuf,
        /// 覆盖模型参数，例如 --set w=120
        #[arg(long = "set", value_name = "KEY=VALUE")]
        set: Vec<String>,
        /// 输出完整 JSON 结果
        #[arg(long)]
        json: bool,
        /// 同时渲染 ISO 图到指定路径
        #[arg(long, value_name = "PNG")]
        render: Option<PathBuf>,
    },
    /// 只做语法与几何检查
    Check {
        file: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// 渲染 PNG（单视图或四视图拼图）
    Render {
        file: PathBuf,
        #[arg(long = "set", value_name = "KEY=VALUE")]
        set: Vec<String>,
        /// iso / front / back / right / left / top / bottom / iso2 / sheet
        #[arg(long, default_value = "iso")]
        view: String,
        #[arg(long)]
        sheet: bool,
        #[arg(long)]
        width: Option<usize>,
        #[arg(long)]
        height: Option<usize>,
        #[arg(long)]
        color: Option<String>,
        #[arg(long)]
        background: Option<String>,
        /// 渲染材质：product/plastic、matte、metal/steel、chrome、rubber、glossy
        #[arg(long)]
        material: Option<String>,
        /// 环境反射预设：studio、soft、dark、none
        #[arg(long)]
        environment: Option<String>,
        /// 关闭地面投影（默认开启）
        #[arg(long)]
        no_shadow: bool,
        /// 关闭背景渐变（纯色背景）
        #[arg(long)]
        no_gradient: bool,
        #[arg(long)]
        no_edges: bool,
        #[arg(long, default_value_t = 2)]
        ss: usize,
        /// 自定义水平方位角（度，从 +X 转向 +Y）
        #[arg(long)]
        azimuth: Option<f64>,
        /// 自定义仰角（度，从 XY 平面向上）
        #[arg(long)]
        elevation: Option<f64>,
        /// 透明背景（RGBA PNG）
        #[arg(long)]
        transparent: bool,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// 渲染 360° 转台拼图（可选同时输出每帧图片）
    Turntable {
        file: PathBuf,
        #[arg(long = "set", value_name = "KEY=VALUE")]
        set: Vec<String>,
        #[arg(long, default_value_t = 12)]
        frames: usize,
        #[arg(long, default_value_t = 20.0)]
        elevation: f64,
        #[arg(long, default_value_t = 1400)]
        width: usize,
        #[arg(long, default_value_t = 1050)]
        height: usize,
        #[arg(long)]
        color: Option<String>,
        #[arg(long)]
        background: Option<String>,
        /// 渲染材质：product/plastic、matte、metal/steel、chrome、rubber、glossy
        #[arg(long)]
        material: Option<String>,
        /// 环境反射预设：studio、soft、dark、none
        #[arg(long)]
        environment: Option<String>,
        /// 关闭地面投影（默认开启）
        #[arg(long)]
        no_shadow: bool,
        /// 关闭背景渐变（纯色背景）
        #[arg(long)]
        no_gradient: bool,
        #[arg(long)]
        transparent: bool,
        /// 拼图输出路径（默认 out/<name>-360.png）
        #[arg(short, long)]
        out: Option<PathBuf>,
        /// 同时把每一帧保存到该目录（供 GIF/逐帧检查使用）
        #[arg(long, value_name = "DIR")]
        frames_dir: Option<PathBuf>,
    },
    /// 打印编译后的 Ling 2 功能图 IR（JSON）
    Ir {
        file: PathBuf,
        #[arg(long = "set", value_name = "KEY=VALUE")]
        set: Vec<String>,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// 导出 STL / OBJ
    Export {
        file: PathBuf,
        #[arg(long = "set", value_name = "KEY=VALUE")]
        set: Vec<String>,
        #[arg(long, default_value = "stl", help = "stl | obj | glb | step | svg")]
        format: String,
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// 启动无头 HTTP API（无 Web UI；供程序化客户端使用）
    Serve {
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 4317)]
        port: u16,
    },
    /// 以 MCP stdio 服务器运行（供 AI 客户端连接）
    Mcp,
    /// 打印 Ling 的 AI 速查手册
    Manual,
    /// 打印全部操作与签名（JSON）
    Capabilities,
    /// 列出内置示例
    Examples,
}

fn parse_sets(sets: &[String]) -> Result<HashMap<String, Value>, String> {
    let mut map = HashMap::new();
    for item in sets {
        let Some((key, value)) = item.split_once('=') else {
            return Err(format!("--set 需要 KEY=VALUE 形式，得到 '{item}'。"));
        };
        if key.is_empty() {
            return Err(format!("--set 的参数名不能为空：'{item}'。"));
        }
        map.insert(key.to_string(), Value::from_cli(value));
    }
    Ok(map)
}

fn model_color(success: &ModelSuccess) -> String {
    success
        .result
        .get("model")
        .and_then(|m| m.get("color"))
        .and_then(|c| c.as_str())
        .unwrap_or("#5b8def")
        .to_string()
}

fn model_name(success: &ModelSuccess) -> String {
    success
        .result
        .get("model")
        .and_then(|m| m.get("name"))
        .and_then(|n| n.as_str())
        .unwrap_or("model")
        .to_string()
}

fn print_failure(failure: &ModelFailure) {
    if let Some(errors) = failure.json.get("errors").and_then(|e| e.as_array()) {
        for err in errors {
            let code = err.get("code").and_then(|v| v.as_str()).unwrap_or("ERROR");
            let message = err.get("message").and_then(|v| v.as_str()).unwrap_or("");
            let line = err.get("line").and_then(|v| v.as_u64());
            let col = err.get("col").and_then(|v| v.as_u64());
            let file = err.get("file").and_then(|v| v.as_str());
            eprintln!("[{}] {}", code, message);
            if let (Some(line), Some(col)) = (line, col) {
                match file {
                    Some(file) if file != "<inline>" => {
                        eprintln!("  位置: {}:{}:{}", file, line, col)
                    }
                    _ => eprintln!("  位置: {}:{}", line, col),
                }
            }
            if let Some(hint) = err.get("hint").and_then(|v| v.as_str()) {
                eprintln!("  提示: {}", hint);
            }
            if let Some(snippet) = err.get("snippet").and_then(|v| v.as_str()) {
                eprintln!(
                    "{}",
                    snippet
                        .lines()
                        .map(|l| format!("  {l}"))
                        .collect::<Vec<_>>()
                        .join("\n")
                );
            }
        }
    } else {
        eprintln!(
            "{}",
            serde_json::to_string_pretty(&failure.json).unwrap_or_default()
        );
    }
}

fn print_success(success: &ModelSuccess) {
    let model = &success.result["model"];
    let name = model
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("model");
    let volume = model["metrics"]["volume"].as_f64().unwrap_or(0.0);
    let size = &model["metrics"]["size"];
    let triangles = model["metrics"]["triangles"].as_u64().unwrap_or(0);
    let bodies = model["metrics"]["bodies"].as_u64().unwrap_or(0);
    println!("OK  {}", name);
    println!("  体积: {:.3} cm³ ({:.3} mm³)", volume / 1000.0, volume);
    println!("  尺寸: {} × {} × {} mm", size["x"], size["y"], size["z"]);
    println!("  三角面: {}，实体: {}", triangles, bodies);
    if let Some(params) = model.get("params").and_then(|p| p.as_array()) {
        if !params.is_empty() {
            let rendered: Vec<String> = params
                .iter()
                .filter_map(|p| {
                    let name = p.get("name")?.as_str()?;
                    let value = p.get("value")?;
                    Some(format!(
                        "{}={}",
                        name,
                        serde_json::to_string(value).unwrap_or_default()
                    ))
                })
                .collect();
            println!("  参数: {}", rendered.join(", "));
        }
    }
    if let Some(warnings) = model.get("warnings").and_then(|w| w.as_array()) {
        for warning in warnings {
            let msg = warning
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("");
            println!("  警告: {}", msg);
        }
    }
}

fn build_from_file(file: &PathBuf, sets: &[String]) -> Result<ModelSuccess, ModelFailure> {
    let params = match parse_sets(sets) {
        Ok(params) => params,
        Err(message) => {
            return Err(ModelFailure {
                json: serde_json::json!({
                    "ok": false,
                    "errors": [{ "code": "ARG_ERROR", "message": message }]
                }),
            })
        }
    };
    build_model(BuildOptions {
        source: None,
        file: Some(file.clone()),
        base_dir: None,
        params,
        part_transforms: HashMap::new(),
    })
}

fn main() {
    let cli = Cli::parse();
    let kernel = cli
        .kernel
        .clone()
        .or_else(|| std::env::var("LINGMO_KERNEL").ok())
        .unwrap_or_else(|| {
            if cfg!(feature = "occt") {
                "occt".to_string()
            } else {
                "manifold".to_string()
            }
        });
    if let Err(err) = lingmo::model::select_kernel(&kernel) {
        eprintln!("{err}");
        exit(1);
    }
    match cli.command {
        Commands::Run {
            file,
            set,
            json,
            render,
        } => match build_from_file(&file, &set) {
            Ok(success) => {
                if let Some(png_path) = render {
                    let out = if png_path.is_absolute() {
                        png_path
                    } else {
                        PathBuf::from(&png_path)
                    };
                    if let Some(parent) = out.parent() {
                        if !parent.as_os_str().is_empty() {
                            let _ = fs::create_dir_all(parent);
                        }
                    }
                    let options = RenderOptions {
                        view: "iso".to_string(),
                        color: model_color(&success),
                        ..RenderOptions::default()
                    };
                    match render_png(&success.mesh, &options, false) {
                        Ok((png, w, h, _)) => match fs::write(&out, png) {
                            Ok(_) => {
                                if !json {
                                    println!("  渲染: {} ({}×{})", out.display(), w, h);
                                }
                            }
                            Err(err) => {
                                eprintln!("写入渲染图失败：{err}");
                                exit(1);
                            }
                        },
                        Err(err) => {
                            eprintln!("渲染失败：{err}");
                            exit(1);
                        }
                    }
                }
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&success.result).unwrap_or_default()
                    );
                } else {
                    print_success(&success);
                }
            }
            Err(failure) => {
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&failure.json).unwrap_or_default()
                    );
                } else {
                    print_failure(&failure);
                }
                exit(1);
            }
        },
        Commands::Check { file, json } => match build_from_file(&file, &[]) {
            Ok(success) => {
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&success.result).unwrap_or_default()
                    );
                } else {
                    print_success(&success);
                }
            }
            Err(failure) => {
                if json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&failure.json).unwrap_or_default()
                    );
                } else {
                    print_failure(&failure);
                }
                exit(1);
            }
        },
        Commands::Render {
            file,
            set,
            view,
            sheet,
            width,
            height,
            color,
            background,
            material,
            environment,
            no_shadow,
            no_gradient,
            no_edges,
            ss,
            azimuth,
            elevation,
            transparent,
            out,
        } => match build_from_file(&file, &set) {
            Ok(success) => {
                let is_sheet = sheet || view == "sheet";
                let resolved_view = if is_sheet {
                    "iso".to_string()
                } else {
                    view.clone()
                };
                let options = RenderOptions {
                    view: resolved_view,
                    width: width.unwrap_or(if is_sheet { 1400 } else { 900 }),
                    height: height.unwrap_or(if is_sheet { 1050 } else { 675 }),
                    color: color.unwrap_or_else(|| model_color(&success)),
                    background: background.unwrap_or_else(|| "#f4f6fb".to_string()),
                    material: material.unwrap_or_else(|| "product".to_string()),
                    environment: environment.unwrap_or_else(|| "studio".to_string()),
                    shadow: !no_shadow,
                    gradient: !no_gradient,
                    edges: !no_edges,
                    ss,
                    azimuth,
                    elevation,
                    transparent,
                    ..RenderOptions::default()
                };
                match render_png(&success.mesh, &options, is_sheet) {
                    Ok((png, w, h, views)) => {
                        let target = out.unwrap_or_else(|| {
                            let name = model_name(&success);
                            PathBuf::from("out").join(format!(
                                "{}-{}.png",
                                name,
                                if is_sheet { "sheet" } else { view.as_str() }
                            ))
                        });
                        if let Some(parent) = target.parent() {
                            if !parent.as_os_str().is_empty() {
                                let _ = fs::create_dir_all(parent);
                            }
                        }
                        match fs::write(&target, &png) {
                            Ok(_) => {
                                println!(
                                    "已渲染 {} ({}×{})，视图: {}",
                                    target.display(),
                                    w,
                                    h,
                                    views.join(", ")
                                );
                            }
                            Err(err) => {
                                eprintln!("写入 PNG 失败：{err}");
                                exit(1);
                            }
                        }
                    }
                    Err(err) => {
                        eprintln!("渲染失败：{err}");
                        exit(1);
                    }
                }
            }
            Err(failure) => {
                print_failure(&failure);
                exit(1);
            }
        },
        Commands::Turntable {
            file,
            set,
            frames,
            elevation,
            width,
            height,
            color,
            background,
            material,
            environment,
            no_shadow,
            no_gradient,
            transparent,
            out,
            frames_dir,
        } => match build_from_file(&file, &set) {
            Ok(success) => {
                let options = RenderOptions {
                    width,
                    height,
                    color: color.unwrap_or_else(|| model_color(&success)),
                    background: background.unwrap_or_else(|| "#f4f6fb".to_string()),
                    material: material.unwrap_or_else(|| "product".to_string()),
                    environment: environment.unwrap_or_else(|| "studio".to_string()),
                    shadow: !no_shadow,
                    gradient: !no_gradient,
                    transparent,
                    ..RenderOptions::default()
                };
                match render_turntable(&success.mesh, &options, frames, elevation) {
                    Ok(result) => {
                        let target = out.unwrap_or_else(|| {
                            let name = model_name(&success);
                            PathBuf::from("out").join(format!("{name}-360.png"))
                        });
                        if let Some(parent) = target.parent() {
                            if !parent.as_os_str().is_empty() {
                                let _ = fs::create_dir_all(parent);
                            }
                        }
                        match encode_png(
                            result.sheet.width,
                            result.sheet.height,
                            &result.sheet.rgba,
                        ) {
                            Ok(png) => {
                                if let Err(err) = fs::write(&target, png) {
                                    eprintln!("写入 360° 拼图失败：{err}");
                                    exit(1);
                                }
                                println!(
                                    "已渲染 360° 转台 {}（{} 帧，{}×{}，仰角 {}°）",
                                    target.display(),
                                    result.frames.len(),
                                    result.sheet.width,
                                    result.sheet.height,
                                    elevation
                                );
                            }
                            Err(err) => {
                                eprintln!("PNG 编码失败：{err}");
                                exit(1);
                            }
                        }
                        if let Some(dir) = frames_dir {
                            if let Err(err) = fs::create_dir_all(&dir) {
                                eprintln!("创建帧目录失败：{err}");
                                exit(1);
                            }
                            for (i, frame) in result.frames.iter().enumerate() {
                                match encode_png(frame.width, frame.height, &frame.rgba) {
                                    Ok(png) => {
                                        let path = dir.join(format!("frame-{i:03}.png"));
                                        if let Err(err) = fs::write(&path, png) {
                                            eprintln!("写入帧 {} 失败：{err}", path.display());
                                            exit(1);
                                        }
                                    }
                                    Err(err) => {
                                        eprintln!("PNG 编码失败：{err}");
                                        exit(1);
                                    }
                                }
                            }
                            let meta = serde_json::json!({
                                "frames": result.azimuths.len(),
                                "elevation": elevation,
                                "frameWidth": result.frames.first().map(|f| f.width),
                                "frameHeight": result.frames.first().map(|f| f.height),
                                "azimuths": result.azimuths,
                                "sheet": target.to_string_lossy(),
                            });
                            let meta_path = dir.join("turntable.json");
                            let _ = fs::write(
                                &meta_path,
                                serde_json::to_string_pretty(&meta).unwrap_or_default(),
                            );
                            println!(
                                "  每帧已保存到 {}（{} 帧）",
                                dir.display(),
                                result.frames.len()
                            );
                        }
                    }
                    Err(err) => {
                        eprintln!("360° 渲染失败：{err}");
                        exit(1);
                    }
                }
            }
            Err(failure) => {
                print_failure(&failure);
                exit(1);
            }
        },
        Commands::Ir { file, set, out } => {
            let params = match parse_sets(&set) {
                Ok(params) => params,
                Err(message) => {
                    eprintln!("{}", message);
                    exit(1);
                }
            };
            let root_file = if file.is_absolute() {
                file.clone()
            } else {
                std::env::current_dir()
                    .unwrap_or_else(|_| PathBuf::from("."))
                    .join(&file)
            };
            let source = match fs::read_to_string(&root_file) {
                Ok(source) => source,
                Err(err) => {
                    eprintln!("无法读取 {}：{err}", root_file.display());
                    exit(1);
                }
            };
            let package_root = find_package_root();
            let base_dir = root_file
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| package_root.clone());
            let mut loader = Loader::new(package_root, base_dir, root_file.clone());
            let forms = match parse(&source, &root_file.to_string_lossy()) {
                Ok(forms) => forms,
                Err(err) => {
                    eprintln!("{}", err);
                    exit(1);
                }
            };
            let program = match Compiler::compile(&forms, &root_file, &mut loader, params) {
                Ok(program) => program,
                Err(err) => {
                    eprintln!("{}", err.with_phase("compile"));
                    exit(1);
                }
            };
            let text = serde_json::to_string_pretty(&program.to_json()).unwrap_or_default();
            if let Some(out) = out {
                if let Some(parent) = out.parent() {
                    if !parent.as_os_str().is_empty() {
                        let _ = fs::create_dir_all(parent);
                    }
                }
                match fs::write(&out, &text) {
                    Ok(_) => println!(
                        "已写入 IR：{}（{} 个节点）",
                        out.display(),
                        program.nodes.len()
                    ),
                    Err(err) => {
                        eprintln!("写入 IR 失败：{err}");
                        exit(1);
                    }
                }
            } else {
                println!("{text}");
            }
        }
        Commands::Export {
            file,
            set,
            format,
            out,
        } => match build_from_file(&file, &set) {
            Ok(success) => {
                let name = model_name(&success);
                let exported = if format.eq_ignore_ascii_case("step") {
                    match success.solid.as_ref() {
                        Some(solid) => match lingmo::model::global_engine().export_step(&[solid]) {
                            Ok(data) => Ok(Exported {
                                data,
                                mime: "model/step",
                                extension: "step",
                            }),
                            Err(err) => Err(err.message),
                        },
                        None => Err(
                            "场景包含 OBJ 网格资产，没有 B-rep 实体；STEP 导出只支持 CAD 实体。"
                                .to_string(),
                        ),
                    }
                } else if format.eq_ignore_ascii_case("svg")
                    || format.eq_ignore_ascii_case("drawing")
                {
                    match success.solid.as_ref() {
                        Some(solid) => lingmo::drawing::drawing_svg(
                            lingmo::model::global_engine().kernel(),
                            solid,
                            &name,
                            &success.params,
                        )
                        .map(|svg| Exported {
                            data: svg.into_bytes(),
                            mime: "image/svg+xml",
                            extension: "svg",
                        }),
                        None => Err(
                            "场景包含 OBJ 网格资产，没有 B-rep 实体；工程图 SVG 导出只支持 CAD 实体。"
                                .to_string(),
                        ),
                    }
                } else {
                    export_mesh(&success.mesh, &format, &name)
                };
                match exported {
                    Ok(exported) => {
                        let target = out.unwrap_or_else(|| {
                            PathBuf::from("out").join(format!("{}.{}", name, exported.extension))
                        });
                        if let Some(parent) = target.parent() {
                            if !parent.as_os_str().is_empty() {
                                let _ = fs::create_dir_all(parent);
                            }
                        }
                        match fs::write(&target, &exported.data) {
                            Ok(_) => println!(
                                "已导出 {}（{} 字节，{}）",
                                target.display(),
                                exported.data.len(),
                                format
                            ),
                            Err(err) => {
                                eprintln!("写入导出文件失败：{err}");
                                exit(1);
                            }
                        }
                    }
                    Err(err) => {
                        eprintln!("导出失败：{err}");
                        exit(1);
                    }
                }
            }
            Err(failure) => {
                print_failure(&failure);
                exit(1);
            }
        },
        Commands::Serve { host, port } => {
            if let Err(err) = lingmo::server::serve(&host, port) {
                eprintln!("启动失败：{err}");
                exit(1);
            }
        }
        Commands::Mcp => {
            if let Err(err) = lingmo::mcp::run_stdio() {
                eprintln!("MCP 服务器失败：{err}");
                exit(1);
            }
        }
        Commands::Manual => {
            let path = find_package_root().join("docs").join("ai-manual.md");
            match fs::read_to_string(&path) {
                Ok(text) => print!("{text}"),
                Err(err) => {
                    eprintln!("无法读取 {}：{err}", path.display());
                    exit(1);
                }
            }
        }
        Commands::Capabilities => {
            println!(
                "{}",
                serde_json::to_string_pretty(&builtins::capabilities()).unwrap_or_default()
            );
        }
        Commands::Examples => {
            for ex in examples::list_examples() {
                println!("{:<22}  {}", ex.name, ex.title);
            }
        }
    }
}
