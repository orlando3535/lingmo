use std::collections::HashSet;
use std::path::Path;

use glam::{DMat3, DMat4, DQuat, DVec3};
use serde_json::Value as JsonValue;

use crate::kernel::Mesh;

const GLB_MAGIC: u32 = 0x4654_6C67;
const CHUNK_JSON: u32 = 0x4E4F_534A;
const CHUNK_BIN: u32 = 0x004E_4942;

pub struct LoadedMesh {
    pub name: String,
    pub mesh: Mesh,
}

fn parse_glb(path: &Path) -> Result<(JsonValue, Vec<u8>), String> {
    let bytes = std::fs::read(path)
        .map_err(|error| format!("无法读取 GLB 文件 '{}': {error}", path.display()))?;
    if bytes.len() > 512 * 1024 * 1024 {
        return Err("GLB 文件超过 512 MB 上限。".to_string());
    }
    let (json_bytes, bin) = extract_chunks(&bytes)?;
    let json: JsonValue = serde_json::from_slice(json_bytes)
        .map_err(|error| format!("GLB JSON chunk 不是合法 JSON：{error}"))?;
    if json["asset"]["version"].as_str().unwrap_or("") != "2.0" {
        return Err("只支持 glTF 2.0 的 GLB 文件。".to_string());
    }
    let buffer_uri = json
        .get("buffers")
        .and_then(|buffers| buffers.get(0))
        .and_then(|buffer| buffer.get("uri"))
        .and_then(JsonValue::as_str);
    if buffer_uri.is_some() {
        return Err("GLB 的 buffer 0 不能引用外部 URI。".to_string());
    }
    Ok((json, bin))
}

/// Load the geometry of a binary glTF 2.0 (`.glb`) asset.
///
/// Supported: POSITION, NORMAL, triangle indices, node hierarchy,
/// translation/rotation/scale or matrix transforms and material
/// `baseColorFactor` as per-vertex colors. Ignored: textures, UVs, metallic
/// and roughness factors, skinning, morph targets, animation and extensions
/// such as Draco/meshopt compression.
pub fn load_glb(path: &Path) -> Result<Mesh, String> {
    let parts = load_glb_nodes(path)?;
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let mut indices = Vec::new();
    let mut colors = Vec::new();
    let mut any_colors = false;
    let mut all_normals = true;
    for part in parts {
        let base = (positions.len() / 3) as u32;
        positions.extend_from_slice(&part.mesh.positions);
        if let Some(part_normals) = part.mesh.normals.as_ref() {
            normals.extend_from_slice(part_normals);
        } else {
            all_normals = false;
        }
        if let Some(part_colors) = part.mesh.colors.as_ref() {
            colors.extend_from_slice(part_colors);
            any_colors = true;
        } else {
            colors.extend(std::iter::repeat([255, 255, 255]).take(part.mesh.positions.len() / 3));
        }
        indices.extend(part.mesh.indices.iter().map(|index| index + base));
    }
    let normals = if all_normals && normals.len() == positions.len() {
        normals
    } else {
        smooth_normals(&positions, &indices)
    };
    Ok(Mesh {
        positions,
        normals: Some(normals),
        indices,
        colors: if any_colors { Some(colors) } else { None },
        materials: None,
        material_palette: Vec::new(),
    })
}

/// Load each glTF node with geometry as a separate named mesh. The returned
/// names contain the node hierarchy path (`parent/child`) and transforms are
/// baked into the vertices; no editable hierarchy is preserved yet.
pub fn load_glb_nodes(path: &Path) -> Result<Vec<LoadedMesh>, String> {
    let (json, bin) = parse_glb(path)?;
    let nodes = json["nodes"].as_array().cloned().unwrap_or_default();
    let scenes = json["scenes"].as_array().cloned().unwrap_or_default();
    let roots = scene_roots(&json, &nodes, &scenes)?;
    let mut parts = Vec::new();
    let mut visited = HashSet::new();
    for index in roots {
        visit_node(
            &json,
            &bin,
            &nodes,
            index,
            DMat4::IDENTITY,
            "",
            &mut parts,
            &mut visited,
            0,
        )?;
    }
    if parts.is_empty() {
        return Err("GLB 中没有可用的三角形几何。".to_string());
    }
    let mut seen = HashSet::new();
    for (index, part) in parts.iter_mut().enumerate() {
        if !seen.insert(part.name.clone()) {
            part.name = format!("{}-{}", part.name, index);
        }
    }
    Ok(parts)
}

