use std::collections::HashMap;

use crate::color::{hex_to_rgb, normalize_color, DEFAULT_BACKGROUND, DEFAULT_COLOR};
use crate::model::Mesh;

pub const VIEW_NAMES: &[&str] = &[
    "iso", "iso2", "front", "back", "right", "left", "top", "bottom",
];

struct ViewSpec {
    eye: [f64; 3],
    up: [f64; 3],
}

fn resolve_view(
    view: &str,
    azimuth: Option<f64>,
    elevation: Option<f64>,
) -> Result<ViewSpec, String> {
    if azimuth.is_some() || elevation.is_some() {
        let (Some(az), Some(el)) = (azimuth, elevation) else {
            return Err("azimuth 和 elevation 必须同时提供。".to_string());
        };
        let az = az.to_radians();
        let el = el.to_radians();
        return Ok(ViewSpec {
            eye: [el.cos() * az.cos(), el.cos() * az.sin(), el.sin()],
            up: [0.0, 0.0, 1.0],
        });
    }
    view_spec(view)
}

fn view_spec(name: &str) -> Result<ViewSpec, String> {
    let (eye, up) = match name {
        "iso" => ([1.0, -1.0, 1.0], [0.0, 0.0, 1.0]),
        "iso2" => ([-1.0, -1.0, 1.0], [0.0, 0.0, 1.0]),
        "front" => ([0.0, -1.0, 0.0], [0.0, 0.0, 1.0]),
        "back" => ([0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
        "right" => ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        "left" => ([-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
        "top" => ([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]),
        "bottom" => ([0.0, 0.0, -1.0], [0.0, 1.0, 0.0]),
        other => {
            return Err(format!(
                "未知视图 '{other}'。可用视图：{}。",
                VIEW_NAMES.join("、")
            ))
        }
    };
    Ok(ViewSpec { eye, up })
}

#[derive(Clone, Copy)]
struct Material {
    ambient: f64,
    diffuse: f64,
    specular: f64,
    shininess: f64,
    metallic: f64,
    roughness: f64,
    reflection: f64,
    rim: f64,
}

pub fn validate_material(name: &str) -> Result<(), String> {
    material_preset(name).map(|_| ())
}

fn material_preset(name: &str) -> Result<Material, String> {
    let material = match name.trim().to_ascii_lowercase().as_str() {
        "" | "plastic" | "product" => Material {
            ambient: 0.26,
            diffuse: 0.66,
            specular: 0.28,
            shininess: 56.0,
            metallic: 0.0,
            roughness: 0.35,
            reflection: 0.25,
            rim: 0.20,
        },
        "matte" => Material {
            ambient: 0.36,
            diffuse: 0.64,
            specular: 0.05,
            shininess: 12.0,
            metallic: 0.0,
            roughness: 0.85,
            reflection: 0.05,
            rim: 0.08,
        },
        "metal" | "steel" => Material {
            ambient: 0.18,
            diffuse: 0.56,
            specular: 0.65,
            shininess: 96.0,
            metallic: 0.85,
            roughness: 0.28,
            reflection: 0.80,
            rim: 0.60,
        },
        "chrome" => Material {
            ambient: 0.14,
            diffuse: 0.38,
            specular: 0.95,
            shininess: 150.0,
            metallic: 1.0,
            roughness: 0.05,
            reflection: 1.0,
            rim: 0.75,
        },
        "rubber" => Material {
            ambient: 0.38,
            diffuse: 0.58,
            specular: 0.02,
            shininess: 6.0,
            metallic: 0.0,
            roughness: 0.95,
            reflection: 0.03,
            rim: 0.04,
        },
        "glossy" | "gloss" => Material {
            ambient: 0.22,
            diffuse: 0.64,
            specular: 0.45,
            shininess: 90.0,
            metallic: 0.0,
            roughness: 0.12,
            reflection: 0.50,
            rim: 0.30,
        },
        other => {
            return Err(format!(
                "未知渲染材质 '{other}'；可用 plastic、matte、metal、chrome、rubber、glossy。"
            ))
        }
    };
    Ok(material)
}

#[derive(Clone, Copy)]
struct Environment {
    top: [f64; 3],
    bottom: [f64; 3],
    key: [f64; 3],
    key_gain: f64,
    fill: [f64; 3],
    fill_gain: f64,
    rim: [f64; 3],
    rim_gain: f64,
}

fn environment_preset(name: &str) -> Result<Environment, String> {
    let environment = match name.trim().to_ascii_lowercase().as_str() {
        "" | "studio" => Environment {
            top: [0.62, 0.67, 0.75],
            bottom: [0.30, 0.33, 0.37],
            key: [1.0, 0.98, 0.94],
            key_gain: 1.15,
            fill: [0.80, 0.88, 1.0],
            fill_gain: 0.42,
            rim: [1.0, 1.0, 1.0],
            rim_gain: 0.55,
        },
        "soft" | "bright" => Environment {
            top: [0.78, 0.82, 0.88],
            bottom: [0.50, 0.53, 0.57],
            key: [1.0, 0.99, 0.97],
            key_gain: 0.75,
            fill: [0.86, 0.92, 1.0],
            fill_gain: 0.70,
            rim: [1.0, 1.0, 1.0],
            rim_gain: 0.30,
        },
        "dark" | "dramatic" => Environment {
            top: [0.16, 0.18, 0.22],
            bottom: [0.035, 0.04, 0.05],
            key: [1.0, 0.98, 0.94],
            key_gain: 1.45,
            fill: [0.75, 0.82, 1.0],
            fill_gain: 0.12,
            rim: [1.0, 1.0, 1.0],
            rim_gain: 0.65,
        },
        "none" | "flat" => Environment {
            top: [0.0, 0.0, 0.0],
            bottom: [0.0, 0.0, 0.0],
            key: [0.0, 0.0, 0.0],
            key_gain: 0.0,
            fill: [0.0, 0.0, 0.0],
            fill_gain: 0.0,
            rim: [0.0, 0.0, 0.0],
            rim_gain: 0.0,
        },
        other => {
            return Err(format!(
                "未知渲染环境 '{other}'；可用 studio、soft、dark、none。"
            ))
        }
    };
    Ok(environment)
}

fn studio_environment(
    dir: [f64; 3],
    environment: Environment,
    key_dir: [f64; 3],
    fill_dir: [f64; 3],
    rim_dir: [f64; 3],
) -> [f64; 3] {
    let t = ((dir[2] + 1.0) * 0.5).clamp(0.0, 1.0);
    let mut color = mix(environment.bottom, environment.top, t);
    let key = dot(dir, key_dir).max(0.0).powf(6.0);
    color = add(color, mul(environment.key, key * environment.key_gain));
    let fill = dot(dir, fill_dir).max(0.0).powf(5.0);
    color = add(color, mul(environment.fill, fill * environment.fill_gain));
    let rim = dot(dir, rim_dir).max(0.0).powf(8.0);
    color = add(color, mul(environment.rim, rim * environment.rim_gain));
    [color[0].min(2.4), color[1].min(2.4), color[2].min(2.4)]
}

#[derive(Clone)]
pub struct RenderOptions {
    pub view: String,
    pub width: usize,
    pub height: usize,
    pub ss: usize,
    pub margin: f64,
    pub color: String,
    pub background: String,
    /// Lighting response preset: plastic/product, matte, metal/steel, chrome,
    /// rubber or glossy/gloss.
    pub material: String,
    /// Procedural environment preset used for reflections: studio, soft, dark or none.
    pub environment: String,
    pub edges: bool,
    pub edge_angle: f64,
    pub edge_width: f64,
    pub gradient: bool,
    pub gap: usize,
    pub views: Vec<String>,
    /// Optional custom camera: azimuth (from +X toward +Y) in degrees.
    pub azimuth: Option<f64>,
    /// Optional custom camera: elevation above the XY plane in degrees.
    pub elevation: Option<f64>,
    /// Render the background transparent (RGBA PNG).
    pub transparent: bool,
    /// Draw a soft screen-space ground shadow under the model.
    pub shadow: bool,
}

impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            view: "iso".to_string(),
            width: 900,
            height: 675,
            ss: 2,
            margin: 0.085,
            color: DEFAULT_COLOR.to_string(),
            background: DEFAULT_BACKGROUND.to_string(),
            material: "product".to_string(),
            environment: "studio".to_string(),
            edges: true,
            edge_angle: 25.0,
            edge_width: 1.15,
            gradient: true,
            gap: 10,
            views: vec![
                "iso".to_string(),
                "front".to_string(),
                "top".to_string(),
                "right".to_string(),
            ],
            azimuth: None,
            elevation: None,
            transparent: false,
            shadow: true,
        }
    }
}

pub struct RenderedImage {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
    pub views: Vec<String>,
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn length(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}
fn normalize(a: [f64; 3]) -> [f64; 3] {
    let l = length(a);
    if l > 1e-12 {
        [a[0] / l, a[1] / l, a[2] / l]
    } else {
        [0.0, 0.0, 1.0]
    }
}
fn neg(a: [f64; 3]) -> [f64; 3] {
    [-a[0], -a[1], -a[2]]
}
fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[derive(Clone, Copy)]
struct Edge {
    a: u32,
    b: u32,
    count: u32,
    min_dot: f64,
}

struct Prepared {
    normals: Vec<f64>,
    face_normals: Vec<f64>,
    edges: Vec<Edge>,
}

struct Camera {
    right: [f64; 3],
    cam_up: [f64; 3],
    forward: [f64; 3],
    scale: f64,
    cx: f64,
    cy: f64,
}

impl Camera {
    fn project_point(&self, point: [f64; 3]) -> (f64, f64) {
        let u = point[0] * self.right[0] + point[1] * self.right[1] + point[2] * self.right[2];
        let v = point[0] * self.cam_up[0] + point[1] * self.cam_up[1] + point[2] * self.cam_up[2];
        (self.cx + self.scale * u, self.cy - self.scale * v)
    }

    fn project(&self, positions: &[f64], i: usize) -> (f64, f64, f64) {
        let x = positions[i * 3];
        let y = positions[i * 3 + 1];
        let z = positions[i * 3 + 2];
        let u = x * self.right[0] + y * self.right[1] + z * self.right[2];
        let v = x * self.cam_up[0] + y * self.cam_up[1] + z * self.cam_up[2];
        let depth = x * self.forward[0] + y * self.forward[1] + z * self.forward[2];
        (self.cx + self.scale * u, self.cy - self.scale * v, depth)
    }
}

fn make_camera(
    view: &str,
    azimuth: Option<f64>,
    elevation: Option<f64>,
    positions: &[f64],
    width: usize,
    height: usize,
    margin: f64,
) -> Result<Camera, String> {
    let preset = resolve_view(view, azimuth, elevation)?;
    let eye = normalize(preset.eye);
    let forward = neg(eye);
    let mut up = preset.up;
    if dot(normalize(up), forward).abs() > 0.999 {
        up = [0.0, 1.0, 0.0];
        if dot(normalize(up), forward).abs() > 0.999 {
            up = [0.0, 0.0, 1.0];
        }
    }
    let right = normalize(cross(forward, up));
    let cam_up = normalize(cross(right, forward));
    let mut min_u = f64::INFINITY;
    let mut max_u = f64::NEG_INFINITY;
    let mut min_v = f64::INFINITY;
    let mut max_v = f64::NEG_INFINITY;
    for chunk in positions.chunks_exact(3) {
        let u = chunk[0] * right[0] + chunk[1] * right[1] + chunk[2] * right[2];
        let v = chunk[0] * cam_up[0] + chunk[1] * cam_up[1] + chunk[2] * cam_up[2];
        if u < min_u {
            min_u = u;
        }
        if u > max_u {
            max_u = u;
        }
        if v < min_v {
            min_v = v;
        }
        if v > max_v {
            max_v = v;
        }
    }
    if !min_u.is_finite() {
        return Err("模型没有顶点，无法渲染。".to_string());
    }
    let span_u = (max_u - min_u).max(0.0);
    let span_v = (max_v - min_v).max(0.0);
    let usable_w = width as f64 * (1.0 - 2.0 * margin);
    let usable_h = height as f64 * (1.0 - 2.0 * margin);
    let su = if span_u > 1e-9 {
        usable_w / span_u
    } else {
        f64::INFINITY
    };
    let sv = if span_v > 1e-9 {
        usable_h / span_v
    } else {
        f64::INFINITY
    };
    let mut scale = su.min(sv);
    if !scale.is_finite() {
        scale = 1.0;
    }
    let center_u = (min_u + max_u) / 2.0;
    let center_v = (min_v + max_v) / 2.0;
    Ok(Camera {
        right,
        cam_up,
        forward,
        scale,
        cx: width as f64 / 2.0 - scale * center_u,
        cy: height as f64 / 2.0 + scale * center_v,
    })
}

fn prepare(mesh: &Mesh) -> Prepared {
    let positions = &mesh.positions;
    let indices = &mesh.indices;
    let vertex_count = positions.len() / 3;
    let tri_count = indices.len() / 3;

    let mut normals = vec![0.0f64; positions.len()];
    if let Some(existing) = &mesh.normals {
        if existing.len() == positions.len() {
            for i in (0..positions.len()).step_by(3) {
                let l = (existing[i] * existing[i]
                    + existing[i + 1] * existing[i + 1]
                    + existing[i + 2] * existing[i + 2])
                    .sqrt()
                    .max(1e-12);
                normals[i] = existing[i] / l;
                normals[i + 1] = existing[i + 1] / l;
                normals[i + 2] = existing[i + 2] / l;
            }
        }
    } else {
        for tri in indices.chunks_exact(3) {
            let ia = tri[0] as usize * 3;
            let ib = tri[1] as usize * 3;
            let ic = tri[2] as usize * 3;
            let a = [positions[ia], positions[ia + 1], positions[ia + 2]];
            let b = [positions[ib], positions[ib + 1], positions[ib + 2]];
            let c = [positions[ic], positions[ic + 1], positions[ic + 2]];
            let n = cross(sub(b, a), sub(c, a));
            for iv in [ia, ib, ic] {
                normals[iv] += n[0];
                normals[iv + 1] += n[1];
                normals[iv + 2] += n[2];
            }
        }
        for i in (0..normals.len()).step_by(3) {
            let l = (normals[i] * normals[i]
                + normals[i + 1] * normals[i + 1]
                + normals[i + 2] * normals[i + 2])
                .sqrt()
                .max(1e-12);
            normals[i] /= l;
            normals[i + 1] /= l;
            normals[i + 2] /= l;
        }
    }

    let mut face_normals = vec![0.0f64; tri_count * 3];
    for (t, tri) in indices.chunks_exact(3).enumerate() {
        let ia = tri[0] as usize * 3;
        let ib = tri[1] as usize * 3;
        let ic = tri[2] as usize * 3;
        let a = [positions[ia], positions[ia + 1], positions[ia + 2]];
        let b = [positions[ib], positions[ib + 1], positions[ib + 2]];
        let c = [positions[ic], positions[ic + 1], positions[ic + 2]];
        let n = normalize(cross(sub(b, a), sub(c, a)));
        face_normals[t * 3] = n[0];
        face_normals[t * 3 + 1] = n[1];
        face_normals[t * 3 + 2] = n[2];
    }

    // Merge position-identical vertices so split normals do not hide feature edges.
    let mut pos_ids = vec![0u32; vertex_count];
    let mut pos_map: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut next_id = 0u32;
    for i in 0..vertex_count {
        let key = (
            (positions[i * 3] * 1000.0).round() as i64,
            (positions[i * 3 + 1] * 1000.0).round() as i64,
            (positions[i * 3 + 2] * 1000.0).round() as i64,
        );
        let id = *pos_map.entry(key).or_insert_with(|| {
            let id = next_id;
            next_id += 1;
            id
        });
        pos_ids[i] = id;
    }
    struct Accum {
        a: u32,
        b: u32,
        count: u32,
        normals: Vec<[f64; 3]>,
    }
    let mut edge_map: HashMap<(u32, u32), Accum> = HashMap::new();
    for (t, tri) in indices.chunks_exact(3).enumerate() {
        let face = [
            face_normals[t * 3],
            face_normals[t * 3 + 1],
            face_normals[t * 3 + 2],
        ];
        let pairs = [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])];
        for (va, vb) in pairs {
            let a = pos_ids[va as usize];
            let b = pos_ids[vb as usize];
            let key = if a < b { (a, b) } else { (b, a) };
            let entry = edge_map.entry(key).or_insert_with(|| Accum {
                a: va,
                b: vb,
                count: 0,
                normals: Vec::new(),
            });
            entry.count += 1;
            entry.normals.push(face);
        }
    }
    let mut edges = Vec::with_capacity(edge_map.len());
    for accum in edge_map.values() {
        let mut min_dot: f64 = if accum.normals.len() >= 2 { 1.0 } else { -1.0 };
        if accum.normals.len() >= 2 {
            for n in accum.normals.iter().skip(1) {
                min_dot = min_dot.min(dot(accum.normals[0], *n));
            }
        }
        edges.push(Edge {
            a: accum.a,
            b: accum.b,
            count: accum.count,
            min_dot,
        });
    }
    Prepared {
        normals,
        face_normals,
        edges,
    }
}

