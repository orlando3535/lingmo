use std::collections::HashMap;
use std::path::Path;

use glam::DVec3;

use crate::kernel::Mesh;

/// Load a Wavefront OBJ mesh. Only vertex positions, vertex normals, and
/// triangulated faces are consumed; materials, UVs, and object names are
/// intentionally ignored for the first mesh-asset pass.
pub fn load_obj(path: &Path) -> Result<Mesh, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("无法读取 OBJ 文件 '{}': {error}", path.display()))?;
    if text.len() > 512 * 1024 * 1024 {
        return Err("OBJ 文件超过 512 MB 上限。".to_string());
    }

    let mut positions: Vec<[f64; 3]> = Vec::new();
    let mut normals: Vec<[f64; 3]> = Vec::new();
    let mut triangles: Vec<[(usize, Option<usize>); 3]> = Vec::new();

    for (line_number, raw_line) in text.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.first().copied() {
            Some("v") => {
                if parts.len() < 4 {
                    return Err(format!("OBJ 第 {} 行：v 需要 x y z。", line_number + 1));
                }
                let point = [
                    parse_f64(parts[1], line_number)?,
                    parse_f64(parts[2], line_number)?,
                    parse_f64(parts[3], line_number)?,
                ];
                positions.push(point);
            }
            Some("vn") => {
                if parts.len() < 4 {
                    return Err(format!("OBJ 第 {} 行：vn 需要 x y z。", line_number + 1));
                }
                normals.push([
                    parse_f64(parts[1], line_number)?,
                    parse_f64(parts[2], line_number)?,
                    parse_f64(parts[3], line_number)?,
                ]);
            }
            Some("f") => {
                if parts.len() < 4 {
                    return Err(format!(
                        "OBJ 第 {} 行：f 至少需要 3 个顶点。",
                        line_number + 1
                    ));
                }
                let mut corners = Vec::with_capacity(parts.len() - 1);
                for token in &parts[1..] {
                    corners.push(parse_corner(
                        token,
                        positions.len(),
                        normals.len(),
                        line_number,
                    )?);
                }
                for index in 1..corners.len() - 1 {
                    triangles.push([corners[0], corners[index], corners[index + 1]]);
                }
            }
            Some("vt") | Some("o") | Some("g") | Some("s") | Some("usemtl") | Some("mtllib") => {}
            _ => {}
        }
    }

    if positions.is_empty() || triangles.is_empty() {
        return Err("OBJ 中没有可用的顶点/面数据。".to_string());
    }
    let all_have_normals = triangles
        .iter()
        .all(|triangle| triangle.iter().all(|(_, normal)| normal.is_some()));

    if all_have_normals {
        let mut vertex_map: HashMap<(usize, usize), u32> = HashMap::new();
        let mut out_positions = Vec::new();
        let mut out_normals = Vec::new();
        let mut indices = Vec::with_capacity(triangles.len() * 3);
        for triangle in &triangles {
            for (vertex, normal) in triangle {
                let normal = normal.expect("checked all corners");
                let key = (*vertex, normal);
                let index = *vertex_map.entry(key).or_insert_with(|| {
                    let index = (out_positions.len() / 3) as u32;
                    let point = positions[*vertex];
                    out_positions.extend_from_slice(&point);
                    out_normals.extend_from_slice(&normals[normal]);
                    index
                });
                indices.push(index);
            }
        }
        return Ok(Mesh {
            positions: out_positions,
            normals: Some(out_normals),
            indices,
            colors: None,
            materials: None,
            material_palette: Vec::new(),
        });
    }

    let mut accumulated = vec![DVec3::ZERO; positions.len()];
    for triangle in &triangles {
        let ia = triangle[0].0;
        let ib = triangle[1].0;
        let ic = triangle[2].0;
        let a = DVec3::from_array(positions[ia]);
        let b = DVec3::from_array(positions[ib]);
        let c = DVec3::from_array(positions[ic]);
        let face_normal = (b - a).cross(c - a);
        accumulated[ia] += face_normal;
        accumulated[ib] += face_normal;
        accumulated[ic] += face_normal;
    }
    let smooth_normals: Vec<[f64; 3]> = accumulated
        .into_iter()
        .map(|normal| {
            let normalized = normal.try_normalize().unwrap_or(DVec3::ZERO);
            [normalized.x, normalized.y, normalized.z]
        })
        .collect();
    let mut indices = Vec::with_capacity(triangles.len() * 3);
    for triangle in &triangles {
        for (vertex, _) in triangle {
            indices.push(*vertex as u32);
        }
    }
    Ok(Mesh {
        positions: positions.into_iter().flatten().collect(),
        normals: Some(smooth_normals.into_iter().flatten().collect()),
        indices,
        colors: None,
        materials: None,
        material_palette: Vec::new(),
    })
}

fn parse_f64(token: &str, line_number: usize) -> Result<f64, String> {
    let value: f64 = token
        .parse()
        .map_err(|_| format!("OBJ 第 {} 行：无效数字 '{}'。", line_number + 1, token))?;
    if !value.is_finite() {
        return Err(format!("OBJ 第 {} 行：数字不是有限值。", line_number + 1));
    }
    Ok(value)
}

fn parse_corner(
    token: &str,
    vertex_count: usize,
    normal_count: usize,
    line_number: usize,
) -> Result<(usize, Option<usize>), String> {
    let parts: Vec<&str> = token.split('/').collect();
    if parts.is_empty() || parts[0].is_empty() {
        return Err(format!(
            "OBJ 第 {} 行：无效面顶点 '{}'。",
            line_number + 1,
            token
        ));
    }
    let vertex = parse_index(parts[0], vertex_count, line_number, "顶点")?;
    let normal = if parts.len() >= 3 && !parts[2].is_empty() {
        Some(parse_index(parts[2], normal_count, line_number, "法线")?)
    } else {
        None
    };
    Ok((vertex, normal))
}

fn parse_index(token: &str, count: usize, line_number: usize, kind: &str) -> Result<usize, String> {
    let raw: i64 = token.parse().map_err(|_| {
        format!(
            "OBJ 第 {} 行：无效{kind}索引 '{}'。",
            line_number + 1,
            token
        )
    })?;
    if raw == 0 {
        return Err(format!(
            "OBJ 第 {} 行：{kind}索引不能为 0。",
            line_number + 1
        ));
    }
    let resolved = if raw > 0 { raw - 1 } else { count as i64 + raw };
    if resolved < 0 || resolved as usize >= count {
        return Err(format!(
            "OBJ 第 {} 行：{kind}索引 {} 超出范围。",
            line_number + 1,
            raw
        ));
    }
    Ok(resolved as usize)
}