fn scene_roots(
    json: &JsonValue,
    nodes: &[JsonValue],
    scenes: &[JsonValue],
) -> Result<Vec<usize>, String> {
    if let Some(scene_index) = json["scene"].as_u64() {
        let scene = scenes
            .get(scene_index as usize)
            .ok_or_else(|| "GLB 的 scene 索引超出范围。".to_string())?;
        return Ok(scene["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(JsonValue::as_u64)
            .map(|index| index as usize)
            .collect());
    }
    if let Some(first_scene) = scenes.first() {
        return Ok(first_scene["nodes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(JsonValue::as_u64)
            .map(|index| index as usize)
            .collect());
    }
    // No scene list: treat nodes without parents as roots.
    let mut children = HashSet::new();
    for node in nodes {
        for child in node["children"].as_array().into_iter().flatten() {
            if let Some(index) = child.as_u64() {
                children.insert(index as usize);
            }
        }
    }
    Ok((0..nodes.len())
        .filter(|index| !children.contains(index))
        .collect())
}

struct SceneBuilder {
    positions: Vec<f64>,
    normals: Vec<f64>,
    indices: Vec<u32>,
    colors: Vec<[u8; 3]>,
    has_colors: bool,
    all_normals: bool,
}

impl SceneBuilder {
    fn new() -> Self {
        Self {
            positions: Vec::new(),
            normals: Vec::new(),
            indices: Vec::new(),
            colors: Vec::new(),
            has_colors: false,
            all_normals: true,
        }
    }

    fn finish(self) -> Mesh {
        let normals = if self.all_normals && self.normals.len() == self.positions.len() {
            self.normals
        } else {
            smooth_normals(&self.positions, &self.indices)
        };
        let mut positions = self.positions;
        let mut normals = Some(normals);
        convert_y_up_to_z_up(&mut positions, normals.as_mut());
        Mesh {
            positions,
            normals,
            indices: self.indices,
            colors: if self.has_colors {
                Some(self.colors)
            } else {
                None
            },
            materials: None,
            material_palette: Vec::new(),
        }
    }
}

fn extract_chunks(bytes: &[u8]) -> Result<(&[u8], Vec<u8>), String> {
    if bytes.len() < 20 {
        return Err("GLB 文件头不完整。".to_string());
    }
    let magic = u32::from_le_bytes(bytes[0..4].try_into().unwrap());
    let version = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
    if magic != GLB_MAGIC || version != 2 {
        return Err("不是 glTF 2.0 二进制 GLB 文件。".to_string());
    }
    let mut offset = 12usize;
    let mut json: Option<&[u8]> = None;
    let mut bin = Vec::new();
    while offset + 8 <= bytes.len() {
        let length = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize;
        let kind = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
        let start = offset + 8;
        let end = start
            .checked_add(length)
            .ok_or_else(|| "GLB chunk 长度溢出。".to_string())?;
        if end > bytes.len() {
            return Err("GLB chunk 超出文件范围。".to_string());
        }
        match kind {
            CHUNK_JSON => json = Some(&bytes[start..end]),
            CHUNK_BIN => bin = bytes[start..end].to_vec(),
            _ => {}
        }
        offset = end + ((4 - length % 4) % 4);
    }
    let json = json.ok_or_else(|| "GLB 缺少 JSON chunk。".to_string())?;
    if bin.is_empty() {
        return Err("GLB 缺少 BIN chunk。".to_string());
    }
    Ok((json, bin))
}

fn visit_node(
    json: &JsonValue,
    bin: &[u8],
    nodes: &[JsonValue],
    index: usize,
    parent: DMat4,
    parent_path: &str,
    parts: &mut Vec<LoadedMesh>,
    visited: &mut HashSet<usize>,
    depth: usize,
) -> Result<(), String> {
    if depth > 256 {
        return Err("GLB 节点层级超过 256 层。".to_string());
    }
    if !visited.insert(index) {
        return Err("GLB 节点层级出现循环或重复引用。".to_string());
    }
    let node = nodes
        .get(index)
        .ok_or_else(|| format!("GLB 节点索引 {index} 超出范围。"))?;
    let transform = parent * node_transform(node)?;
    let node_name = node["name"]
        .as_str()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| format!("node-{index}"));
    let path = if parent_path.is_empty() {
        node_name
    } else {
        format!("{parent_path}/{node_name}")
    };
    if let Some(mesh_index) = node["mesh"].as_u64() {
        let mesh = json
            .get("meshes")
            .and_then(|meshes| meshes.get(mesh_index as usize))
            .ok_or_else(|| format!("GLB mesh 索引 {mesh_index} 无效。"))?;
        let mut builder = SceneBuilder::new();
        for primitive in mesh["primitives"].as_array().into_iter().flatten() {
            add_primitive(json, bin, primitive, transform, &mut builder)?;
        }
        if !builder.positions.is_empty() && !builder.indices.is_empty() {
            parts.push(LoadedMesh {
                name: path.clone(),
                mesh: builder.finish(),
            });
        }
    }
    for child in node["children"].as_array().into_iter().flatten() {
        if let Some(child_index) = child.as_u64() {
            visit_node(
                json,
                bin,
                nodes,
                child_index as usize,
                transform,
                &path,
                parts,
                visited,
                depth + 1,
            )?;
        }
    }
    Ok(())
}

fn node_transform(node: &JsonValue) -> Result<DMat4, String> {
    if let Some(matrix) = node.get("matrix").and_then(JsonValue::as_array) {
        if matrix.len() != 16 {
            return Err("GLB 节点 matrix 必须是 16 个数。".to_string());
        }
        let mut values = [0.0f64; 16];
        for (slot, value) in matrix.iter().enumerate() {
            values[slot] = value
                .as_f64()
                .ok_or_else(|| "GLB 节点 matrix 含非数字。".to_string())?;
        }
        return Ok(DMat4::from_cols_array(&values));
    }
    let translation = vec3_or_default(node.get("translation"), [0.0, 0.0, 0.0])?;
    let scale = vec3_or_default(node.get("scale"), [1.0, 1.0, 1.0])?;
    let rotation = if let Some(rotation) = node.get("rotation").and_then(JsonValue::as_array) {
        if rotation.len() != 4 {
            return Err("GLB 节点 rotation 必须是 4 个数（xyzw）。".to_string());
        }
        DQuat::from_xyzw(
            rotation[0].as_f64().unwrap_or(0.0),
            rotation[1].as_f64().unwrap_or(0.0),
            rotation[2].as_f64().unwrap_or(0.0),
            rotation[3].as_f64().unwrap_or(1.0),
        )
    } else {
        DQuat::IDENTITY
    };
    Ok(DMat4::from_scale_rotation_translation(
        DVec3::from_array(scale),
        rotation,
        DVec3::from_array(translation),
    ))
}

fn vec3_or_default(value: Option<&JsonValue>, default: [f64; 3]) -> Result<[f64; 3], String> {
    let Some(value) = value else {
        return Ok(default);
    };
    let Some(array) = value.as_array() else {
        return Err("GLB 节点的 TRS 向量必须是数组。".to_string());
    };
    if array.len() != 3 {
        return Err("GLB 节点的 TRS 向量必须包含 3 个数。".to_string());
    }
    let mut out = [0.0; 3];
    for axis in 0..3 {
        out[axis] = array[axis]
            .as_f64()
            .ok_or_else(|| "GLB 节点的 TRS 向量含非数字。".to_string())?;
    }
    Ok(out)
}

fn primitive_material_color(
    json: &JsonValue,
    primitive: &JsonValue,
) -> Result<Option<[u8; 3]>, String> {
    let Some(material_index) = primitive["material"].as_u64() else {
        return Ok(None);
    };
    let material = json["materials"]
        .as_array()
        .and_then(|materials| materials.get(material_index as usize))
        .ok_or_else(|| format!("GLB material 索引 {material_index} 无效。"))?;
    let factor = material["pbrMetallicRoughness"]["baseColorFactor"].as_array();
    let linear = if let Some(factor) = factor {
        if factor.len() < 3 {
            return Err("GLB baseColorFactor 至少需要 3 个数。".to_string());
        }
        let mut channels = [0.0; 3];
        for (index, channel) in channels.iter_mut().enumerate() {
            *channel = factor[index]
                .as_f64()
                .filter(|value| value.is_finite())
                .ok_or_else(|| "GLB baseColorFactor 含非法数字。".to_string())?;
        }
        channels
    } else {
        [1.0, 1.0, 1.0]
    };
    Ok(Some([
        linear_to_srgb_u8(linear[0]),
        linear_to_srgb_u8(linear[1]),
        linear_to_srgb_u8(linear[2]),
    ]))
}

fn linear_to_srgb_u8(value: f64) -> u8 {
    let value = value.clamp(0.0, 1.0);
    let srgb = if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    };
    (srgb * 255.0).round().clamp(0.0, 255.0) as u8
}