fn fill_background(rgba: &mut [u8], width: usize, height: usize, bg: [u8; 3], gradient: bool) {
    let bg = [bg[0] as f64, bg[1] as f64, bg[2] as f64];
    let top = if gradient {
        mix([255.0, 255.0, 255.0], bg, 0.22)
    } else {
        bg
    };
    let bottom = if gradient {
        mix([255.0, 255.0, 255.0], bg, 0.92)
    } else {
        bg
    };
    for y in 0..height {
        let t = if height > 1 {
            y as f64 / (height - 1) as f64
        } else {
            0.0
        };
        let c = mix(top, bottom, t);
        let (r, g, b) = (c[0].round() as u8, c[1].round() as u8, c[2].round() as u8);
        let mut idx = y * width * 4;
        for _ in 0..width {
            rgba[idx] = r;
            rgba[idx + 1] = g;
            rgba[idx + 2] = b;
            rgba[idx + 3] = 255;
            idx += 4;
        }
    }
}

fn raster_shadow_triangle(mask: &mut [u8], width: usize, height: usize, pts: [[f64; 2]; 3]) {
    let (x0, y0) = (pts[0][0], pts[0][1]);
    let (x1, y1) = (pts[1][0], pts[1][1]);
    let (x2, y2) = (pts[2][0], pts[2][1]);
    let area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
    if area.abs() < 1e-9 {
        return;
    }
    let sign = if area > 0.0 { 1.0 } else { -1.0 };
    let min_x = (x0.min(x1).min(x2)).floor().max(0.0) as i32;
    let max_x = (x0.max(x1).max(x2))
        .ceil()
        .min((width.saturating_sub(1)) as f64) as i32;
    let min_y = (y0.min(y1).min(y2)).floor().max(0.0) as i32;
    let max_y = (y0.max(y1).max(y2))
        .ceil()
        .min((height.saturating_sub(1)) as f64) as i32;
    if min_x > max_x || min_y > max_y {
        return;
    }
    let e0a = -(y1 - y0);
    let e0b = x1 - x0;
    let e0c = (y1 - y0) * x0 - (x1 - x0) * y0;
    let e1a = -(y2 - y1);
    let e1b = x2 - x1;
    let e1c = (y2 - y1) * x1 - (x2 - x1) * y1;
    let e2a = -(y0 - y2);
    let e2b = x0 - x2;
    let e2c = (y0 - y2) * x2 - (x0 - x2) * y2;
    for y in min_y..=max_y {
        let py = y as f64 + 0.5;
        let start_x = min_x as f64 + 0.5;
        let mut w0 = e0a * start_x + e0b * py + e0c;
        let mut w1 = e1a * start_x + e1b * py + e1c;
        let mut w2 = e2a * start_x + e2b * py + e2c;
        for x in min_x..=max_x {
            if w0 * sign >= -1e-6 && w1 * sign >= -1e-6 && w2 * sign >= -1e-6 {
                mask[y as usize * width + x as usize] = 255;
            }
            w0 += e0a;
            w1 += e1a;
            w2 += e2a;
        }
    }
}

