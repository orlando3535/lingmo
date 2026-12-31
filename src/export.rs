use std::fmt::Write as _;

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
        other => Err(format!("不支持的导出格式 '{other}'。目前支持：stl、obj。")),
    }
}