fn add_primitive(
    json: &JsonValue,
    bin: &[u8],
    primitive: &JsonValue,
    world: DMat4,
    builder: &mut SceneBuilder,
) -> Result<(), String> {
    let mode = primitive["mode"].as_u64().unwrap_or(4);
    if mode != 4 {
        return Err(format!(
            "GLB primitive mode={mode} 不受支持；目前只支持三角形列表。"
        ));
    }
    if let Some(extensions) = primitive.get("extensions") {
        if extensions.get("KHR_draco_mesh_compression").is_some()
            || extensions.get("EXT_meshopt_compression").is_some()
        {
            return Err("GLB 使用了 Draco/meshopt 压缩，当前不支持。".to_string());
        }
    }
    let material_color = primitive_material_color(json, primitive)?;
    let positions = read_vec3_accessor(
        json,
        bin,
        primitive["attributes"]["POSITION"]
            .as_u64()
            .ok_or_else(|| "GLB primitive 缺少 POSITION。".to_string())? as usize,
    )?;
    if positions.is_empty() {
        return Ok(());
    }
    let base_vertex = (builder.positions.len() / 3) as u32;
    let linear = DMat3::from_mat4(world);
    let normal_matrix = linear
        .try_inverse()
        .map(|inverse| inverse.transpose())
        .unwrap_or(linear);

    for point in &positions {
        let transformed = world.transform_point3(DVec3::from_array(*point));
        builder
            .positions
            .extend_from_slice(&[transformed.x, transformed.y, transformed.z]);
        if let Some(color) = material_color {
            builder.has_colors = true;
            builder.colors.push(color);
        } else {
            builder.colors.push([255, 255, 255]);
        }
    }
    if let Some(normal_accessor) = primitive["attributes"]["NORMAL"].as_u64() {
        let normals = read_vec3_accessor(json, bin, normal_accessor as usize)?;
        if normals.len() != positions.len() {
            return Err("GLB primitive 的 POSITION/NORMAL 数量不一致。".to_string());
        }
        for normal in &normals {
            let transformed = (normal_matrix * DVec3::from_array(*normal))
                .try_normalize()
                .unwrap_or(DVec3::ZERO);
            builder
                .normals
                .extend_from_slice(&[transformed.x, transformed.y, transformed.z]);
        }
    } else {
        builder.all_normals = false;
    }

    let indices: Vec<u32> = if let Some(index_accessor) = primitive["indices"].as_u64() {
        read_index_accessor(json, bin, index_accessor as usize)?
    } else {
        (0..positions.len() as u32).collect()
    };
    if indices.len() % 3 != 0 {
        return Err("GLB primitive 的三角形索引数量不是 3 的倍数。".to_string());
    }
    builder
        .indices
        .extend(indices.into_iter().map(|index| index + base_vertex));
    Ok(())
}