fn blur_mask(mask: &[u8], width: usize, height: usize, radius: usize) -> Vec<u8> {
    if radius == 0 || width == 0 || height == 0 {
        return mask.to_vec();
    }
    let r = radius as isize;
    let window = (2 * radius + 1) as u32;
    let mut horizontal = vec![0u8; mask.len()];
    for y in 0..height {
        let row = y * width;
        let mut sum = 0u32;
        for dx in -r..=r {
            if dx >= 0 && (dx as usize) < width {
                sum += mask[row + dx as usize] as u32;
            }
        }
        for x in 0..width {
            horizontal[row + x] = (sum / window) as u8;
            let remove = x as isize - r;
            if remove >= 0 {
                sum -= mask[row + remove as usize] as u32;
            }
            let add = x as isize + r + 1;
            if add < width as isize {
                sum += mask[row + add as usize] as u32;
            }
        }
    }
    let mut out = vec![0u8; mask.len()];
    for x in 0..width {
        let mut sum = 0u32;
        for dy in -r..=r {
            if dy >= 0 && (dy as usize) < height {
                sum += horizontal[dy as usize * width + x] as u32;
            }
        }
        for y in 0..height {
            out[y * width + x] = (sum / window) as u8;
            let remove = y as isize - r;
            if remove >= 0 {
                sum -= horizontal[remove as usize * width + x] as u32;
            }
            let add = y as isize + r + 1;
            if add < height as isize {
                sum += horizontal[add as usize * width + x] as u32;
            }
        }
    }
    out
}

