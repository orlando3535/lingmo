use std::fmt::Write as _;

use serde_json::json;

use crate::model::Mesh;

fn face_normal(positions: &[f64], ia: usize, ib: usize, ic: usize) -> [f64; 3] {
    let a = [positions[ia], positions[ia + 1], positions[ia + 2]];
    let b = [positions[ib], positions[ib + 1], positions[ib + 2]];
    let c = [positions[ic], positions[ic + 1], positions[ic + 2]];
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if l > 1e-12 {
        [n[0] / l, n[1] / l, n[2] / l]
    } else {
        [0.0, 0.0, 0.0]
    }
}

pub fn mesh_to_stl(mesh: &Mesh, name: &str) -> Vec<u8> {
    let tri_count = mesh.indices.len() / 3;
    let mut out = vec![0u8; 84 + tri_count * 50];
    let header = format!("LingMo {name}");
    let header_bytes = header.as_bytes();
    let copy_len = header_bytes.len().min(79);
    out[..copy_len].copy_from_slice(&header_bytes[..copy_len]);
    out[80..84].copy_from_slice(&(tri_count as u32).to_le_bytes());
    let mut offset = 84;
    for tri in mesh.indices.chunks_exact(3) {
        let ia = tri[0] as usize * 3;
        let ib = tri[1] as usize * 3;
        let ic = tri[2] as usize * 3;
        let n = face_normal(&mesh.positions, ia, ib, ic);
        for v in n {
            out[offset..offset + 4].copy_from_slice(&(v as f32).to_le_bytes());
            offset += 4;
        }
        for idx in [ia, ib, ic] {
            for k in 0..3 {
                out[offset..offset + 4]
                    .copy_from_slice(&(mesh.positions[idx + k] as f32).to_le_bytes());
                offset += 4;
            }
        }
        out[offset..offset + 2].copy_from_slice(&0u16.to_le_bytes());
        offset += 2;
    }
    out
}

pub fn mesh_to_obj(mesh: &Mesh, name: &str) -> String {
    let mut out = String::new();
    out.push_str("# LingMo export\n# units: millimetres\n");
    let _ = writeln!(
        out,
        "o {}",
        name.chars()
            .map(|c| if c.is_whitespace() { '_' } else { c })
            .collect::<String>()
    );
    for chunk in mesh.positions.chunks_exact(3) {
        let _ = writeln!(out, "v {} {} {}", chunk[0], chunk[1], chunk[2]);
    }
    let has_normals = mesh
        .normals
        .as_ref()
        .map(|n| n.len() == mesh.positions.len())
        .unwrap_or(false);
    if has_normals {
        let normals = mesh.normals.as_ref().unwrap();
        for chunk in normals.chunks_exact(3) {
            let _ = writeln!(out, "vn {} {} {}", chunk[0], chunk[1], chunk[2]);
        }
        for tri in mesh.indices.chunks_exact(3) {
            let a = tri[0] + 1;
            let b = tri[1] + 1;
            let c = tri[2] + 1;
            let _ = writeln!(out, "f {a}//{a} {b}//{b} {c}//{c}");
        }
    } else {
        for tri in mesh.indices.chunks_exact(3) {
            let _ = writeln!(out, "f {} {} {}", tri[0] + 1, tri[1] + 1, tri[2] + 1);
        }
    }
    out
}