fn read_vec3_accessor(
    json: &JsonValue,
    bin: &[u8],
    accessor_index: usize,
) -> Result<Vec<[f64; 3]>, String> {
    let (data, accessor, _view, stride, count) = accessor_info(json, bin, accessor_index, 12)?;
    if accessor["componentType"].as_u64() != Some(5126) || accessor["type"].as_str() != Some("VEC3")
    {
        return Err("GLB POSITION/NORMAL 需要 FLOAT VEC3 accessor。".to_string());
    }
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let start = data + index * stride;
        out.push([
            f32::from_le_bytes(bin[start..start + 4].try_into().unwrap()) as f64,
            f32::from_le_bytes(bin[start + 4..start + 8].try_into().unwrap()) as f64,
            f32::from_le_bytes(bin[start + 8..start + 12].try_into().unwrap()) as f64,
        ]);
    }
    Ok(out)
}

fn read_index_accessor(
    json: &JsonValue,
    bin: &[u8],
    accessor_index: usize,
) -> Result<Vec<u32>, String> {
    let accessor = json["accessors"]
        .get(accessor_index)
        .ok_or_else(|| format!("GLB accessor 索引 {accessor_index} 无效。"))?;
    let component = accessor["componentType"].as_u64().unwrap_or(0);
    let size = match component {
        5121 => 1,
        5123 => 2,
        5125 => 4,
        _ => return Err("GLB 索引 accessor 需要 UNSIGNED_BYTE/SHORT/INT。".to_string()),
    };
    let (data, accessor, _view, stride, count) = accessor_info(json, bin, accessor_index, size)?;
    if accessor["type"].as_str() != Some("SCALAR") {
        return Err("GLB 索引 accessor 必须是 SCALAR。".to_string());
    }
    let mut out = Vec::with_capacity(count);
    for index in 0..count {
        let start = data + index * stride;
        let value = match component {
            5121 => bin[start] as u32,
            5123 => u16::from_le_bytes(bin[start..start + 2].try_into().unwrap()) as u32,
            5125 => u32::from_le_bytes(bin[start..start + 4].try_into().unwrap()),
            _ => unreachable!(),
        };
        out.push(value);
    }
    Ok(out)
}