fn draw_ground_shadow(
    rgba: &mut [u8],
    width: usize,
    height: usize,
    mesh: &Mesh,
    cam: &Camera,
    light: [f64; 3],
) {
    if light[2] <= 0.12 {
        return;
    }
    let mut ground_z = f64::INFINITY;
    let mut top_z = f64::NEG_INFINITY;
    for chunk in mesh.positions.chunks_exact(3) {
        ground_z = ground_z.min(chunk[2]);
        top_z = top_z.max(chunk[2]);
    }
    if !ground_z.is_finite() {
        return;
    }
    let model_height = (top_z - ground_z).max(1e-6);
    let ground_z = ground_z - 0.002;
    let mut mask = vec![0u8; width * height];
    for tri in mesh.indices.chunks_exact(3) {
        let mut pts = [[0.0f64; 2]; 3];
        let mut valid = true;
        for (slot, vertex) in tri.iter().enumerate() {
            let index = *vertex as usize;
            let point = [
                mesh.positions[index * 3],
                mesh.positions[index * 3 + 1],
                mesh.positions[index * 3 + 2],
            ];
            let t = (point[2] - ground_z) / light[2];
            if t < -1e-6 {
                valid = false;
                break;
            }
            let projected = [point[0] - light[0] * t, point[1] - light[1] * t, ground_z];
            let (px, py) = cam.project_point(projected);
            pts[slot] = [px, py];
        }
        if valid {
            raster_shadow_triangle(&mut mask, width, height, pts);
        }
    }
    let radius = (((width.min(height) as f64) * 0.012).round() as usize).max(1);

    // A second, tighter mask supplies a soft contact shadow directly under the
    // base. Only triangles close to the ground contribute, so a floating part
    // does not get a false dark patch far below it.
    let contact_limit = ground_z + (model_height * 0.12).max(1e-3);
    let mut contact_mask = vec![0u8; width * height];
    for tri in mesh.indices.chunks_exact(3) {
        let mut pts = [[0.0f64; 2]; 3];
        let mut nearest_z = f64::INFINITY;
        for (slot, vertex) in tri.iter().enumerate() {
            let index = *vertex as usize;
            let x = mesh.positions[index * 3];
            let y = mesh.positions[index * 3 + 1];
            let z = mesh.positions[index * 3 + 2];
            nearest_z = nearest_z.min(z);
            let (px, py) = cam.project_point([x, y, ground_z]);
            pts[slot] = [px, py];
        }
        if nearest_z <= contact_limit {
            raster_shadow_triangle(&mut contact_mask, width, height, pts);
        }
    }

    let blurred = blur_mask(&mask, width, height, radius);
    let contact_radius = ((radius as f64) * 0.35).round().max(1.0) as usize;
    let contact_blurred = blur_mask(&contact_mask, width, height, contact_radius);
    for (index, (coverage, contact_coverage)) in
        blurred.iter().zip(contact_blurred.iter()).enumerate()
    {
        if *coverage == 0 && *contact_coverage == 0 {
            continue;
        }
        let cast = (*coverage as f64 / 255.0) * 0.20;
        let contact = (*contact_coverage as f64 / 255.0) * 0.22;
        let amount = 1.0 - (1.0 - cast) * (1.0 - contact);
        let offset = index * 4;
        rgba[offset] = (rgba[offset] as f64 * (1.0 - amount)).round() as u8;
        rgba[offset + 1] = (rgba[offset + 1] as f64 * (1.0 - amount)).round() as u8;
        rgba[offset + 2] = (rgba[offset + 2] as f64 * (1.0 - amount)).round() as u8;
    }
}