fn srgb_to_linear(channel: u8) -> f32 {
    let value = channel as f32 / 255.0;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn z_up_to_y_up(value: [f64; 3]) -> [f32; 3] {
    [value[0] as f32, value[2] as f32, -value[1] as f32]
}

fn pad4(bytes: &mut Vec<u8>, fill: u8) {
    while bytes.len() % 4 != 0 {
        bytes.push(fill);
    }
}

/// Export a single-node GLB with geometry, normals, per-vertex colors and
/// indices. Coordinates are written in millimetres (asset.extras.units=mm)
/// and converted from LingMo Z-up to glTF Y-up. Material presets are not
/// exported; consumers get one neutral material and COLOR_0.
pub fn mesh_to_glb(mesh: &Mesh, name: &str) -> Result<Vec<u8>, String> {
    if mesh.positions.len() % 3 != 0 {
        return Err("GLB 导出失败：顶点数组长度不是 3 的倍数。".to_string());
    }
    if mesh.indices.is_empty() || mesh.indices.len() % 3 != 0 {
        return Err("GLB 导出需要非空且数量为 3 的倍数的三角形索引。".to_string());
    }
    let vertex_count = mesh.positions.len() / 3;
    if mesh
        .indices
        .iter()
        .any(|index| *index as usize >= vertex_count)
    {
        return Err("GLB 导出失败：索引超出顶点范围。".to_string());
    }
    let normals = mesh
        .normals
        .as_ref()
        .filter(|normals| normals.len() == mesh.positions.len());
    if mesh.normals.is_some() && normals.is_none() {
        return Err("GLB 导出失败：法线数组长度与顶点数量不一致。".to_string());
    }
    let colors = mesh
        .colors
        .as_ref()
        .filter(|colors| colors.len() == vertex_count);
    if mesh.colors.is_some() && colors.is_none() {
        return Err("GLB 导出失败：颜色数组长度与顶点数量不一致。".to_string());
    }

    let mut bin = Vec::new();
    let mut views: Vec<serde_json::Value> = Vec::new();
    let mut accessors: Vec<serde_json::Value> = Vec::new();
    let mut attributes = serde_json::Map::new();

    let position_start = bin.len();
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for chunk in mesh.positions.chunks_exact(3) {
        let position = z_up_to_y_up([chunk[0], chunk[1], chunk[2]]);
        for axis in 0..3 {
            min[axis] = min[axis].min(position[axis]);
            max[axis] = max[axis].max(position[axis]);
        }
        for value in position {
            bin.extend_from_slice(&value.to_le_bytes());
        }
    }
    views.push(json!({
        "buffer": 0,
        "byteOffset": position_start,
        "byteLength": bin.len() - position_start,
        "target": 34962
    }));
    accessors.push(json!({
        "bufferView": 0,
        "componentType": 5126,
        "count": vertex_count,
        "type": "VEC3",
        "min": min,
        "max": max
    }));
    attributes.insert("POSITION".to_string(), json!(0));

    if let Some(normals) = normals {
        let start = bin.len();
        for chunk in normals.chunks_exact(3) {
            for value in z_up_to_y_up([chunk[0], chunk[1], chunk[2]]) {
                bin.extend_from_slice(&value.to_le_bytes());
            }
        }
        let view = views.len();
        let accessor = accessors.len();
        views.push(json!({
            "buffer": 0,
            "byteOffset": start,
            "byteLength": bin.len() - start,
            "target": 34962
        }));
        accessors.push(json!({
            "bufferView": view,
            "componentType": 5126,
            "count": vertex_count,
            "type": "VEC3"
        }));
        attributes.insert("NORMAL".to_string(), json!(accessor));
    }

    if let Some(colors) = colors {
        let start = bin.len();
        for color in colors {
            for value in [
                srgb_to_linear(color[0]),
                srgb_to_linear(color[1]),
                srgb_to_linear(color[2]),
                1.0,
            ] {
                bin.extend_from_slice(&value.to_le_bytes());
            }
        }
        let view = views.len();
        let accessor = accessors.len();
        views.push(json!({
            "buffer": 0,
            "byteOffset": start,
            "byteLength": bin.len() - start,
            "target": 34962
        }));
        accessors.push(json!({
            "bufferView": view,
            "componentType": 5126,
            "count": vertex_count,
            "type": "VEC4"
        }));
        attributes.insert("COLOR_0".to_string(), json!(accessor));
    }

    let index_start = bin.len();
    for index in &mesh.indices {
        bin.extend_from_slice(&index.to_le_bytes());
    }
    let index_view = views.len();
    let index_accessor = accessors.len();
    views.push(json!({
        "buffer": 0,
        "byteOffset": index_start,
        "byteLength": bin.len() - index_start,
        "target": 34963
    }));
    accessors.push(json!({
        "bufferView": index_view,
        "componentType": 5125,
        "count": mesh.indices.len(),
        "type": "SCALAR"
    }));
    pad4(&mut bin, 0);

    let document = json!({
        "asset": {
            "version": "2.0",
            "generator": format!("LingMo {}", env!("CARGO_PKG_VERSION")),
            "extras": { "units": "mm" }
        },
        "scene": 0,
        "scenes": [{ "name": name, "nodes": [0] }],
        "nodes": [{ "name": name, "mesh": 0 }],
        "meshes": [{
            "name": name,
            "primitives": [{
                "attributes": attributes,
                "indices": index_accessor,
                "material": 0,
                "mode": 4
            }]
        }],
        "materials": [{
            "name": "LingMo default",
            "pbrMetallicRoughness": {
                "baseColorFactor": [1.0, 1.0, 1.0, 1.0],
                "metallicFactor": 0.0,
                "roughnessFactor": 0.55
            }
        }],
        "accessors": accessors,
        "bufferViews": views,
        "buffers": [{ "byteLength": bin.len() }]
    });
    let mut json_bytes =
        serde_json::to_vec(&document).map_err(|error| format!("GLB JSON 序列化失败：{error}"))?;
    pad4(&mut json_bytes, b' ');

    let mut out = Vec::with_capacity(12 + 8 + json_bytes.len() + 8 + bin.len());
    out.extend_from_slice(&0x4654_6C67u32.to_le_bytes());
    out.extend_from_slice(&2u32.to_le_bytes());
    let total = (12 + 8 + json_bytes.len() + 8 + bin.len()) as u32;
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x4E4F_534Au32.to_le_bytes());
    out.extend_from_slice(&json_bytes);
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(&0x004E_4942u32.to_le_bytes());
    out.extend_from_slice(&bin);
    Ok(out)
}

pub struct Exported {
    pub data: Vec<u8>,
    pub mime: &'static str,
    pub extension: &'static str,
}

pub fn export_mesh(mesh: &Mesh, format: &str, name: &str) -> Result<Exported, String> {
    match format.to_ascii_lowercase().as_str() {
        "stl" => Ok(Exported {
            data: mesh_to_stl(mesh, name),
            mime: "model/stl",
            extension: "stl",
        }),
        "obj" => Ok(Exported {
            data: mesh_to_obj(mesh, name).into_bytes(),
            mime: "text/plain",
            extension: "obj",
        }),
        "glb" => Ok(Exported {
            data: mesh_to_glb(mesh, name)?,
            mime: "model/gltf-binary",
            extension: "glb",
        }),
        other => Err(format!(
            "不支持的导出格式 '{other}'。目前支持：stl、obj、glb。"
        )),
    }
}