/// Returns (first byte, accessor JSON, buffer view JSON, stride, count).
fn accessor_info<'a>(
    json: &'a JsonValue,
    bin: &[u8],
    accessor_index: usize,
    element_size: usize,
) -> Result<(usize, &'a JsonValue, &'a JsonValue, usize, usize), String> {
    let accessor = json["accessors"]
        .get(accessor_index)
        .ok_or_else(|| format!("GLB accessor 索引 {accessor_index} 无效。"))?;
    if accessor.get("sparse").is_some_and(|value| !value.is_null()) {
        return Err("GLB sparse accessor 当前不支持。".to_string());
    }
    let view_index = accessor["bufferView"]
        .as_u64()
        .ok_or_else(|| "GLB accessor 缺少 bufferView。".to_string())? as usize;
    let view = json["bufferViews"]
        .get(view_index)
        .ok_or_else(|| format!("GLB bufferView 索引 {view_index} 无效。"))?;
    if view["buffer"].as_u64().unwrap_or(0) != 0 {
        return Err("GLB 场景引用了非 0 号 buffer。".to_string());
    }
    let view_offset = view["byteOffset"].as_u64().unwrap_or(0) as usize;
    let view_length = view["byteLength"]
        .as_u64()
        .ok_or_else(|| "GLB bufferView 缺少 byteLength。".to_string())?
        as usize;
    let count = accessor["count"]
        .as_u64()
        .ok_or_else(|| "GLB accessor 缺少 count。".to_string())? as usize;
    let stride = view["byteStride"]
        .as_u64()
        .map(|value| value as usize)
        .unwrap_or(element_size);
    if stride < element_size {
        return Err("GLB accessor stride 小于元素大小。".to_string());
    }
    let accessor_offset = accessor["byteOffset"].as_u64().unwrap_or(0) as usize;
    let start = view_offset
        .checked_add(accessor_offset)
        .ok_or_else(|| "GLB accessor 偏移溢出。".to_string())?;
    let needed = count
        .checked_mul(stride)
        .ok_or_else(|| "GLB accessor 大小溢出。".to_string())?;
    if start + needed > view_offset + view_length || start + needed > bin.len() {
        return Err("GLB accessor 超出 bufferView/BIN 范围。".to_string());
    }
    Ok((start, accessor, view, stride, count))
}

fn smooth_normals(positions: &[f64], indices: &[u32]) -> Vec<f64> {
    let mut accumulated = vec![DVec3::ZERO; positions.len() / 3];
    for triangle in indices.chunks_exact(3) {
        let ia = triangle[0] as usize;
        let ib = triangle[1] as usize;
        let ic = triangle[2] as usize;
        if ia >= accumulated.len() || ib >= accumulated.len() || ic >= accumulated.len() {
            continue;
        }
        let a = DVec3::new(
            positions[ia * 3],
            positions[ia * 3 + 1],
            positions[ia * 3 + 2],
        );
        let b = DVec3::new(
            positions[ib * 3],
            positions[ib * 3 + 1],
            positions[ib * 3 + 2],
        );
        let c = DVec3::new(
            positions[ic * 3],
            positions[ic * 3 + 1],
            positions[ic * 3 + 2],
        );
        let normal = (b - a).cross(c - a);
        accumulated[ia] += normal;
        accumulated[ib] += normal;
        accumulated[ic] += normal;
    }
    accumulated
        .into_iter()
        .flat_map(|normal| {
            let normal = normal.try_normalize().unwrap_or(DVec3::ZERO);
            [normal.x, normal.y, normal.z]
        })
        .collect()
}

fn convert_y_up_to_z_up(positions: &mut [f64], mut normals: Option<&mut Vec<f64>>) {
    for chunk in positions.chunks_exact_mut(3) {
        let (x, y, z) = (chunk[0], chunk[1], chunk[2]);
        chunk[0] = x;
        chunk[1] = -z;
        chunk[2] = y;
    }
    if let Some(normals) = normals.as_mut() {
        for chunk in normals.chunks_exact_mut(3) {
            let (x, y, z) = (chunk[0], chunk[1], chunk[2]);
            chunk[0] = x;
            chunk[1] = -z;
            chunk[2] = y;
        }
    }
}