fn downsample(rgba: &[u8], width: usize, height: usize, ss: usize) -> Vec<u8> {
    if ss == 1 {
        return rgba.to_vec();
    }
    let out_w = width / ss;
    let out_h = height / ss;
    let mut out = vec![0u8; out_w * out_h * 4];
    let area = (ss * ss) as u32;
    for y in 0..out_h {
        for x in 0..out_w {
            let (mut r, mut g, mut b, mut a_sum) = (0u64, 0u64, 0u64, 0u64);
            for dy in 0..ss {
                let mut idx = ((y * ss + dy) * width + x * ss) * 4;
                for _ in 0..ss {
                    let alpha = rgba[idx + 3] as u64;
                    r += rgba[idx] as u64 * alpha;
                    g += rgba[idx + 1] as u64 * alpha;
                    b += rgba[idx + 2] as u64 * alpha;
                    a_sum += alpha;
                    idx += 4;
                }
            }
            let o = (y * out_w + x) * 4;
            if a_sum > 0 {
                out[o] = (r / a_sum) as u8;
                out[o + 1] = (g / a_sum) as u8;
                out[o + 2] = (b / a_sum) as u8;
                out[o + 3] = (a_sum / area as u64) as u8;
            } else {
                out[o] = 0;
                out[o + 1] = 0;
                out[o + 2] = 0;
                out[o + 3] = 0;
            }
        }
    }
    out
}

fn draw_line_depth(
    depth: &mut [f64],
    rgba: &mut [u8],
    width: usize,
    height: usize,
    (x0, y0, z0): (f64, f64, f64),
    (x1, y1, z1): (f64, f64, f64),
    color: [u8; 3],
    brush: i32,
    bias: f64,
) {
    let dx = x1 - x0;
    let dy = y1 - y0;
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    let clip = |p: f64, q: f64, t0: &mut f64, t1: &mut f64| -> bool {
        if p.abs() < 1e-12 {
            return q >= 0.0;
        }
        let r = q / p;
        if p < 0.0 {
            if r > *t1 {
                return false;
            }
            if r > *t0 {
                *t0 = r;
            }
        } else {
            if r < *t0 {
                return false;
            }
            if r < *t1 {
                *t1 = r;
            }
        }
        true
    };
    if !clip(-dx, x0, &mut t0, &mut t1) {
        return;
    }
    if !clip(dx, (width - 1) as f64 - x0, &mut t0, &mut t1) {
        return;
    }
    if !clip(-dy, y0, &mut t0, &mut t1) {
        return;
    }
    if !clip(dy, (height - 1) as f64 - y0, &mut t0, &mut t1) {
        return;
    }
    let ax = x0 + dx * t0;
    let ay = y0 + dy * t0;
    let az = z0 + (z1 - z0) * t0;
    let bx = x0 + dx * t1;
    let by = y0 + dy * t1;
    let bz = z0 + (z1 - z0) * t1;
    let steps = ((bx - ax).abs().max((by - ay).abs())).ceil().max(1.0) as usize;
    let half = brush / 2;
    for i in 0..=steps {
        let t = i as f64 / steps as f64;
        let px = ax + (bx - ax) * t;
        let py = ay + (by - ay) * t;
        let pz = az + (bz - az) * t - bias;
        let cx = px.round() as i32;
        let cy = py.round() as i32;
        for oy in 0..brush {
            let yy = cy + oy - half;
            if yy < 0 || yy >= height as i32 {
                continue;
            }
            for ox in 0..brush {
                let xx = cx + ox - half;
                if xx < 0 || xx >= width as i32 {
                    continue;
                }
                let idx = yy as usize * width + xx as usize;
                if pz < depth[idx] {
                    let o = idx * 4;
                    rgba[o] = color[0];
                    rgba[o + 1] = color[1];
                    rgba[o + 2] = color[2];
                    rgba[o + 3] = 255;
                }
            }
        }
    }
}

