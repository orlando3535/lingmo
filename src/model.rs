use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use serde_json::{json, Value as JsonValue};
use sha2::{Digest, Sha256};

use crate::bytecode::BytecodeEvaluator;
use crate::color::{hex_to_rgb, normalize_color, DEFAULT_COLOR};
use crate::compiler::Compiler;
use crate::error::{snippet_for, LingError};
use crate::evaluator::NodeCache;
use crate::ir::ParamBinding;
use crate::kernel::{self, Kernel, KernelError, SolidShape};
use crate::loader::{find_package_root, hash_text, Loader, MAX_SOURCE_BYTES};
use crate::parser::parse;
use crate::value::{ColoredPart, ParamRecord, PartGeometry, Value};

pub use crate::kernel::Mesh;

#[derive(Debug)]
pub struct ModelSuccess {
    pub id: String,
    pub result: JsonValue,
    pub mesh: Mesh,
    /// Evaluated parameter records (including `:tol` metadata) for exports.
    pub params: Vec<ParamRecord>,
    /// Final B-rep handle, when the scene is representable as CAD solids.
    /// Mesh-asset-only scenes keep this as `None` and use `mesh` for rendering.
    pub solid: Option<SolidShape>,
    /// Vertex/index ranges of each flattened scene part in `mesh`.
    pub part_ranges: Vec<PartRange>,
}

/// A contiguous slice of the combined mesh that belongs to one scene part.
#[derive(Clone, Copy, Debug)]
pub struct PartRange {
    pub vertex_start: usize,
    pub vertex_count: usize,
    pub index_start: usize,
    pub index_count: usize,
}

#[derive(Debug)]
pub struct ModelFailure {
    pub json: JsonValue,
}

impl std::fmt::Display for ModelFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            serde_json::to_string_pretty(&self.json).unwrap_or_default()
        )
    }
}

pub struct BuildOptions {
    pub source: Option<String>,
    pub file: Option<PathBuf>,
    pub base_dir: Option<PathBuf>,
    pub params: HashMap<String, Value>,
    /// Post-evaluation per-part transforms used by the workbench's live object editing.
    pub part_transforms: HashMap<String, PartTransform>,
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            source: None,
            file: None,
            base_dir: None,
            params: HashMap::new(),
            part_transforms: HashMap::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct PartTransform {
    pub translate: [f64; 3],
    pub rotate: [f64; 3],
    pub scale: [f64; 3],
}

impl Default for PartTransform {
    fn default() -> Self {
        Self {
            translate: [0.0, 0.0, 0.0],
            rotate: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
        }
    }
}

impl PartTransform {
    pub fn is_identity(&self) -> bool {
        self.translate == [0.0, 0.0, 0.0]
            && self.rotate == [0.0, 0.0, 0.0]
            && self.scale == [1.0, 1.0, 1.0]
    }
}

/// A reusable Ling engine instance.
///
/// The engine owns a content-addressed node cache. Calling `build` with the
/// same source and a changed parameter compiles a new feature graph, but nodes
/// unaffected by the parameter reuse their cached geometry.
#[cfg(feature = "occt")]
static KERNEL_CHOICE: AtomicU8 = AtomicU8::new(1);
#[cfg(not(feature = "occt"))]
static KERNEL_CHOICE: AtomicU8 = AtomicU8::new(0);

/// Select the geometry kernel used by [`Engine::new`] and the process-global
/// engine. Call before the first model is built.
pub fn select_kernel(name: &str) -> Result<(), String> {
    match name.to_ascii_lowercase().as_str() {
        "manifold" | "mesh" => {
            KERNEL_CHOICE.store(0, Ordering::Relaxed);
            Ok(())
        }
        "occt" | "brep" => {
            #[cfg(feature = "occt")]
            {
                KERNEL_CHOICE.store(1, Ordering::Relaxed);
                Ok(())
            }
            #[cfg(not(feature = "occt"))]
            {
                Err("此构建未启用 OCCT 内核（重新编译时加 --features occt）。".to_string())
            }
        }
        other => Err(format!(
            "未知内核 '{other}'。可用：manifold、occt（B-rep/STEP）。"
        )),
    }
}

pub fn selected_kernel() -> Arc<dyn Kernel> {
    if KERNEL_CHOICE.load(Ordering::Relaxed) == 1 {
        #[cfg(feature = "occt")]
        {
            return Arc::new(crate::occt::OcctKernel);
        }
    }
    Arc::new(kernel::ManifoldKernel)
}

#[derive(Clone)]
pub struct Engine {
    cache: Arc<NodeCache>,
    kernel: Arc<dyn Kernel>,
}

impl Engine {
    pub fn new() -> Self {
        Self::with_kernel(selected_kernel())
    }