pub fn render_view(mesh: &Mesh, opts: &RenderOptions) -> Result<RenderedImage, String> {
    if mesh.positions.is_empty() || mesh.indices.is_empty() {
        return Err("模型没有可渲染的网格。".to_string());
    }
    let prepared = prepare(mesh);
    let width = opts.width.max(16);
    let height = opts.height.max(16);
    let ss = opts.ss.clamp(1, 4);
    let iw = width * ss;
    let ih = height * ss;
    let cam = make_camera(
        &opts.view,
        opts.azimuth,
        opts.elevation,
        &mesh.positions,
        iw,
        ih,
        opts.margin,
    )?;
    let bg = normalize_color(&opts.background).unwrap_or_else(|| DEFAULT_BACKGROUND.to_string());
    let bg_rgb = hex_to_rgb(&bg);
    let base = hex_to_rgb(&opts.color);
    let default_material = material_preset(&opts.material)?;
    let part_materials: Vec<Material> = mesh
        .material_palette
        .iter()
        .map(|name| material_preset(name))
        .collect::<Result<_, _>>()?;
    let environment = environment_preset(&opts.environment)?;
    let env_average = [
        (environment.top[0] + environment.bottom[0]) * 0.5,
        (environment.top[1] + environment.bottom[1]) * 0.5,
        (environment.top[2] + environment.bottom[2]) * 0.5,
    ];
    let mut rgba = vec![0u8; iw * ih * 4];
    if !opts.transparent {
        fill_background(&mut rgba, iw, ih, bg_rgb, opts.gradient);
    }
    let mut depth = vec![f64::INFINITY; iw * ih];

    let vertex_count = mesh.positions.len() / 3;
    let mut sx = vec![0.0f64; vertex_count];
    let mut sy = vec![0.0f64; vertex_count];
    let mut sz = vec![0.0f64; vertex_count];
    let mut z_min = f64::INFINITY;
    let mut z_max = f64::NEG_INFINITY;
    for i in 0..vertex_count {
        let (x, y, z) = cam.project(&mesh.positions, i);
        sx[i] = x;
        sy[i] = y;
        sz[i] = z;
        if z < z_min {
            z_min = z;
        }
        if z > z_max {
            z_max = z;
        }
    }
    let z_range = (z_max - z_min).max(1e-6);
    let bias = z_range * 0.0015 + 1e-6;

    let key_dir = normalize(add(
        add(mul(cam.right, -0.42), mul(cam.cam_up, 0.62)),
        mul(cam.forward, -0.68),
    ));
    let fill_dir = normalize(add(
        add(mul(cam.right, 0.62), mul(cam.cam_up, 0.18)),
        mul(cam.forward, -0.32),
    ));
    let rim_dir = normalize(add(
        add(mul(cam.right, -0.15), mul(cam.cam_up, 0.45)),
        mul(cam.forward, 0.82),
    ));
    let view_dir = neg(cam.forward);
    let half_key = normalize(add(key_dir, view_dir));
    let half_fill = normalize(add(fill_dir, view_dir));

    if opts.shadow && !opts.transparent {
        draw_ground_shadow(&mut rgba, iw, ih, mesh, &cam, key_dir);
    }

    let normals = &prepared.normals;
    for (t, tri) in mesh.indices.chunks_exact(3).enumerate() {
        let ia = tri[0] as usize;
        let ib = tri[1] as usize;
        let ic = tri[2] as usize;
        let (x0, y0) = (sx[ia], sy[ia]);
        let (x1, y1) = (sx[ib], sy[ib]);
        let (x2, y2) = (sx[ic], sy[ic]);
        let area = (x1 - x0) * (y2 - y0) - (x2 - x0) * (y1 - y0);
        if area.abs() < 1e-9 {
            continue;
        }
        let sign = if area > 0.0 { 1.0 } else { -1.0 };
        let min_x = (x0.min(x1).min(x2)).floor().max(0.0) as i32;
        let max_x = (x0.max(x1).max(x2)).ceil().min((iw - 1) as f64) as i32;
        let min_y = (y0.min(y1).min(y2)).floor().max(0.0) as i32;
        let max_y = (y0.max(y1).max(y2)).ceil().min((ih - 1) as f64) as i32;
        if min_x > max_x || min_y > max_y {
            continue;
        }

        let fnx = prepared.face_normals[t * 3];
        let fny = prepared.face_normals[t * 3 + 1];
        let fnz = prepared.face_normals[t * 3 + 2];
        let facing = fnx * view_dir[0] + fny * view_dir[1] + fnz * view_dir[2];
        let flip = if facing < 0.0 { -1.0 } else { 1.0 };

        let mut n0 = [
            normals[ia * 3] * flip,
            normals[ia * 3 + 1] * flip,
            normals[ia * 3 + 2] * flip,
        ];
        let mut n1 = [
            normals[ib * 3] * flip,
            normals[ib * 3 + 1] * flip,
            normals[ib * 3 + 2] * flip,
        ];
        let mut n2 = [
            normals[ic * 3] * flip,
            normals[ic * 3 + 1] * flip,
            normals[ic * 3 + 2] * flip,
        ];
        if length(n0) < 1e-9 {
            n0 = [fnx * flip, fny * flip, fnz * flip];
        }
        if length(n1) < 1e-9 {
            n1 = [fnx * flip, fny * flip, fnz * flip];
        }
        if length(n2) < 1e-9 {
            n2 = [fnx * flip, fny * flip, fnz * flip];
        }

        let material = mesh
            .materials
            .as_deref()
            .and_then(|materials| materials.get(ia))
            .copied()
            .map(|index| {
                if index == 0 {
                    default_material
                } else {
                    part_materials
                        .get((index - 1) as usize)
                        .copied()
                        .unwrap_or(default_material)
                }
            })
            .unwrap_or(default_material);
        let triangle_color = mesh
            .colors
            .as_deref()
            .and_then(|colors| colors.get(ia))
            .copied()
            .unwrap_or(base);
        let base_f = [
            triangle_color[0] as f64,
            triangle_color[1] as f64,
            triangle_color[2] as f64,
        ];
        let spec_color = mix([255.0, 255.0, 255.0], base_f, material.metallic);
        let rim_color = mix([255.0, 255.0, 255.0], base_f, 0.35);
        let base_unit = [base_f[0] / 255.0, base_f[1] / 255.0, base_f[2] / 255.0];
        let fresnel0 = mix([0.04, 0.04, 0.04], base_unit, material.metallic);

        let e0a = -(y1 - y0);
        let e0b = x1 - x0;
        let e0c = (y1 - y0) * x0 - (x1 - x0) * y0;
        let e1a = -(y2 - y1);
        let e1b = x2 - x1;
        let e1c = (y2 - y1) * x1 - (x2 - x1) * y1;
        let e2a = -(y0 - y2);
        let e2b = x0 - x2;
        let e2c = (y0 - y2) * x2 - (x0 - x2) * y2;
        let inv_area = 1.0 / area;
        let z0 = sz[ia];
        let z1 = sz[ib];
        let z2 = sz[ic];

        for y in min_y..=max_y {
            let py = y as f64 + 0.5;
            let start_x = min_x as f64 + 0.5;
            let mut w0 = e0a * start_x + e0b * py + e0c;
            let mut w1 = e1a * start_x + e1b * py + e1c;
            let mut w2 = e2a * start_x + e2b * py + e2c;
            for x in min_x..=max_x {
                if w0 * sign >= -1e-6 && w1 * sign >= -1e-6 && w2 * sign >= -1e-6 {
                    let b0 = w1 * inv_area;
                    let b1 = w2 * inv_area;
                    let b2 = w0 * inv_area;
                    let z = b0 * z0 + b1 * z1 + b2 * z2;
                    let idx = y as usize * iw + x as usize;
                    if z < depth[idx] {
                        let mut n = [
                            n0[0] * b0 + n1[0] * b1 + n2[0] * b2,
                            n0[1] * b0 + n1[1] * b1 + n2[1] * b2,
                            n0[2] * b0 + n1[2] * b1 + n2[2] * b2,
                        ];
                        let nl = length(n);
                        if nl < 1e-9 {
                            n = [fnx * flip, fny * flip, fnz * flip];
                        } else {
                            n = [n[0] / nl, n[1] / nl, n[2] / nl];
                        }
                        let ndl = dot(n, key_dir).max(0.0);
                        let ndl_fill = dot(n, fill_dir).max(0.0);
                        let ndl_rim = dot(n, rim_dir).max(0.0);
                        let ndv = dot(n, view_dir).max(0.0);
                        let mut spec = 0.0;
                        let mut rim = 0.0;
                        if ndv > 0.0 {
                            if ndl > 0.0 {
                                spec += dot(n, half_key).max(0.0).powf(material.shininess)
                                    * material.specular;
                            }
                            if ndl_fill > 0.0 {
                                spec += dot(n, half_fill).max(0.0).powf(material.shininess)
                                    * material.specular
                                    * 0.28;
                            }
                            rim = (1.0 - ndv).powf(3.0) * material.rim;
                        }
                        let diffuse_weight = 1.0 - material.metallic;
                        let shade = material.ambient * diffuse_weight
                            + material.diffuse * diffuse_weight * ndl
                            + material.diffuse * diffuse_weight * 0.32 * ndl_fill
                            + 0.08 * ndl_rim;
                        let reflection_dir = add(neg(view_dir), mul(n, 2.0 * ndv));
                        let sharp_env = studio_environment(
                            reflection_dir,
                            environment,
                            key_dir,
                            fill_dir,
                            rim_dir,
                        );
                        let env = mix(sharp_env, env_average, material.roughness * 0.85);
                        let fresnel = [
                            fresnel0[0] + (1.0 - fresnel0[0]) * (1.0 - ndv).powi(5),
                            fresnel0[1] + (1.0 - fresnel0[1]) * (1.0 - ndv).powi(5),
                            fresnel0[2] + (1.0 - fresnel0[2]) * (1.0 - ndv).powi(5),
                        ];
                        let reflection_scale = material.reflection * 255.0;
                        let r = (base_f[0] * shade
                            + spec_color[0] * spec
                            + rim_color[0] * rim
                            + env[0] * fresnel[0] * reflection_scale)
                            .round()
                            .min(255.0) as u8;
                        let g = (base_f[1] * shade
                            + spec_color[1] * spec
                            + rim_color[1] * rim
                            + env[1] * fresnel[1] * reflection_scale)
                            .round()
                            .min(255.0) as u8;
                        let b = (base_f[2] * shade
                            + spec_color[2] * spec
                            + rim_color[2] * rim
                            + env[2] * fresnel[2] * reflection_scale)
                            .round()
                            .min(255.0) as u8;
                        depth[idx] = z;
                        let o = idx * 4;
                        rgba[o] = r;
                        rgba[o + 1] = g;
                        rgba[o + 2] = b;
                        rgba[o + 3] = 255;
                    }
                }
                w0 += e0a;
                w1 += e1a;
                w2 += e2a;
            }
        }
    }

    if opts.edges {
        let brush = (((ss as f64) * opts.edge_width).round() as i32).max(1);
        let cos_threshold = opts.edge_angle.to_radians().cos();
        for edge in &prepared.edges {
            if edge.count == 2 && edge.min_dot >= cos_threshold {
                continue;
            }
            let a = edge.a as usize;
            let b = edge.b as usize;
            draw_line_depth(
                &mut depth,
                &mut rgba,
                iw,
                ih,
                (sx[a], sy[a], sz[a]),
                (sx[b], sy[b], sz[b]),
                [31, 38, 52],
                brush,
                bias,
            );
        }
    }

    let out = downsample(&rgba, iw, ih, ss);
    let view_label = match (opts.azimuth, opts.elevation) {
        (Some(az), Some(el)) => format!("az={az:.1}°,el={el:.1}°"),
        _ => opts.view.clone(),
    };
    Ok(RenderedImage {
        width,
        height,
        rgba: out,
        views: vec![view_label],
    })
}