    #[cfg(feature = "occt")]
    pub fn occt() -> Self {
        Self::with_kernel(Arc::new(crate::occt::OcctKernel))
    }

    /// Build an engine on a specific geometry backend.
    pub fn with_kernel(kernel: Arc<dyn Kernel>) -> Self {
        let namespace = format!("lingmo-51|ir2|{}|{}", kernel.name(), kernel.version());
        Self {
            kernel,
            cache: Arc::new(NodeCache::new(8192, namespace)),
        }
    }

    pub fn kernel(&self) -> &dyn Kernel {
        self.kernel.as_ref()
    }

    pub fn cache_capacity(&self) -> usize {
        self.cache.capacity()
    }

    pub fn export_step(&self, solids: &[&SolidShape]) -> Result<Vec<u8>, KernelError> {
        self.kernel.export_step(solids)
    }

    pub fn import_step(&self, bytes: &[u8]) -> Result<Vec<SolidShape>, KernelError> {
        self.kernel.import_step(bytes)
    }

    pub fn build(&self, options: BuildOptions) -> Result<ModelSuccess, ModelFailure> {
        let package_root = find_package_root();
        let root_file = match &options.file {
            Some(file) => {
                if file.is_absolute() {
                    file.clone()
                } else {
                    std::env::current_dir()
                        .unwrap_or_else(|_| PathBuf::from("."))
                        .join(file)
                }
            }
            None => PathBuf::from("<inline>"),
        };
        let base_dir = options
            .base_dir
            .clone()
            .or_else(|| {
                if root_file != Path::new("<inline>") {
                    root_file.parent().map(|p| p.to_path_buf())
                } else {
                    None
                }
            })
            .unwrap_or_else(|| package_root.clone());

        let source = match (options.source.clone(), root_file == Path::new("<inline>")) {
            (Some(source), _) => source,
            (None, true) => {
                return Err(failure_with_error(
                    LingError::new("NO_SOURCE", "没有提供 Ling 源代码。")
                        .with_hint("在 source 字段里提供模型源码，或通过 CLI 传入 .ling 文件。"),
                    None,
                    &root_file,
                    None,
                ))
            }
            (None, false) => match fs::read_to_string(&root_file) {
                Ok(source) => source,
                Err(_) => {
                    return Err(failure_with_error(
                        LingError::new(
                            "LOAD_ERROR",
                            format!("无法读取文件：{}", root_file.display()),
                        )
                        .with_hint("检查路径是否存在，或确认文件可读。"),
                        None,
                        &root_file,
                        None,
                    ))
                }
            },
        };

        if source.len() > MAX_SOURCE_BYTES {
            return Err(failure_with_error(
                LingError::new(
                    "SOURCE_TOO_LARGE",
                    format!("源码超过 {MAX_SOURCE_BYTES} 字节。"),
                )
                .with_hint("建议把可复用组件放进库文件，主模型保持精简。"),
                Some(&source),
                &root_file,
                None,
            ));
        }

        let mut loader = Loader::new(package_root, base_dir, root_file.clone());
        let file_string = root_file.to_string_lossy().to_string();
        let forms = match parse(&source, &file_string) {
            Ok(forms) => forms,
            Err(err) => {
                return Err(failure_with_error(
                    err,
                    Some(&source),
                    &root_file,
                    Some(&loader),
                ))
            }
        };

        let params = options.params.clone();
        let part_transforms = options.part_transforms.clone();
        let compile_start = Instant::now();
        let program = match Compiler::compile(&forms, &root_file, &mut loader, params.clone()) {
            Ok(program) => program,
            Err(err) => {
                return Err(failure_with_error(
                    err.with_phase("compile"),
                    Some(&source),
                    &root_file,
                    Some(&loader),
                ))
            }
        };
        let compile_ms = compile_start.elapsed().as_secs_f64() * 1000.0;

        let display_bindings: Vec<ParamBinding> = if !program.params.is_empty() {
            program.params.clone()
        } else if let Some(last) = program.component_calls.last() {
            last.params.clone()
        } else {
            Vec::new()
        };
        let known_names: Vec<String> = {
            let mut names: Vec<String> = display_bindings.iter().map(|p| p.name.clone()).collect();
            names.sort();
            names.dedup();
            names
        };
        let unknown: Vec<String> = params
            .keys()
            .filter(|key| !program.applied_overrides.contains(*key))
            .cloned()
            .collect();
        if !unknown.is_empty() {
            let hint = if known_names.is_empty() {
                "该模型没有声明可调参数；请在源码中用 (param 名称 默认值) 声明。".to_string()
            } else {
                format!("可用参数：{}。", known_names.join("、"))
            };
            return Err(failure_with_error(
                LingError::new(
                    "UNKNOWN_PARAM",
                    format!(
                        "参数 {} 没有被模型使用。",
                        unknown
                            .iter()
                            .map(|n| format!("'{n}'"))
                            .collect::<Vec<_>>()
                            .join("、")
                    ),
                )
                .with_hint(hint),
                Some(&source),
                &root_file,
                Some(&loader),
            ));
        }

        let Some(root_id) = program.root else {
            return Err(failure_with_error(
                LingError::new("NO_MODEL", "程序没有产生任何几何结果。").with_hint(
                    "在源代码末尾放一个求值为三维实体的表达式，或使用 (part \"名称\" ...)。",
                ),
                Some(&source),
                &root_file,
                Some(&loader),
            ));
        };

        let eval_start = Instant::now();
        let mut evaluator = BytecodeEvaluator::new(&program, &self.cache, self.kernel.as_ref());
        let color = match program.color {
            Some(color_id) => match evaluator.eval(color_id) {
                Ok(Value::Str(raw)) => match normalize_color(&raw) {
                    Some(color) => color,
                    None => {
                        let loc = program.node(color_id).loc.clone();
                        return Err(failure_with_error(
                            LingError::new("INVALID_COLOR", format!("无法识别颜色 '{raw}'。"))
                                .with_hint(format!(
                                    "请使用 #RGB/#RRGGBB，或以下名称：{}。",
                                    crate::color::color_names().join("、")
                                ))
                                .with_loc(loc),
                            Some(&source),
                            &root_file,
                            Some(&loader),
                        ));
                    }
                },
                Ok(other) => {
                    let loc = program.node(color_id).loc.clone();
                    return Err(failure_with_error(
                        LingError::new(
                            "TYPE_ERROR",
                            format!("color 需要颜色字符串，但得到{}。", other.describe()),
                        )
                        .with_hint("例如：(color \"#ff7f50\") 或 (color #ff7f50)。")
                        .with_loc(loc),
                        Some(&source),
                        &root_file,
                        Some(&loader),
                    ));
                }
                Err(err) => {
                    return Err(failure_with_error(
                        err,
                        Some(&source),
                        &root_file,
                        Some(&loader),
                    ))
                }
            },
            None => DEFAULT_COLOR.to_string(),
        };

        let root_value = match evaluator.eval(root_id) {
            Ok(value) => value,
            Err(err) => {
                return Err(failure_with_error(
                    err,
                    Some(&source),
                    &root_file,
                    Some(&loader),
                ))
            }
        };

        let mut display_params: Vec<ParamRecord> = Vec::with_capacity(display_bindings.len());
        for binding in &display_bindings {
            let value = match evaluator.eval(binding.node) {
                Ok(value) => value,
                Err(err) => {
                    return Err(failure_with_error(
                        err,
                        Some(&source),
                        &root_file,
                        Some(&loader),
                    ))
                }
            };
            display_params.push(ParamRecord {
                name: binding.name.clone(),
                value,
                description: binding.description.clone(),
                tolerance: binding.tolerance,
                scope: binding.scope,
                component: binding.component.clone(),
            });
        }
        let cache_hits = evaluator.cache_hits;
        let cache_misses = evaluator.cache_misses;
        let evaluated_nodes = evaluator.evaluated_nodes;
        let evaluate_ms = eval_start.elapsed().as_secs_f64() * 1000.0;

        let (solid, mut parts) = match root_value {
            Value::Solid(solid) => (Some(solid), None),
            Value::Painted(part) => {
                let part = (*part).clone();
                let solid = match &part.geometry {
                    PartGeometry::Solid(solid) => Some(solid.clone()),
                    PartGeometry::Mesh(_) => None,
                };
                (solid, Some(vec![part]))
            }
            Value::Scene(parts) => {
                let parts = (*parts).clone();
                if parts.is_empty() {
                    return Err(failure_with_error(
                        LingError::new("EMPTY_SCENE", "scene 没有分件。"),
                        Some(&source),
                        &root_file,
                        Some(&loader),
                    ));
                }
                let all_solids = parts
                    .iter()
                    .all(|part| matches!(&part.geometry, PartGeometry::Solid(_)));
                let solid = if all_solids {
                    if parts.len() == 1 {
                        match &parts[0].geometry {
                            PartGeometry::Solid(solid) => Some(solid.clone()),
                            PartGeometry::Mesh(_) => None,
                        }
                    } else {
                        let solids: Vec<&SolidShape> = parts
                            .iter()
                            .filter_map(|part| match &part.geometry {
                                PartGeometry::Solid(solid) => Some(solid),
                                PartGeometry::Mesh(_) => None,
                            })
                            .collect();
                        Some(self.kernel.union_solids(&solids))
                    }
                } else {
                    None
                };
                (solid, Some(parts))
            }
            other => {
                return Err(failure_with_error(
                    LingError::new(
                        "NOT_A_SOLID",
                        format!("最终结果必须是三维实体，但得到{}。", other.describe()),
                    )
                    .with_hint("二维截面请先用 extrude 或 revolve 变成实体；最后一行应是 box、union、subtract 等返回实体的表达式。"),
                    Some(&source),
                    &root_file,
                    Some(&loader),
                ))
            }
        };
        if !part_transforms.is_empty() {
            let Some(scene_parts) = parts.as_mut() else {
                return Err(failure_with_error(
                    LingError::new(
                        "EDIT_UNSUPPORTED",
                        "当前模型没有可编辑分件，不能应用页面变换。",
                    )
                    .with_hint("页面变换目前只支持带命名分件的网格场景；CAD 实体请修改源码。"),
                    Some(&source),
                    &root_file,
                    Some(&loader),
                ));
            };
            if let Err(error) = apply_part_transforms(scene_parts, &part_transforms) {
                return Err(failure_with_error(
                    error,
                    Some(&source),
                    &root_file,
                    Some(&loader),
                ));
            }
        }
        let color = parts
            .as_ref()
            .and_then(|parts| parts.first())
            .map(|part| part.color.clone())
            .unwrap_or(color);

        if let Some(solid) = &solid {
            if let Err(err) = self.kernel.status(solid) {
                return Err(failure_with_error(
                    LingError::from(err),
                    Some(&source),
                    &root_file,
                    Some(&loader),
                ));
            }
            if self.kernel.is_empty_solid(solid) {
                return Err(failure_with_error(
                    LingError::new("EMPTY_MODEL", "最终几何体是空的。").with_hint(
                        "常见原因：差集把实体全部切掉了、尺寸为负/为零、旋转后没有重叠、半径过大。",
                    ),
                    Some(&source),
                    &root_file,
                    Some(&loader),
                ));
            }
        }

        let extract_start = Instant::now();
        let (mesh, part_ranges) = match &parts {
            Some(parts) => combine_part_meshes(self.kernel.as_ref(), parts),
            None => (
                self.kernel
                    .solid_mesh(solid.as_ref().expect("solid root has a solid handle")),
                Vec::new(),
            ),
        };
        if mesh.indices.is_empty() {
            return Err(failure_with_error(
                LingError::new("EMPTY_MODEL", "最终几何体没有网格数据。")
                    .with_hint("检查布尔运算和尺寸。"),
                Some(&source),
                &root_file,
                Some(&loader),
            ));
        }
        let bbox = match &solid {
            Some(solid) => self.kernel.solid_bounding_box(solid),
            None => mesh_bounds(&mesh),
        };
        let bbox = match bbox {
            Some(bb) => bb,
            None => {
                return Err(failure_with_error(
                    LingError::new("EMPTY_MODEL", "无法读取几何体的包围盒。")
                        .with_hint("检查几何体是否为空。"),
                    Some(&source),
                    &root_file,
                    Some(&loader),
                ))
            }
        };
        let (min, max) = bbox;
        let size = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
        let center = [
            (max[0] + min[0]) / 2.0,
            (max[1] + min[1]) / 2.0,
            (max[2] + min[2]) / 2.0,
        ];
        let (volume, surface_area, bodies, genus) = match &solid {
            Some(solid) => (
                self.kernel.solid_volume(solid),
                self.kernel.solid_surface_area(solid),
                self.kernel.solid_decompose_count(solid),
                Some(self.kernel.solid_genus(solid)),
            ),
            None => (
                mesh_volume(&mesh).abs(),
                mesh_surface_area(&mesh),
                parts.as_ref().map(|parts| parts.len()).unwrap_or(1),
                None,
            ),
        };
        let centroid = compute_centroid(&mesh.positions, &mesh.indices);
        let extract_ms = extract_start.elapsed().as_secs_f64() * 1000.0;

        let name = program
            .name
            .clone()
            .or_else(|| program.component_calls.last().map(|c| c.name.clone()))
            .unwrap_or_else(|| "model".to_string());
        let used = program.dependencies.clone();

        let mut warnings: Vec<JsonValue> = Vec::new();
        let max_dim = size[0].max(size[1]).max(size[2]);
        if max_dim.is_finite() && max_dim > 2000.0 {
            warnings.push(warning_json(
                "UNIT_CHECK",
                &format!("最大尺寸 {max_dim} mm 较大，请确认没有把 m/cm 误写成 mm。"),
            ));
        }
        if volume > 0.0 && volume < 1.0 {
            warnings.push(warning_json(
                "TINY_MODEL",
                &format!("体积仅 {volume} mm³，请确认单位与尺寸。"),
            ));
        }
        if solid.is_some() && bodies > 1 {
            warnings.push(warning_json(
                "MULTI_BODY",
                &format!("模型包含 {bodies} 个互不相连的实体；如果是有意装配可忽略。"),
            ));
        }
        if solid.is_none() {
            warnings.push(warning_json(
                "MESH_ASSET",
                "场景包含网格资产（OBJ/GLB）；体积/表面积是网格近似，STEP/SVG 导出不可用。",
            ));
        }

        let mut used_hashes = used
            .iter()
            .map(|(file, hash)| format!("{}:{hash}", file.display()))
            .collect::<Vec<_>>();
        used_hashes.sort();
        let id = sha256_short(&format!(
            "lingmo-v0.50.0\0{source}\0{}\0{}\0{}\0{color}\0{}",
            serialize_params(&params),
            root_file.to_string_lossy(),
            used_hashes.join("|"),
            serialize_part_transforms(&part_transforms)
        ));
        let geometry_hash = hash_mesh(&mesh).chars().take(16).collect::<String>();

        let metrics = json!({
            "volume": round_to(volume, 6),
            "surfaceArea": round_to(surface_area, 6),
            "boundingBox": {
                "min": [round_to(min[0], 6), round_to(min[1], 6), round_to(min[2], 6)],
                "max": [round_to(max[0], 6), round_to(max[1], 6), round_to(max[2], 6)],
            },
            "size": {
                "x": round_to(size[0], 6),
                "y": round_to(size[1], 6),
                "z": round_to(size[2], 6),
            },
            "center": [round_to(center[0], 6), round_to(center[1], 6), round_to(center[2], 6)],
            "centroid": centroid.map(|c| json!([round_to(c[0], 6), round_to(c[1], 6), round_to(c[2], 6)])).unwrap_or(JsonValue::Null),
            "triangles": mesh.triangle_count(),
            "vertices": mesh.vertex_count(),
            "bodies": bodies,
            "genus": genus.map(|value| json!(value)).unwrap_or(JsonValue::Null),
            "units": { "length": "mm", "area": "mm^2", "volume": "mm^3" },
        });
        let parts_json = match &parts {
            Some(parts) => json!(parts
                .iter()
                .map(|part| json!({
                    "name": part.name,
                    "color": part.color,
                    "material": part.material,
                    "geometry": match &part.geometry {
                        PartGeometry::Solid(_) => "solid",
                        PartGeometry::Mesh(_) => "mesh",
                    },
                }))
                .collect::<Vec<_>>()),
            None => JsonValue::Null,
        };
        let model = json!({
            "name": name,
            "color": color,
            "solid": solid.is_some(),
            "parts": parts_json,
            "multiColor": parts.is_some(),
            "params": display_params.iter().map(|p| p.to_json()).collect::<Vec<_>>(),
            "metrics": metrics,
            "dependencies": used.iter().map(|(file, hash)| json!({
                "file": file.to_string_lossy(),
                "hash": hash.chars().take(16).collect::<String>(),
            })).collect::<Vec<_>>(),
            "warnings": warnings,
        });
        let result = json!({
            "ok": true,
            "id": id,
            "geometryHash": geometry_hash,
            "model": model,
            "source": source,
            "file": if root_file == Path::new("<inline>") { JsonValue::Null } else { json!(root_file.to_string_lossy()) },
            "kernel": self.kernel.version(),
            "timing": {
                "compileMs": round_to(compile_ms, 2),
                "evaluateMs": round_to(evaluate_ms, 2),
                "extractMs": round_to(extract_ms, 2),
                "cacheHits": cache_hits,
                "cacheMisses": cache_misses,
                "evaluatedNodes": evaluated_nodes,
            },
            "irVersion": 2,
        });

        Ok(ModelSuccess {
            id,
            result,
            mesh,
            params: display_params,
            solid: solid.clone(),
            part_ranges,
        })
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

static GLOBAL_ENGINE: OnceLock<Engine> = OnceLock::new();

pub fn global_engine() -> &'static Engine {
    GLOBAL_ENGINE.get_or_init(Engine::new)
}

pub fn build_model(options: BuildOptions) -> Result<ModelSuccess, ModelFailure> {
    global_engine().build(options)
}

fn round_to(value: f64, digits: i32) -> f64 {
    if !value.is_finite() {
        return value;
    }
    let f = 10f64.powi(digits);
    let out = (value * f).round() / f;
    if out == 0.0 {
        0.0
    } else {
        out
    }
}

fn sha256_short(text: &str) -> String {
    hash_text(text).chars().take(16).collect()
}

fn serialize_part_transforms(transforms: &HashMap<String, PartTransform>) -> String {
    let mut keys: Vec<&String> = transforms.keys().collect();
    keys.sort();
    let mut out = String::new();
    for key in keys {
        let transform = &transforms[key];
        out.push_str(&format!(
            "{key}:{:.6},{:.6},{:.6}:{:.6},{:.6},{:.6}:{:.6},{:.6},{:.6};",
            transform.translate[0],
            transform.translate[1],
            transform.translate[2],
            transform.rotate[0],
            transform.rotate[1],
            transform.rotate[2],
            transform.scale[0],
            transform.scale[1],
            transform.scale[2]
        ));
    }
    out
}

fn serialize_params(params: &HashMap<String, Value>) -> String {
    let mut keys: Vec<&String> = params.keys().collect();
    keys.sort();
    let mut out = String::new();
    for key in keys {
        if let Some(value) = params.get(key) {
            out.push_str(key);
            out.push('=');
            out.push_str(&value.to_json().to_string());
            out.push(';');
        }
    }
    out
}

fn compute_centroid(positions: &[f64], indices: &[u32]) -> Option<[f64; 3]> {
    let mut v6 = 0.0;
    let mut cx = 0.0;
    let mut cy = 0.0;
    let mut cz = 0.0;
    for tri in indices.chunks_exact(3) {
        let a = tri[0] as usize * 3;
        let b = tri[1] as usize * 3;
        let c = tri[2] as usize * 3;
        let ax = positions[a];
        let ay = positions[a + 1];
        let az = positions[a + 2];
        let bx = positions[b];
        let by = positions[b + 1];
        let bz = positions[b + 2];
        let cx2 = positions[c];
        let cy2 = positions[c + 1];
        let cz2 = positions[c + 2];
        let vol6 =
            ax * (by * cz2 - bz * cy2) + ay * (bz * cx2 - bx * cz2) + az * (bx * cy2 - by * cx2);
        v6 += vol6;
        cx += vol6 * (ax + bx + cx2);
        cy += vol6 * (ay + by + cy2);
        cz += vol6 * (az + bz + cz2);
    }
    if v6.abs() < 1e-12 {
        return None;
    }
    Some([cx / (4.0 * v6), cy / (4.0 * v6), cz / (4.0 * v6)])
}

fn mesh_bounds(mesh: &Mesh) -> Option<([f64; 3], [f64; 3])> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for chunk in mesh.positions.chunks_exact(3) {
        for axis in 0..3 {
            min[axis] = min[axis].min(chunk[axis]);
            max[axis] = max[axis].max(chunk[axis]);
        }
    }
    min[0].is_finite().then_some((min, max))
}

fn mesh_surface_area(mesh: &Mesh) -> f64 {
    let mut area = 0.0;
    for triangle in mesh.indices.chunks_exact(3) {
        let a = triangle[0] as usize * 3;
        let b = triangle[1] as usize * 3;
        let c = triangle[2] as usize * 3;
        let ab = [
            mesh.positions[b] - mesh.positions[a],
            mesh.positions[b + 1] - mesh.positions[a + 1],
            mesh.positions[b + 2] - mesh.positions[a + 2],
        ];
        let ac = [
            mesh.positions[c] - mesh.positions[a],
            mesh.positions[c + 1] - mesh.positions[a + 1],
            mesh.positions[c + 2] - mesh.positions[a + 2],
        ];
        let cross = [
            ab[1] * ac[2] - ab[2] * ac[1],
            ab[2] * ac[0] - ab[0] * ac[2],
            ab[0] * ac[1] - ab[1] * ac[0],
        ];
        area += 0.5 * (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
    }
    area
}

fn mesh_volume(mesh: &Mesh) -> f64 {
    let mut volume6 = 0.0;
    for triangle in mesh.indices.chunks_exact(3) {
        let a = triangle[0] as usize * 3;
        let b = triangle[1] as usize * 3;
        let c = triangle[2] as usize * 3;
        let ax = mesh.positions[a];
        let ay = mesh.positions[a + 1];
        let az = mesh.positions[a + 2];
        let bx = mesh.positions[b];
        let by = mesh.positions[b + 1];
        let bz = mesh.positions[b + 2];
        let cx = mesh.positions[c];
        let cy = mesh.positions[c + 1];
        let cz = mesh.positions[c + 2];
        volume6 += ax * (by * cz - bz * cy) + ay * (bz * cx - bx * cz) + az * (bx * cy - by * cx);
    }
    volume6 / 6.0
}

fn apply_part_transforms(
    parts: &mut [ColoredPart],
    transforms: &HashMap<String, PartTransform>,
) -> Result<(), LingError> {
    for part in parts {
        let Some(name) = part.name.as_deref() else {
            continue;
        };
        let Some(transform) = transforms.get(name) else {
            continue;
        };
        if transform.is_identity() {
            continue;
        }
        if transform
            .translate
            .iter()
            .chain(transform.rotate.iter())
            .chain(transform.scale.iter())
            .any(|value| !value.is_finite())
        {
            return Err(LingError::new(
                "EDIT_INVALID",
                format!("分件 '{name}' 的变换包含非有限数字。"),
            ));
        }
        if transform.scale.iter().any(|value| *value <= 0.0) {
            return Err(LingError::new(
                "EDIT_INVALID",
                format!("分件 '{name}' 的缩放必须是正数。"),
            )
            .with_hint("缩放按 [sx sy sz] 提供，每个分量必须大于 0。"));
        }
        match &part.geometry {
            PartGeometry::Mesh(mesh) => {
                part.geometry = PartGeometry::Mesh(Arc::new(crate::builtins::transform_mesh(
                    (**mesh).clone(),
                    transform.translate,
                    transform.rotate,
                    transform.scale,
                )));
            }
            PartGeometry::Solid(_) => {
                return Err(LingError::new(
                    "EDIT_UNSUPPORTED",
                    format!("分件 '{name}' 是 CAD 实体，页面变换目前只支持网格分件。"),
                )
                .with_hint("请在源码里修改 CAD 实体的变换，或使用 OBJ/GLB 网格资产。"));
            }
        }
    }
    Ok(())
}

fn combine_part_meshes(kernel: &dyn Kernel, parts: &[ColoredPart]) -> (Mesh, Vec<PartRange>) {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    let mut colors = Vec::new();
    let mut materials = Vec::new();
    let mut material_palette: Vec<String> = Vec::new();
    let mut ranges = Vec::with_capacity(parts.len());
    let mut all_normals = true;
    for part in parts {
        let mesh = match &part.geometry {
            PartGeometry::Solid(solid) => kernel.solid_mesh(solid),
            PartGeometry::Mesh(mesh) => (**mesh).clone(),
        };
        let vertex_start = positions.len() / 3;
        let index_start = indices.len();
        let vertex_count = mesh.positions.len() / 3;
        let index_count = mesh.indices.len();
        let base_vertex = (positions.len() / 3) as u32;
        positions.extend(mesh.positions);
        if let Some(part_normals) = mesh.normals {
            normals.extend(part_normals);
        } else {
            all_normals = false;
        }
        indices.extend(mesh.indices.into_iter().map(|index| index + base_vertex));
        ranges.push(PartRange {
            vertex_start,
            vertex_count,
            index_start,
            index_count,
        });
        let rgb = hex_to_rgb(&part.color);
        if let Some(part_colors) = mesh.colors {
            if part_colors.len() == vertex_count {
                colors.extend(part_colors);
            } else {
                colors.extend(std::iter::repeat([rgb[0], rgb[1], rgb[2]]).take(vertex_count));
            }
        } else {
            colors.extend(std::iter::repeat([rgb[0], rgb[1], rgb[2]]).take(vertex_count));
        }
        let material_index = match &part.material {
            Some(name) => match material_palette
                .iter()
                .position(|existing| existing == name)
            {
                Some(index) => (index + 1) as u16,
                None => {
                    material_palette.push(name.clone());
                    material_palette.len() as u16
                }
            },
            None => 0,
        };
        materials.extend(std::iter::repeat(material_index).take(vertex_count));
    }
    (
        Mesh {
            positions,
            normals: if all_normals { Some(normals) } else { None },
            indices,
            colors: Some(colors),
            materials: Some(materials),
            material_palette,
        },
        ranges,
    )
}

fn hash_mesh(mesh: &Mesh) -> String {
    let mut hasher = Sha256::new();
    for chunk in mesh.positions.chunks_exact(3) {
        for value in chunk {
            let rounded = (value * 1e4).round() / 1e4;
            hasher.update(rounded.to_be_bytes());
        }
    }
    for index in &mesh.indices {
        hasher.update(index.to_be_bytes());
    }
    format!("{:x}", hasher.finalize())
}

fn error_json(
    err: &LingError,
    source: &str,
    root_file: &Path,
    loader: Option<&Loader>,
) -> JsonValue {
    let mut obj = err.to_json();
    if let Some(loc) = &err.loc {
        let mut snippet_source = source;
        let mut is_dependency = false;
        if loc.file != "<inline>" && Path::new(&loc.file) != root_file {
            if let Some(loader) = loader {
                if let Some(dep_source) = loader.source_of(Path::new(&loc.file)) {
                    snippet_source = dep_source;
                    is_dependency = true;
                }
            }
        }
        if loc.line > 0 {
            let snippet = snippet_for(snippet_source, loc.line);
            if !snippet.is_empty() {
                obj["snippet"] = json!(snippet);
            }
        }
        if is_dependency {
            obj["sourceFile"] = json!(loc.file);
        }
    }
    obj
}

fn failure_with_error(
    err: LingError,
    source: Option<&str>,
    root_file: &Path,
    loader: Option<&Loader>,
) -> ModelFailure {
    let source_str = source.unwrap_or("");
    let error = error_json(&err, source_str, root_file, loader);
    ModelFailure {
        json: json!({
            "ok": false,
            "errors": [error],
            "source": source,
            "file": if root_file == Path::new("<inline>") { JsonValue::Null } else { json!(root_file.to_string_lossy()) },
        }),
    }
}

fn warning_json(code: &str, message: &str) -> JsonValue {
    json!({ "code": code, "message": message })
}

pub fn kernel_version_string() -> String {
    selected_kernel().version()
}