pub fn render_sheet(mesh: &Mesh, opts: &RenderOptions) -> Result<RenderedImage, String> {
    let views = if opts.views.is_empty() {
        vec![
            "iso".to_string(),
            "front".to_string(),
            "top".to_string(),
            "right".to_string(),
        ]
    } else {
        opts.views.clone()
    };
    if views.is_empty() {
        return Err("sheet 至少需要一个视图。".to_string());
    }
    let width = opts.width.max(32);
    let height = opts.height.max(32);
    let gap = opts.gap;
    let cols = (views.len() as f64).sqrt().ceil() as usize;
    let rows = views.len().div_ceil(cols);
    let cell_w = width.saturating_sub(gap * (cols + 1)) / cols;
    let cell_h = height.saturating_sub(gap * (rows + 1)) / rows;
    if cell_w == 0 || cell_h == 0 {
        return Err("sheet 尺寸太小，无法容纳所有视图。".to_string());
    }
    let bg = normalize_color(&opts.background).unwrap_or_else(|| DEFAULT_BACKGROUND.to_string());
    let mut canvas = vec![0u8; width * height * 4];
    if !opts.transparent {
        fill_background(&mut canvas, width, height, hex_to_rgb(&bg), opts.gradient);
    }
    for (i, view) in views.iter().enumerate() {
        let mut cell_opts = opts.clone();
        cell_opts.view = view.clone();
        cell_opts.azimuth = None;
        cell_opts.elevation = None;
        cell_opts.width = cell_w;
        cell_opts.height = cell_h;
        let rendered = render_view(mesh, &cell_opts)?;
        let cx = gap + (i % cols) * (cell_w + gap);
        let cy = gap + (i / cols) * (cell_h + gap);
        for y in 0..rendered.height {
            let from = y * rendered.width * 4;
            let to = ((cy + y) * width + cx) * 4;
            canvas[to..to + rendered.width * 4]
                .copy_from_slice(&rendered.rgba[from..from + rendered.width * 4]);
        }
    }
    Ok(RenderedImage {
        width,
        height,
        rgba: canvas,
        views,
    })
}

pub fn encode_png(width: usize, height: usize, rgba: &[u8]) -> Result<Vec<u8>, String> {
    if rgba.len() != width * height * 4 {
        return Err("PNG 数据长度与尺寸不匹配。".to_string());
    }
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|e| format!("PNG 编码失败：{e}"))?;
        writer
            .write_image_data(rgba)
            .map_err(|e| format!("PNG 编码失败：{e}"))?;
    }
    Ok(out)
}

pub struct TurntableResult {
    pub sheet: RenderedImage,
    pub frames: Vec<RenderedImage>,
    pub azimuths: Vec<f64>,
}

/// Render `count` evenly spaced views around the Z axis (a mini 360° turntable).
/// `opts.width`/`opts.height` describe the composed contact sheet, not a frame.
pub fn render_turntable(
    mesh: &Mesh,
    opts: &RenderOptions,
    count: usize,
    elevation: f64,
) -> Result<TurntableResult, String> {
    let count = count.clamp(3, 72);
    let width = opts.width.max(32);
    let height = opts.height.max(32);
    let gap = opts.gap;
    let cols = (count as f64).sqrt().ceil() as usize;
    let rows = count.div_ceil(cols);
    let cell_w = width.saturating_sub(gap * (cols + 1)) / cols;
    let cell_h = height.saturating_sub(gap * (rows + 1)) / rows;
    if cell_w == 0 || cell_h == 0 {
        return Err("turntable 尺寸太小，无法容纳所有帧。".to_string());
    }
    let bg = normalize_color(&opts.background).unwrap_or_else(|| DEFAULT_BACKGROUND.to_string());
    let mut canvas = vec![0u8; width * height * 4];
    if !opts.transparent {
        fill_background(&mut canvas, width, height, hex_to_rgb(&bg), opts.gradient);
    }
    let mut frames = Vec::with_capacity(count);
    let mut azimuths = Vec::with_capacity(count);
    for i in 0..count {
        let az = 360.0 * i as f64 / count as f64;
        let mut frame_opts = opts.clone();
        frame_opts.view = "custom".to_string();
        frame_opts.azimuth = Some(az);
        frame_opts.elevation = Some(elevation.clamp(-90.0, 90.0));
        frame_opts.width = cell_w;
        frame_opts.height = cell_h;
        let frame = render_view(mesh, &frame_opts)?;
        let cx = gap + (i % cols) * (cell_w + gap);
        let cy = gap + (i / cols) * (cell_h + gap);
        for y in 0..frame.height {
            let from = y * frame.width * 4;
            let to = ((cy + y) * width + cx) * 4;
            canvas[to..to + frame.width * 4]
                .copy_from_slice(&frame.rgba[from..from + frame.width * 4]);
        }
        frames.push(frame);
        azimuths.push(az);
    }
    let sheet = RenderedImage {
        width,
        height,
        rgba: canvas,
        views: azimuths.iter().map(|a| format!("az={a:.1}°")).collect(),
    };
    Ok(TurntableResult {
        sheet,
        frames,
        azimuths,
    })
}

pub fn render_png(
    mesh: &Mesh,
    opts: &RenderOptions,
    sheet: bool,
) -> Result<(Vec<u8>, usize, usize, Vec<String>), String> {
    let image = if sheet {
        render_sheet(mesh, opts)?
    } else {
        render_view(mesh, opts)?
    };
    let png = encode_png(image.width, image.height, &image.rgba)?;
    Ok((png, image.width, image.height, image.views))
}
