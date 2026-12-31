//! OCCT/B-rep backend (v1) implemented through the `cadrum` bindings.
//!
//! Solid operations, metrics, meshing and STEP I/O are real OpenCASCADE B-rep.
//! 2D section operations are delegated to the Manifold cross-section kernel and
//! converted to planar OCCT profiles for extrusion/revolve; exact profiles are
//! preserved for basic square/circle/polygon sections and rigid transforms.
//! Unsupported B-rep operations return an explicit kernel error instead of a
//! silently wrong mesh.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard};

use cadrum::{Boolean, DVec3, Edge, Face, Frame, Solid, Step, Surface, SurfaceKind, Tessellation};
use manifold3d::{CrossSection, JoinType as ManifoldJoin, Manifold};

use crate::kernel::{
    EdgeSelection, JoinKind, Kernel, KernelError, Mesh, SectionShape, SolidShape, SweepFrame,
};

static OCCT_LOCK: Mutex<()> = Mutex::new(());

fn lock_occt() -> MutexGuard<'static, ()> {
    OCCT_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn kernel_mismatch(what: &str) -> KernelError {
    KernelError::new(
        "KERNEL_MISMATCH",
        format!("OCCT 内核收到了不属于它的{what}句柄。"),
    )
}

fn cadrum_error(error: cadrum::Error) -> KernelError {
    let code = match &error {
        cadrum::Error::NotOne(0) => "EMPTY_MODEL",
        cadrum::Error::NotOne(_) => "BOOLEAN_ERROR",
        cadrum::Error::Io(_) => "IO_ERROR",
        cadrum::Error::Fillet(_) | cadrum::Error::Chamfer(_) | cadrum::Error::Shell(_) => {
            "VALUE_RANGE"
        }
        _ => "GEOMETRY_ERROR",
    };
    KernelError::new(code, error.to_string()).with_hint(match code {
        "EMPTY_MODEL" => "布尔运算把几何体完全删除了；检查尺寸、位置和差集顺序。",
        "VALUE_RANGE" => "圆角/倒角/壁厚可能超过几何允许范围。",
        "IO_ERROR" => "检查 STEP 文件路径、权限和格式。",
        "BOOLEAN_ERROR" => "布尔运算没有产生唯一实体；检查是否产生了多个互不相连的实体。",
        _ => "检查最近的构造、布尔或特征参数。",
    })
}

struct SolidState(Mutex<SolidData>);

enum SolidData {
    Brep(Vec<Solid>),
    Error(KernelError),
}

#[derive(Clone)]
enum ExactProfile {
    Circle { center: [f64; 2], radius: f64 },
    Contours(Vec<Vec<[f64; 2]>>),
}

#[derive(Clone)]
struct SectionData {
    cross: CrossSection,
    exact: Option<ExactProfile>,
    /// Native OCCT faces for sections produced by `slice`/`project`.
    native: Option<Arc<Mutex<Vec<Face>>>>,
}

enum SectionState {
    Data(SectionData),
    Error(KernelError),
}

struct SectionHolder(Mutex<SectionState>);

fn error_solid(error: KernelError) -> SolidShape {
    SolidShape::new(SolidState(Mutex::new(SolidData::Error(error))))
}

fn error_section(error: KernelError) -> SectionShape {
    SectionShape::new(SectionHolder(Mutex::new(SectionState::Error(error))))
}

fn make_solid(solid: Solid) -> SolidShape {
    SolidShape::new(SolidState(Mutex::new(SolidData::Brep(vec![solid]))))
}

fn make_solids(solids: Vec<Solid>) -> SolidShape {
    SolidShape::new(SolidState(Mutex::new(SolidData::Brep(solids))))
}

fn solids_from(shape: &SolidShape) -> Result<Vec<Solid>, KernelError> {
    let holder = shape
        .downcast_ref::<SolidState>()
        .ok_or_else(|| kernel_mismatch("实体"))?;
    let guard = holder
        .0
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match &*guard {
        // Shallow clones keep the same TShape ids, so topology ids remain
        // valid across separate builtin calls on the same solid node.
        SolidData::Brep(solids) => Ok(solids.iter().map(Solid::shallow).collect()),
        SolidData::Error(error) => Err(error.clone()),
    }
}

fn solid_error(shape: &SolidShape) -> Option<KernelError> {
    let holder = shape.downcast_ref::<SolidState>()?;
    let guard = holder
        .0
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match &*guard {
        SolidData::Error(error) => Some(error.clone()),
        SolidData::Brep(_) => None,
    }
}

fn make_section(data: SectionData) -> SectionShape {
    SectionShape::new(SectionHolder(Mutex::new(SectionState::Data(data))))
}

fn reject_native_section(shapes: &[&SectionShape], op: &str) -> Result<(), KernelError> {
    for shape in shapes {
        if let Ok(data) = section_data(shape) {
            if data.native.is_some() {
                return Err(KernelError::new(
                    "KERNEL_UNSUPPORTED",
                    format!("OCCT 原生截面暂不支持 {op}。"),
                )
                .with_hint(
                    "目前原生截面支持 extrude/revolve；布尔/偏移/倒圆等将在后续版本实现。",
                ));
            }
        }
    }
    Ok(())
}

fn section_data(shape: &SectionShape) -> Result<SectionData, KernelError> {
    let holder = shape
        .downcast_ref::<SectionHolder>()
        .ok_or_else(|| kernel_mismatch("截面"))?;
    let guard = holder
        .0
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    match &*guard {
        SectionState::Data(data) => Ok(data.clone()),
        SectionState::Error(error) => Err(error.clone()),
    }
}

/// OCCT/B-rep geometry kernel.
#[derive(Clone, Copy, Debug, Default)]
pub struct OcctKernel;

impl OcctKernel {
    fn boolean_solids(
        &self,
        shapes: &[&SolidShape],
        op: BooleanOp,
    ) -> Result<SolidShape, KernelError> {
        let _guard = lock_occt();
        let groups: Vec<Vec<Solid>> = shapes
            .iter()
            .map(|shape| solids_from(shape))
            .collect::<Result<_, _>>()?;
        if groups.is_empty() {
            return Err(KernelError::new("ARG_COUNT", "布尔运算至少需要一个实体。"));
        }
        let result: Vec<Solid> = match op {
            BooleanOp::Union => {
                let all: Vec<&Solid> = groups.iter().flatten().collect();
                if all.len() == 1 {
                    return Ok(make_solid(all[0].clone()));
                }
                union_solids_vec(all.into_iter().cloned().collect())?
            }
            BooleanOp::Subtract => {
                let mut result = Vec::new();
                let cutters: Vec<&Solid> = groups.iter().skip(1).flatten().collect();
                for solid in &groups[0] {
                    let mut expression = Boolean::from(solid);
                    for cutter in &cutters {
                        expression = expression - *cutter;
                    }
                    match expression.build_vec() {
                        Ok(mut pieces) => result.append(&mut pieces),
                        Err(cadrum::Error::NotOne(0)) => {}
                        Err(error) => return Err(cadrum_error(error)),
                    }
                }
                result
            }
            BooleanOp::Intersect => {
                let mut current = groups[0].clone();
                for group in groups.iter().skip(1) {
                    let mut next = Vec::new();
                    for a in &current {
                        for b in group {
                            let expression = Boolean::from(a) * b;
                            match expression.build_vec() {
                                Ok(mut pieces) => next.append(&mut pieces),
                                Err(cadrum::Error::NotOne(0)) => {}
                                Err(error) => return Err(cadrum_error(error)),
                            }
                        }
                    }
                    current = next;
                    if current.is_empty() {
                        break;
                    }
                }
                current
            }
        };
        if result.is_empty() {
            return Err(
                KernelError::new("EMPTY_MODEL", "布尔运算把几何体完全删除了。")
                    .with_hint("检查尺寸、位置和差集顺序。"),
            );
        }
        Ok(make_solids(result))
    }
}

#[derive(Clone, Copy)]
enum BooleanOp {
    Union,
    Subtract,
    Intersect,
}

/* ----------------------------- profile helpers ---------------------------- */

fn clean_contour(contour: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::with_capacity(contour.len());
    for point in contour {
        if out.last().is_none_or(|last| {
            (last[0] - point[0]).abs() > 1e-12 || (last[1] - point[1]).abs() > 1e-12
        }) {
            out.push(*point);
        }
    }
    if out.len() > 1 {
        let first = out[0];
        let last = out[out.len() - 1];
        if (first[0] - last[0]).abs() <= 1e-12 && (first[1] - last[1]).abs() <= 1e-12 {
            out.pop();
        }
    }
    out
}

fn signed_area(contour: &[[f64; 2]]) -> f64 {
    let mut sum = 0.0;
    for i in 0..contour.len() {
        let [x0, y0] = contour[i];
        let [x1, y1] = contour[(i + 1) % contour.len()];
        sum += x0 * y1 - x1 * y0;
    }
    sum * 0.5
}

fn point_in_polygon(point: [f64; 2], polygon: &[[f64; 2]]) -> bool {
    let [x, y] = point;
    let mut inside = false;
    let mut j = polygon.len().saturating_sub(1);
    for i in 0..polygon.len() {
        let [xi, yi] = polygon[i];
        let [xj, yj] = polygon[j];
        let cross = (xi - x) * (yj - y) - (yi - y) * (xj - x);
        let on_boundary = cross.abs() < 1e-9
            && x >= xi.min(xj) - 1e-9
            && x <= xi.max(xj) + 1e-9
            && y >= yi.min(yj) - 1e-9
            && y <= yi.max(yj) + 1e-9;
        if on_boundary {
            return true;
        }
        if (yi > y) != (yj > y) {
            let x_cross = (xj - xi) * (y - yi) / (yj - yi) + xi;
            if x < x_cross {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

/// Group raw contours into (outer, holes) groups, using containment.
fn group_contours(contours: &[Vec<[f64; 2]>]) -> Vec<Vec<Vec<[f64; 2]>>> {
    let mut loops: Vec<Vec<[f64; 2]>> = contours
        .iter()
        .map(|contour| clean_contour(contour))
        .filter(|contour| contour.len() >= 3)
        .collect();
    loops.sort_by(|a, b| {
        signed_area(b)
            .abs()
            .partial_cmp(&signed_area(a).abs())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let areas: Vec<f64> = loops.iter().map(|l| signed_area(l).abs()).collect();
    let mut parents: Vec<Option<usize>> = vec![None; loops.len()];
    for i in 0..loops.len() {
        let probe = loops[i][0];
        for j in 0..i {
            if areas[j] > areas[i] && point_in_polygon(probe, &loops[j]) {
                parents[i] = Some(j);
                break;
            }
        }
    }
    let mut groups: Vec<Vec<Vec<[f64; 2]>>> = Vec::new();
    let mut group_index: HashMap<usize, usize> = HashMap::new();
    for i in 0..loops.len() {
        if parents[i].is_none() {
            group_index.insert(i, groups.len());
            groups.push(vec![loops[i].clone()]);
        }
    }
    for i in 0..loops.len() {
        if let Some(parent) = parents[i] {
            if let Some(&gi) = group_index.get(&parent) {
                groups[gi].push(loops[i].clone());
            }
        }
    }
    groups
}

fn contour_edges(contour: &[[f64; 2]]) -> Result<Vec<Edge>, KernelError> {
    let points: Vec<DVec3> = contour
        .iter()
        .map(|[x, y]| DVec3::new(*x, *y, 0.0))
        .collect();
    Edge::polygon(&points).map_err(|err| KernelError::new("GEOMETRY_ERROR", err.to_string()))
}

fn section_loop_edges(data: &SectionData) -> Result<Vec<Edge>, KernelError> {
    if data.native.is_some() {
        let faces = native_section_faces(data)?;
        if faces.len() != 1 || faces[0].wire_count() != 1 {
            return Err(KernelError::new(
                "KERNEL_UNSUPPORTED",
                "loft 目前只支持单轮廓截面；带孔、多轮廓或多实体的截面暂不支持。",
            ));
        }
        return Ok(faces[0].iter_edge().cloned().collect());
    }
    let contours = match &data.exact {
        Some(ExactProfile::Circle { center, radius }) => {
            let edge = Edge::circle(*radius, DVec3::Z)
                .map_err(|err| KernelError::new("GEOMETRY_ERROR", err.to_string()))?
                .translate(DVec3::new(center[0], center[1], 0.0));
            return Ok(vec![edge]);
        }
        Some(ExactProfile::Contours(contours)) => contours.as_slice(),
        None => {
            let polygons = data.cross.to_polygons();
            return loft_polygon_loop(&polygons);
        }
    };
    loft_polygon_loop(contours)
}

fn loft_polygon_loop(contours: &[Vec<[f64; 2]>]) -> Result<Vec<Edge>, KernelError> {
    let groups = group_contours(contours);
    if groups.len() != 1 || groups[0].len() != 1 {
        return Err(KernelError::new(
            "KERNEL_UNSUPPORTED",
            "loft 目前只支持单轮廓截面；带孔或多轮廓的截面暂不支持。",
        ));
    }
    contour_edges(&groups[0][0])
}

fn profile_groups(data: &SectionData) -> Result<Vec<Vec<Edge>>, KernelError> {
    match &data.exact {
        Some(ExactProfile::Circle { center, radius }) => {
            let edge = Edge::circle(*radius, DVec3::Z)
                .and_then(|edge| Ok(edge.translate(DVec3::new(center[0], center[1], 0.0))))
                .map_err(|err: cadrum::Error| {
                    KernelError::new("GEOMETRY_ERROR", err.to_string())
                })?;
            Ok(vec![vec![edge]])
        }
        Some(ExactProfile::Contours(contours)) => group_contours(contours)
            .iter()
            .map(|group| {
                let mut out = Vec::new();
                for contour in group {
                    out.extend(contour_edges(contour)?);
                }
                Ok(out)
            })
            .collect(),
        None => group_contours(&data.cross.to_polygons())
            .iter()
            .map(|group| {
                let mut out = Vec::new();
                for contour in group {
                    out.extend(contour_edges(contour)?);
                }
                Ok(out)
            })
            .collect(),
    }
}

const SECTION_PRISM_HEIGHT: f64 = 1.0;

fn native_section_data(faces: Vec<Face>) -> SectionData {
    SectionData {
        cross: CrossSection::empty(),
        exact: None,
        native: Some(Arc::new(Mutex::new(faces))),
    }
}

fn section_prisms(data: &SectionData, height: f64) -> Result<Vec<Solid>, KernelError> {
    if let Some(native) = data.native.as_ref() {
        let faces = native
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut solids = Vec::with_capacity(faces.len());
        for face in faces.iter() {
            let edges: Vec<&Edge> = face.iter_edge().collect();
            if edges.is_empty() {
                continue;
            }
            solids.push(Solid::extrude(edges, DVec3::Z * height).map_err(cadrum_error)?);
        }
        return Ok(solids);
    }
    let groups = profile_groups(data)?;
    let mut solids = Vec::with_capacity(groups.len());
    for group in groups {
        if group.is_empty() {
            continue;
        }
        solids.push(Solid::extrude(group.iter(), DVec3::Z * height).map_err(cadrum_error)?);
    }
    Ok(solids)
}

fn transformed_section(
    data: &SectionData,
    mut transform: impl FnMut(Solid) -> Result<Solid, KernelError>,
) -> Result<SectionData, KernelError> {
    let prisms = section_prisms(data, SECTION_PRISM_HEIGHT)?;
    if prisms.is_empty() {
        return Ok(native_section_data(Vec::new()));
    }
    let mut solids = Vec::with_capacity(prisms.len());
    for prism in prisms {
        solids.push(transform(prism)?);
    }
    let faces = slice_faces(&solids, SECTION_PRISM_HEIGHT / 2.0)?;
    Ok(native_section_data(faces))
}

fn vertical_corner_edge_ids(solid: &Solid) -> HashSet<u64> {
    let mut edge_faces: HashMap<u64, HashSet<u64>> = HashMap::new();
    for face in solid.iter_face() {
        let face_id = face.id();
        for edge in face.iter_edge() {
            edge_faces.entry(edge.id()).or_default().insert(face_id);
        }
    }
    solid
        .iter_edge()
        .filter(|edge| {
            let delta = edge.end_point() - edge.start_point();
            let length = delta.length();
            length > 1e-12
                && delta.x.abs() <= 1e-9 * length
                && delta.y.abs() <= 1e-9 * length
                && edge_faces
                    .get(&edge.id())
                    .is_some_and(|faces| faces.len() >= 2)
        })
        .map(|edge| edge.id())
        .collect()
}

fn fillet_section_prisms(prisms: Vec<Solid>, r: f64) -> Result<Vec<Solid>, KernelError> {
    let mut solids = Vec::with_capacity(prisms.len());
    for solid in prisms {
        let ids = vertical_corner_edge_ids(&solid);
        if ids.is_empty() {
            solids.push(solid);
            continue;
        }
        let edges: Vec<&Edge> = solid
            .iter_edge()
            .filter(|edge| ids.contains(&edge.id()))
            .collect();
        solids.push(solid.fillet_edges(r, edges).map_err(cadrum_error)?);
    }
    Ok(solids)
}

fn chamfer_section_prisms(prisms: Vec<Solid>, c: f64) -> Result<Vec<Solid>, KernelError> {
    let mut solids = Vec::with_capacity(prisms.len());
    for solid in prisms {
        let ids = vertical_corner_edge_ids(&solid);
        if ids.is_empty() {
            solids.push(solid);
            continue;
        }
        let edges: Vec<&Edge> = solid
            .iter_edge()
            .filter(|edge| ids.contains(&edge.id()))
            .collect();
        solids.push(solid.chamfer_edges(c, edges).map_err(cadrum_error)?);
    }
    Ok(solids)
}

fn native_section_faces(data: &SectionData) -> Result<Vec<Face>, KernelError> {
    if let Some(native) = data.native.as_ref() {
        let faces = native
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        return Ok(faces.iter().map(Face::shallow).collect());
    }
    let prisms = section_prisms(data, SECTION_PRISM_HEIGHT)?;
    slice_faces(&prisms, SECTION_PRISM_HEIGHT / 2.0)
}

fn slice_faces(solids: &[Solid], z: f64) -> Result<Vec<Face>, KernelError> {
    let mut faces = Vec::new();
    for solid in solids {
        let [min, max] = solid.bounding_box();
        if z < min.z - 1e-9 || z > max.z + 1e-9 {
            continue;
        }
        let lower = Solid::half_space(DVec3::new(0.0, 0.0, z), -DVec3::Z);
        let pieces = match (Boolean::from(solid) * &lower).build_vec() {
            Ok(pieces) => pieces,
            Err(cadrum::Error::NotOne(0)) => Vec::new(),
            Err(error) => return Err(cadrum_error(error)),
        };
        for piece in pieces {
            let piece = piece.translate(DVec3::Z * -z);
            for face in piece.iter_face() {
                let Some(surface) = face.surface() else {
                    continue;
                };
                if !matches!(surface.kind, SurfaceKind::Plane) {
                    continue;
                }
                let center = face.center();
                if center.z.abs() > 1e-5 {
                    continue;
                }
                let (_, outward) = face.project(center);
                if outward.dot(DVec3::Z) < 1.0 - 1e-4 {
                    continue;
                }
                faces.push(face.shallow());
            }
        }
    }
    Ok(faces)
}

fn subtract_prisms(base: &[Solid], cutters: &[Solid]) -> Result<Vec<Solid>, KernelError> {
    let mut result = Vec::new();
    for solid in base {
        let mut expression = Boolean::from(solid);
        for cutter in cutters {
            expression = expression - cutter;
        }
        match expression.build_vec() {
            Ok(mut pieces) => result.append(&mut pieces),
            Err(cadrum::Error::NotOne(0)) => {}
            Err(error) => return Err(cadrum_error(error)),
        }
    }
    Ok(result)
}

fn intersect_prisms(base: &[Solid], cutters: &[Solid]) -> Result<Vec<Solid>, KernelError> {
    let mut result = Vec::new();
    for solid in base {
        for cutter in cutters {
            let expression = Boolean::from(solid) * cutter;
            match expression.build_vec() {
                Ok(mut pieces) => result.append(&mut pieces),
                Err(cadrum::Error::NotOne(0)) => {}
                Err(error) => return Err(cadrum_error(error)),
            }
        }
    }
    Ok(result)
}

fn union_solids_vec(solids: Vec<Solid>) -> Result<Vec<Solid>, KernelError> {
    if solids.is_empty() {
        return Err(KernelError::new("EMPTY_MODEL", "几何结果为空。"));
    }
    if solids.len() == 1 {
        return Ok(solids);
    }
    let expression = solids
        .iter()
        .map(Boolean::from)
        .reduce(|a, b| a + b)
        .expect("nonempty solids");
    match expression.build_vec() {
        Ok(pieces) if pieces.is_empty() => Err(KernelError::new(
            "EMPTY_MODEL",
            "布尔并集没有产生任何实体。",
        )),
        Ok(pieces) => Ok(pieces),
        Err(error) => Err(cadrum_error(error)),
    }
}

fn exact_from_cross(cross: &CrossSection, contours: Vec<Vec<[f64; 2]>>) -> SectionData {
    SectionData {
        cross: cross.clone(),
        exact: Some(ExactProfile::Contours(contours)),
        native: None,
    }
}

#[derive(Clone)]
enum LoftContour {
    Circle { center: [f64; 2], radius: f64 },
    Polygon(Vec<[f64; 2]>),
}

fn circle_points(center: [f64; 2], radius: f64, steps: usize) -> Vec<[f64; 2]> {
    let steps = steps.max(8);
    (0..steps)
        .map(|i| {
            let angle = std::f64::consts::TAU * i as f64 / steps as f64;
            [
                center[0] + radius * angle.cos(),
                center[1] + radius * angle.sin(),
            ]
        })
        .collect()
}

fn loft_groups(data: &SectionData, sx: f64, sy: f64) -> Vec<Vec<LoftContour>> {
    match &data.exact {
        Some(ExactProfile::Circle { center, radius }) => {
            if (sx - sy).abs() <= 1e-12 {
                vec![vec![LoftContour::Circle {
                    center: *center,
                    radius: *radius,
                }]]
            } else {
                vec![vec![LoftContour::Polygon(circle_points(
                    *center, *radius, 96,
                ))]]
            }
        }
        Some(ExactProfile::Contours(contours)) => group_contours(contours)
            .into_iter()
            .map(|group| group.into_iter().map(LoftContour::Polygon).collect())
            .collect(),
        None => group_contours(&data.cross.to_polygons())
            .into_iter()
            .map(|group| group.into_iter().map(LoftContour::Polygon).collect())
            .collect(),
    }
}

fn loft_sections(
    contour: &LoftContour,
    h: f64,
    z0: f64,
    sx: f64,
    sy: f64,
    twist: f64,
    segments: usize,
) -> Result<Vec<Vec<Edge>>, KernelError> {
    let segments = segments.max(2);
    let mut sections = Vec::with_capacity(segments);
    for i in 0..segments {
        let t = i as f64 / (segments - 1) as f64;
        let x_scale = 1.0 + (sx - 1.0) * t;
        let y_scale = 1.0 + (sy - 1.0) * t;
        let angle = twist.to_radians() * t;
        let (sin, cos) = angle.sin_cos();
        let z = z0 + h * t;
        let transform = |p: [f64; 2]| -> DVec3 {
            let x = p[0] * x_scale;
            let y = p[1] * y_scale;
            DVec3::new(x * cos - y * sin, x * sin + y * cos, z)
        };
        let edges = match contour {
            LoftContour::Circle { center, radius } => {
                let c = transform(*center);
                Edge::circle(radius * x_scale, DVec3::Z)
                    .and_then(|edge| Ok(edge.translate(c)))
                    .map_err(cadrum_error)
                    .map(|edge| vec![edge])?
            }
            LoftContour::Polygon(points) => {
                let points: Vec<DVec3> = points.iter().map(|p| transform(*p)).collect();
                Edge::polygon(&points).map_err(cadrum_error)?
            }
        };
        sections.push(edges);
    }
    Ok(sections)
}

fn loft_contour_solid(
    contour: &LoftContour,
    h: f64,
    z0: f64,
    sx: f64,
    sy: f64,
    twist: f64,
    segments: usize,
) -> Result<Solid, KernelError> {
    let sections = loft_sections(contour, h, z0, sx, sy, twist, segments)?;
    Solid::loft(sections.iter(), true).map_err(cadrum_error)
}

fn extrude_loft(
    data: &SectionData,
    h: f64,
    center: bool,
    div: i32,
    twist: f64,
    sx: f64,
    sy: f64,
) -> Result<Vec<Solid>, KernelError> {
    let segments = if div > 0 {
        (div + 1) as usize
    } else if twist != 0.0 {
        16
    } else {
        2
    };
    let z0 = if center { -h / 2.0 } else { 0.0 };
    let groups = loft_groups(data, sx, sy);
    let mut results = Vec::new();
    for group in groups {
        let Some(outer) = group.first() else {
            continue;
        };
        let mut outer = loft_contour_solid(outer, h, z0, sx, sy, twist, segments)?;
        for hole in group.iter().skip(1) {
            let hole = loft_contour_solid(hole, h, z0, sx, sy, twist, segments)?;
            let mut expression = Boolean::from(&outer);
            expression = expression - &hole;
            outer = expression
                .build_vec()
                .map_err(cadrum_error)?
                .into_iter()
                .next()
                .ok_or_else(|| KernelError::new("EMPTY_MODEL", "扭曲挤出后没有实体。"))?;
        }
        results.push(outer);
    }
    union_solids_vec(results)
}

fn cadrum_face_error(error: cadrum::Error) -> KernelError {
    KernelError::new("GEOMETRY_ERROR", error.to_string())
}

fn selection_axis(axis: [f64; 3], what: &str) -> Result<DVec3, KernelError> {
    let vector = DVec3::new(axis[0], axis[1], axis[2]);
    let length = vector.length();
    if length <= 1e-12 {
        return Err(KernelError::new(
            "VALUE_RANGE",
            format!("{what} 不能是零向量。"),
        ));
    }
    Ok(vector / length)
}

fn selected_edge_ids(
    solid: &Solid,
    selection: &EdgeSelection,
) -> Result<std::collections::HashSet<u64>, KernelError> {
    let mut edges = std::collections::HashSet::new();
    match selection {
        EdgeSelection::All => {
            edges.extend(solid.iter_edge().map(|edge| edge.id()));
        }
        EdgeSelection::EdgesParallel(axis) => {
            let axis = selection_axis(*axis, "edge-axis")?;
            for edge in solid.iter_edge() {
                let start = edge.start_point();
                let end = edge.end_point();
                let direction = end - start;
                if direction.length() > 1e-12 && direction.normalize().dot(axis).abs() >= 1.0 - 1e-4
                {
                    edges.insert(edge.id());
                }
            }
        }
        EdgeSelection::FacesNormal(normal) => {
            let normal = selection_axis(*normal, "face-normal")?;
            for face in solid.iter_face() {
                let (_, outward) = face.project(face.center());
                if outward.dot(normal) < 1.0 - 1e-4 {
                    continue;
                }
                for edge in face.iter_edge() {
                    edges.insert(edge.id());
                }
            }
        }
        EdgeSelection::EdgesNear(point) => {
            let point = DVec3::new(point[0], point[1], point[2]);
            let mut best = f64::INFINITY;
            for edge in solid.iter_edge() {
                let distance = (edge.project(point).0 - point).length();
                if distance < best - 1e-7 {
                    best = distance;
                    edges.clear();
                }
                if distance <= best + 1e-7 {
                    edges.insert(edge.id());
                }
            }
        }
        EdgeSelection::FacesNear(point) => {
            let point = DVec3::new(point[0], point[1], point[2]);
            let mut best = f64::INFINITY;
            for face in solid.iter_face() {
                let distance = (face.project(point).0 - point).length();
                if distance < best - 1e-7 {
                    best = distance;
                    edges.clear();
                }
                if distance <= best + 1e-7 {
                    for edge in face.iter_edge() {
                        edges.insert(edge.id());
                    }
                }
            }
        }
        EdgeSelection::EdgesById(ids) => {
            for edge in solid.iter_edge() {
                if ids.contains(&edge.id()) {
                    edges.insert(edge.id());
                }
            }
        }
        EdgeSelection::FacesById(ids) => {
            for face in solid.iter_face() {
                if ids.contains(&face.id()) {
                    for edge in face.iter_edge() {
                        edges.insert(edge.id());
                    }
                }
            }
        }
        EdgeSelection::EdgesByIndex(indices) => {
            for (index, edge) in solid.iter_edge().enumerate() {
                if indices.contains(&index) {
                    edges.insert(edge.id());
                }
            }
        }
        EdgeSelection::FacesByIndex(indices) => {
            for (index, face) in solid.iter_face().enumerate() {
                if indices.contains(&index) {
                    for edge in face.iter_edge() {
                        edges.insert(edge.id());
                    }
                }
            }
        }
    }
    Ok(edges)
}

fn hull_brep(points: &[[f64; 3]]) -> Result<Solid, KernelError> {
    let hull = Manifold::hull_pts(points);
    if hull.is_empty() {
        return Err(KernelError::new("EMPTY_MODEL", "凸包没有产生几何体。"));
    }
    let hull_mesh = hull.calculate_normals(30.0);
    let (props, n_props, tris) = hull_mesh.to_mesh_f64();
    if n_props < 3 || tris.is_empty() {
        return Err(KernelError::new("EMPTY_MODEL", "凸包网格为空。"));
    }
    let vertex_count = props.len() / n_props;
    let positions: Vec<DVec3> = (0..vertex_count)
        .map(|i| {
            let b = i * n_props;
            DVec3::new(props[b], props[b + 1], props[b + 2])
        })
        .collect();
    let mut faces = Vec::with_capacity(tris.len() / 3);
    for tri in tris.chunks_exact(3) {
        let a = positions[tri[0] as usize];
        let b = positions[tri[1] as usize];
        let c = positions[tri[2] as usize];
        let normal = (b - a).cross(c - a);
        if normal.length() <= 1e-12 {
            continue;
        }
        let surface = Surface {
            origin: a,
            axis_z: normal.normalize(),
            axis_x: (b - a).normalize(),
            kind: SurfaceKind::Plane,
        };
        let e0 = Edge::line(a, b).map_err(cadrum_face_error)?;
        let e1 = Edge::line(b, c).map_err(cadrum_face_error)?;
        let e2 = Edge::line(c, a).map_err(cadrum_face_error)?;
        let face = Face::face(&surface, [&e0, &e1, &e2]).map_err(cadrum_face_error)?;
        faces.push(face);
    }
    if faces.is_empty() {
        return Err(KernelError::new("EMPTY_MODEL", "凸包没有有效面。"));
    }
    Solid::sew(&faces, 1e-6).map_err(cadrum_face_error)
}

/* --------------------------------- kernel -------------------------------- */

impl Kernel for OcctKernel {
    fn name(&self) -> &'static str {
        "occt"
    }

    fn version(&self) -> String {
        "OpenCASCADE 8.0.2 (cadrum 0.9.3+vendor)".to_string()
    }

    fn cube_solid(&self, size: [f64; 3], center: bool) -> SolidShape {
        let _guard = lock_occt();
        let half = DVec3::new(size[0] / 2.0, size[1] / 2.0, size[2] / 2.0);
        let (a, b) = if center {
            (-half, half)
        } else {
            (DVec3::ZERO, DVec3::new(size[0], size[1], size[2]))
        };
        make_solid(Solid::cube(a, b))
    }

    fn square_section(&self, size: [f64; 2], center: bool) -> SectionShape {
        let (x0, y0) = if center {
            (-size[0] / 2.0, -size[1] / 2.0)
        } else {
            (0.0, 0.0)
        };
        let contours = vec![vec![
            [x0, y0],
            [x0 + size[0], y0],
            [x0 + size[0], y0 + size[1]],
            [x0, y0 + size[1]],
        ]];
        let cross = CrossSection::square(size[0], size[1], center);
        make_section(exact_from_cross(&cross, contours))
    }

    fn cylinder_solid(&self, h: f64, r: f64, r2: f64, _seg: i32, center: bool) -> SolidShape {
        let _guard = lock_occt();
        let mut solid = if (r - r2).abs() <= 1e-12 {
            Solid::cylinder(r, DVec3::Z * h)
        } else {
            Solid::cone(r, r2, DVec3::Z * h)
        };
        if center {
            solid = solid.translate(DVec3::Z * (-h / 2.0));
        }
        make_solid(solid)
    }

    fn sphere_solid(&self, r: f64, _seg: i32) -> SolidShape {
        let _guard = lock_occt();
        make_solid(Solid::sphere(r))
    }

    fn torus_solid(&self, r: f64, r2: f64, _seg: i32) -> SolidShape {
        let _guard = lock_occt();
        make_solid(Solid::torus(r, r2, DVec3::Z))
    }

    fn circle_section(&self, r: f64, _seg: i32) -> SectionShape {
        let cross = CrossSection::circle(r, 64);
        make_section(SectionData {
            cross,
            exact: Some(ExactProfile::Circle {
                center: [0.0, 0.0],
                radius: r,
            }),
            native: None,
        })
    }

    fn poly_section(&self, contours: &[Vec<[f64; 2]>]) -> SectionShape {
        let cross = CrossSection::from_polygons(contours);
        make_section(exact_from_cross(&cross, contours.to_vec()))
    }

    fn extrude(
        &self,
        section: &SectionShape,
        h: f64,
        center: bool,
        div: i32,
        twist: f64,
        sx: f64,
        sy: f64,
    ) -> SolidShape {
        let _guard = lock_occt();
        let data = match section_data(section) {
            Ok(data) => data,
            Err(error) => return error_solid(error),
        };
        if let Some(native) = data.native.as_ref() {
            if twist != 0.0 || (sx - 1.0).abs() > 1e-12 || (sy - 1.0).abs() > 1e-12 {
                return error_solid(
                    KernelError::new(
                        "KERNEL_UNSUPPORTED",
                        "OCCT 原生截面暂不支持带 :twist/:scale 的挤出。",
                    )
                    .with_hint("先对截面做布尔/变换再使用普通挤出，或等待原生 2D 特征。"),
                );
            }
            let faces = native
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if faces.is_empty() {
                return error_solid(KernelError::new("NO_MODEL", "该截面没有可挤出的面。"));
            }
            let mut solids = Vec::with_capacity(faces.len());
            for face in faces.iter() {
                let edges: Vec<&Edge> = face.iter_edge().collect();
                if edges.is_empty() {
                    continue;
                }
                let mut solid = match Solid::extrude(edges, DVec3::Z * h) {
                    Ok(solid) => solid,
                    Err(error) => return error_solid(cadrum_error(error)),
                };
                if center {
                    solid = solid.translate(DVec3::Z * (-h / 2.0));
                }
                solids.push(solid);
            }
            if solids.is_empty() {
                return error_solid(KernelError::new("NO_MODEL", "挤出没有产生实体。"));
            }
            return make_solids(solids);
        }
        if twist != 0.0 || (sx - 1.0).abs() > 1e-12 || (sy - 1.0).abs() > 1e-12 {
            return match extrude_loft(&data, h, center, div, twist, sx, sy) {
                Ok(solids) => make_solids(solids),
                Err(error) => error_solid(error),
            };
        }
        let groups = match profile_groups(&data) {
            Ok(groups) => groups,
            Err(error) => return error_solid(error),
        };
        let result = groups
            .iter()
            .map(|edges| {
                let mut solid = Solid::extrude(edges, DVec3::Z * h).map_err(cadrum_error)?;
                if center {
                    solid = solid.translate(DVec3::Z * (-h / 2.0));
                }
                Ok(solid)
            })
            .collect::<Result<Vec<_>, KernelError>>()
            .and_then(union_solids_vec);
        match result {
            Ok(solids) => make_solids(solids),
            Err(error) => error_solid(error),
        }
    }

    fn revolve(&self, section: &SectionShape, _seg: i32, angle: f64) -> SolidShape {
        let _guard = lock_occt();
        let data = match section_data(section) {
            Ok(data) => data,
            Err(error) => return error_solid(error),
        };
        let radians = angle.clamp(-360.0, 360.0).to_radians();
        if let Some(native) = data.native.as_ref() {
            let faces = native
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if faces.is_empty() {
                return error_solid(KernelError::new("NO_MODEL", "该截面没有可旋转的面。"));
            }
            let mut solids = Vec::with_capacity(faces.len());
            for face in faces.iter() {
                let edges: Vec<&Edge> = face.iter_edge().collect();
                if edges.is_empty() {
                    continue;
                }
                let solid = match Solid::revolve(edges, DVec3::ZERO, DVec3::Y, radians) {
                    Ok(solid) => solid,
                    Err(error) => return error_solid(cadrum_error(error)),
                };
                solids.push(solid);
            }
            if solids.is_empty() {
                return error_solid(KernelError::new("NO_MODEL", "旋转没有产生实体。"));
            }
            return make_solids(solids);
        }
        let groups = match profile_groups(&data) {
            Ok(groups) => groups,
            Err(error) => return error_solid(error),
        };
        let result = groups
            .iter()
            .map(|edges| {
                Solid::revolve(edges, DVec3::ZERO, DVec3::Y, radians).map_err(cadrum_error)
            })
            .collect::<Result<Vec<_>, KernelError>>()
            .and_then(union_solids_vec);
        match result {
            Ok(solids) => make_solids(solids),
            Err(error) => error_solid(error),
        }
    }

    fn loft_sections(
        &self,
        sections: &[&SectionShape],
        heights: &[f64],
        ruled: bool,
    ) -> Result<SolidShape, KernelError> {
        let _guard = lock_occt();
        if sections.len() < 2 {
            return Err(KernelError::new("ARG_COUNT", "loft 至少需要 2 个截面。"));
        }
        if sections.len() != heights.len() {
            return Err(KernelError::new(
                "ARG_COUNT",
                "loft 的 :z 数量必须与截面数量一致。",
            ));
        }
        let mut loops = Vec::with_capacity(sections.len());
        for (section, z) in sections.iter().zip(heights.iter()) {
            let data = section_data(section)?;
            let edges = section_loop_edges(&data)?;
            loops.push(
                edges
                    .into_iter()
                    .map(|edge| edge.translate(DVec3::new(0.0, 0.0, *z)))
                    .collect::<Vec<Edge>>(),
            );
        }
        let solid =
            Solid::loft(loops.iter().map(|edges| edges.iter()), ruled).map_err(cadrum_error)?;
        Ok(make_solid(solid))
    }

    fn sweep_section(
        &self,
        section: &SectionShape,
        path: &[[f64; 3]],
        frame: SweepFrame,
    ) -> Result<SolidShape, KernelError> {
        let _guard = lock_occt();
        if path.len() < 2 {
            return Err(KernelError::new(
                "ARG_COUNT",
                "sweep 的路径至少需要 2 个点。",
            ));
        }
        let points: Vec<DVec3> = path.iter().map(|p| DVec3::new(p[0], p[1], p[2])).collect();
        for pair in points.windows(2) {
            if (pair[1] - pair[0]).length_squared() < 1e-20 {
                return Err(KernelError::new(
                    "VALUE_RANGE",
                    "sweep 的路径不能包含连续的重复点。",
                ));
            }
        }
        let start = points[0];
        let tangent = (points[1] - start).normalize();
        let x_hint = if tangent.dot(DVec3::Z).abs() > 0.9 {
            DVec3::X
        } else {
            DVec3::Z
        };
        let data = section_data(section)?;
        let edges = section_loop_edges(&data)?;
        let profile: Vec<Edge> = edges
            .into_iter()
            .map(|edge| edge.align_z(tangent, x_hint).translate(start))
            .collect();
        let spine = points
            .windows(2)
            .map(|pair| Edge::line(pair[0], pair[1]).map_err(cadrum_error))
            .collect::<Result<Vec<_>, _>>()?;
        let orient = match frame {
            SweepFrame::Fixed => Frame::Fixed,
            SweepFrame::Torsion => Frame::Torsion,
            SweepFrame::Up(up) => Frame::Up(DVec3::new(up[0], up[1], up[2])),
        };
        let solid = Solid::sweep(profile.iter(), spine.iter(), orient).map_err(cadrum_error)?;
        Ok(make_solid(solid))
    }

    fn sweep_helix(
        &self,
        section: &SectionShape,
        radius: f64,
        pitch: f64,
        height: f64,
        axis: [f64; 3],
        start: [f64; 3],
        x_ref: [f64; 3],
    ) -> Result<SolidShape, KernelError> {
        let _guard = lock_occt();
        if radius <= 0.0 || pitch <= 0.0 || height <= 0.0 {
            return Err(KernelError::new(
                "VALUE_RANGE",
                "sweep_helix 需要正的半径、螺距和高度。",
            ));
        }
        let axis = DVec3::new(axis[0], axis[1], axis[2]);
        let x_ref = DVec3::new(x_ref[0], x_ref[1], x_ref[2]);
        let start = DVec3::new(start[0], start[1], start[2]);
        let helix = Edge::helix(radius, pitch, height, axis, x_ref)
            .map_err(cadrum_error)?
            .translate(start);
        let helix_start = helix.start_point();
        let tangent = helix.start_tangent();
        let radial = (helix_start - start)
            .try_normalize()
            .ok_or_else(|| KernelError::new("GEOMETRY_ERROR", "sweep_helix 起点退化。"))?;
        let data = section_data(section)?;
        let edges = section_loop_edges(&data)?;
        let profile: Vec<Edge> = edges
            .into_iter()
            .map(|edge| edge.align_z(tangent, radial).translate(helix_start))
            .collect();
        let solid = Solid::sweep(profile.iter(), std::iter::once(&helix), Frame::Torsion)
            .map_err(cadrum_error)?;
        Ok(make_solid(solid))
    }

    fn union_solids(&self, shapes: &[&SolidShape]) -> SolidShape {
        match self.boolean_solids(shapes, BooleanOp::Union) {
            Ok(shape) => shape,
            Err(error) => error_solid(error),
        }
    }

    fn subtract_solids(&self, shapes: &[&SolidShape]) -> SolidShape {
        match self.boolean_solids(shapes, BooleanOp::Subtract) {
            Ok(shape) => shape,
            Err(error) => error_solid(error),
        }
    }

    fn intersect_solids(&self, shapes: &[&SolidShape]) -> SolidShape {
        match self.boolean_solids(shapes, BooleanOp::Intersect) {
            Ok(shape) => shape,
            Err(error) => error_solid(error),
        }
    }

    fn union_sections(&self, shapes: &[&SectionShape]) -> SectionShape {
        let _guard = lock_occt();
        let mut prisms = Vec::new();
        for shape in shapes {
            let data = match section_data(shape) {
                Ok(data) => data,
                Err(error) => return error_section(error),
            };
            let mut part = match section_prisms(&data, SECTION_PRISM_HEIGHT) {
                Ok(part) => part,
                Err(error) => return error_section(error),
            };
            prisms.append(&mut part);
        }
        if prisms.is_empty() {
            return make_section(native_section_data(Vec::new()));
        }
        let solids = match union_solids_vec(prisms) {
            Ok(solids) => solids,
            Err(error) => return error_section(error),
        };
        let faces = match slice_faces(&solids, SECTION_PRISM_HEIGHT / 2.0) {
            Ok(faces) => faces,
            Err(error) => return error_section(error),
        };
        make_section(native_section_data(faces))
    }

    fn subtract_sections(&self, shapes: &[&SectionShape]) -> SectionShape {
        let _guard = lock_occt();
        if shapes.is_empty() {
            return make_section(native_section_data(Vec::new()));
        }
        let base_data = match section_data(shapes[0]) {
            Ok(data) => data,
            Err(error) => return error_section(error),
        };
        let base = match section_prisms(&base_data, SECTION_PRISM_HEIGHT) {
            Ok(prisms) => prisms,
            Err(error) => return error_section(error),
        };
        let mut cutters = Vec::new();
        for shape in shapes.iter().skip(1) {
            let data = match section_data(shape) {
                Ok(data) => data,
                Err(error) => return error_section(error),
            };
            let mut part = match section_prisms(&data, SECTION_PRISM_HEIGHT) {
                Ok(part) => part,
                Err(error) => return error_section(error),
            };
            cutters.append(&mut part);
        }
        if base.is_empty() {
            return make_section(native_section_data(Vec::new()));
        }
        let solids = match subtract_prisms(&base, &cutters) {
            Ok(solids) => solids,
            Err(error) => return error_section(error),
        };
        let faces = match slice_faces(&solids, SECTION_PRISM_HEIGHT / 2.0) {
            Ok(faces) => faces,
            Err(error) => return error_section(error),
        };
        make_section(native_section_data(faces))
    }

    fn intersect_sections(&self, shapes: &[&SectionShape]) -> SectionShape {
        let _guard = lock_occt();
        if shapes.is_empty() {
            return make_section(native_section_data(Vec::new()));
        }
        let first = match section_data(shapes[0]) {
            Ok(data) => data,
            Err(error) => return error_section(error),
        };
        let mut current = match section_prisms(&first, SECTION_PRISM_HEIGHT) {
            Ok(prisms) => prisms,
            Err(error) => return error_section(error),
        };
        for shape in shapes.iter().skip(1) {
            if current.is_empty() {
                break;
            }
            let data = match section_data(shape) {
                Ok(data) => data,
                Err(error) => return error_section(error),
            };
            let part = match section_prisms(&data, SECTION_PRISM_HEIGHT) {
                Ok(prisms) => prisms,
                Err(error) => return error_section(error),
            };
            current = match intersect_prisms(&current, &part) {
                Ok(solids) => solids,
                Err(error) => return error_section(error),
            };
        }
        if current.is_empty() {
            return make_section(native_section_data(Vec::new()));
        }
        let faces = match slice_faces(&current, SECTION_PRISM_HEIGHT / 2.0) {
            Ok(faces) => faces,
            Err(error) => return error_section(error),
        };
        make_section(native_section_data(faces))
    }

    fn hull_solids(&self, shapes: &[&SolidShape]) -> SolidShape {
        let _guard = lock_occt();
        let mut points = Vec::new();
        for shape in shapes {
            let solids = match solids_from(shape) {
                Ok(solids) => solids,
                Err(error) => return error_solid(error),
            };
            for solid in solids {
                let mesh = match Solid::mesh([&solid], Tessellation::default()) {
                    Ok(mesh) => mesh,
                    Err(error) => return error_solid(cadrum_error(error)),
                };
                for vertex in mesh.vertices {
                    points.push([vertex.x, vertex.y, vertex.z]);
                }
            }
        }
        if points.is_empty() {
            return error_solid(KernelError::new("EMPTY_MODEL", "凸包输入没有顶点。"));
        }
        match hull_brep(&points) {
            Ok(solid) => make_solid(solid),
            Err(error) => error_solid(error),
        }
    }

    fn hull_sections(&self, shapes: &[&SectionShape]) -> SectionShape {
        if let Err(error) = reject_native_section(shapes, "hull") {
            return error_section(error);
        }
        let sections: Vec<CrossSection> = match shapes
            .iter()
            .map(|shape| section_data(shape).map(|data| data.cross))
            .collect::<Result<_, _>>()
        {
            Ok(sections) => sections,
            Err(error) => return error_section(error),
        };
        make_section(SectionData {
            cross: CrossSection::batch_hull(&sections),
            exact: None,
            native: None,
        })
    }

    fn translate_solid(&self, shape: &SolidShape, v: [f64; 3]) -> SolidShape {
        let _guard = lock_occt();
        match solids_from(shape) {
            Ok(solids) => make_solids(
                solids
                    .into_iter()
                    .map(|solid| solid.translate(DVec3::new(v[0], v[1], v[2])))
                    .collect(),
            ),
            Err(error) => error_solid(error),
        }
    }

    fn rotate_solid(&self, shape: &SolidShape, angles: [f64; 3]) -> SolidShape {
        let _guard = lock_occt();
        match solids_from(shape) {
            Ok(solids) => {
                // Manifold applies Euler rotations in z-y'-x" order. Applying
                // x, then y, then z to the solid yields the same Rz·Ry·Rx map.
                make_solids(
                    solids
                        .into_iter()
                        .map(|solid| {
                            solid
                                .rotate_x(angles[0].to_radians())
                                .rotate_y(angles[1].to_radians())
                                .rotate_z(angles[2].to_radians())
                        })
                        .collect(),
                )
            }
            Err(error) => error_solid(error),
        }
    }

    fn scale_solid(&self, shape: &SolidShape, v: [f64; 3]) -> SolidShape {
        let _guard = lock_occt();
        let uniform = (v[0] - v[1]).abs() <= 1e-12 && (v[0] - v[2]).abs() <= 1e-12;
        let factors = DVec3::new(v[0], v[1], v[2]);
        match solids_from(shape) {
            Ok(solids) => {
                let scaled = if uniform {
                    solids
                        .into_iter()
                        .map(|solid| Ok(solid.scale(DVec3::ZERO, v[0])))
                        .collect::<Result<Vec<_>, cadrum::Error>>()
                } else {
                    solids
                        .into_iter()
                        .map(|solid| solid.scale_nonuniform(DVec3::ZERO, factors))
                        .collect::<Result<Vec<_>, cadrum::Error>>()
                };
                match scaled {
                    Ok(solids) => make_solids(solids),
                    Err(error) => error_solid(cadrum_error(error)),
                }
            }
            Err(error) => error_solid(error),
        }
    }

    fn mirror_solid(&self, shape: &SolidShape, normal: [f64; 3]) -> SolidShape {
        let _guard = lock_occt();
        match solids_from(shape) {
            Ok(solids) => make_solids(
                solids
                    .into_iter()
                    .map(|solid| {
                        solid.mirror(DVec3::ZERO, DVec3::new(normal[0], normal[1], normal[2]))
                    })
                    .collect(),
            ),
            Err(error) => error_solid(error),
        }
    }

    fn translate_section(&self, shape: &SectionShape, v: [f64; 2]) -> SectionShape {
        let _guard = lock_occt();
        let data = match section_data(shape) {
            Ok(data) => data,
            Err(error) => return error_section(error),
        };
        match transformed_section(&data, |solid| {
            Ok(solid.translate(DVec3::new(v[0], v[1], 0.0)))
        }) {
            Ok(data) => make_section(data),
            Err(error) => error_section(error),
        }
    }

    fn rotate_section(&self, shape: &SectionShape, angle: f64) -> SectionShape {
        let _guard = lock_occt();
        let data = match section_data(shape) {
            Ok(data) => data,
            Err(error) => return error_section(error),
        };
        match transformed_section(&data, |solid| {
            Ok(solid.rotate(DVec3::ZERO, DVec3::Z, angle.to_radians()))
        }) {
            Ok(data) => make_section(data),
            Err(error) => error_section(error),
        }
    }

    fn scale_section(&self, shape: &SectionShape, v: [f64; 2]) -> SectionShape {
        let _guard = lock_occt();
        let data = match section_data(shape) {
            Ok(data) => data,
            Err(error) => return error_section(error),
        };
        let factors = DVec3::new(v[0], v[1], 1.0);
        match transformed_section(&data, |solid| {
            solid
                .scale_nonuniform(DVec3::ZERO, factors)
                .map_err(cadrum_error)
        }) {
            Ok(data) => make_section(data),
            Err(error) => error_section(error),
        }
    }

    fn mirror_section(&self, shape: &SectionShape, normal: [f64; 2]) -> SectionShape {
        let _guard = lock_occt();
        if normal[0] * normal[0] + normal[1] * normal[1] <= 1e-24 {
            return error_section(
                KernelError::new("VALUE_RANGE", "mirror 的法线不能是零向量。")
                    .with_hint("传入一个非零的二维方向向量。"),
            );
        }
        let data = match section_data(shape) {
            Ok(data) => data,
            Err(error) => return error_section(error),
        };
        match transformed_section(&data, |solid| {
            Ok(solid.mirror(DVec3::ZERO, DVec3::new(normal[0], normal[1], 0.0)))
        }) {
            Ok(data) => make_section(data),
            Err(error) => error_section(error),
        }
    }

    fn slice(&self, solid: &SolidShape, z: f64) -> SectionShape {
        let _guard = lock_occt();
        let solids = match solids_from(solid) {
            Ok(solids) => solids,
            Err(error) => return error_section(error),
        };
        let faces = match slice_faces(&solids, z) {
            Ok(faces) => faces,
            Err(error) => return error_section(error),
        };
        make_section(native_section_data(faces))
    }

    fn project(&self, solid: &SolidShape) -> SectionShape {
        let _guard = lock_occt();
        let solids = match solids_from(solid) {
            Ok(solids) => solids,
            Err(error) => return error_section(error),
        };
        let mut faces = Vec::with_capacity(solids.len());
        for solid in solids {
            match solid.project_face().map_err(cadrum_error) {
                Ok(face) => faces.push(face),
                Err(error) => return error_section(error),
            }
        }
        if faces.is_empty() {
            return error_section(KernelError::new("EMPTY_MODEL", "投影没有产生任何轮廓。"));
        }
        make_section(native_section_data(faces))
    }

    fn section_paths(&self, shape: &SectionShape) -> Result<Vec<Vec<[f64; 2]>>, KernelError> {
        let _guard = lock_occt();
        let data = section_data(shape)?;
        if data.native.is_some() {
            let faces = native_section_faces(&data)?;
            let tessellation = Tessellation {
                deflection_linear: 0.002,
                deflection_angular: 0.15,
                relative_linear: true,
            };
            let mut paths = Vec::new();
            for face in faces {
                for edge in face.iter_edge() {
                    let points = edge.approximation_segments(tessellation);
                    if points.len() >= 2 {
                        paths.push(points.into_iter().map(|p| [p.x, p.y]).collect());
                    }
                }
            }
            if paths.is_empty() {
                return Err(KernelError::new(
                    "EMPTY_MODEL",
                    "投影/截面没有可导出的二维边。",
                ));
            }
            return Ok(paths);
        }
        let paths = data.cross.to_polygons();
        if paths.is_empty() {
            return Err(KernelError::new(
                "EMPTY_MODEL",
                "截面/投影没有可导出的二维轮廓。",
            ));
        }
        Ok(paths)
    }

    fn view_paths(&self, solid: &SolidShape) -> Result<Vec<Vec<[f64; 2]>>, KernelError> {
        let _guard = lock_occt();
        let solids = solids_from(solid)?;
        let mut paths = Vec::new();
        for solid in solids {
            let flat = solid.hlr_paths().map_err(cadrum_error)?;
            let mut current = Vec::new();
            let mut index = 0;
            while index < flat.len() {
                if flat[index].is_nan() {
                    if current.len() >= 2 {
                        paths.push(std::mem::take(&mut current));
                    } else {
                        current.clear();
                    }
                    index += 1;
                    continue;
                }
                if index + 1 >= flat.len() {
                    break;
                }
                current.push([flat[index], flat[index + 1]]);
                index += 2;
            }
            if current.len() >= 2 {
                paths.push(current);
            }
        }
        if paths.is_empty() {
            return Err(KernelError::new(
                "EMPTY_MODEL",
                "可见轮廓没有可导出的二维边。",
            ));
        }
        Ok(paths)
    }

    fn fillet_solid(
        &self,
        shape: &SolidShape,
        r: f64,
        _seg: i32,
    ) -> Result<SolidShape, KernelError> {
        let _guard = lock_occt();
        let solids = solids_from(shape)?;
        solids
            .into_iter()
            .map(|solid| solid.fillet_edges(r, solid.iter_edge()))
            .collect::<Result<Vec<_>, _>>()
            .map(make_solids)
            .map_err(cadrum_error)
    }

    fn fillet_solid_selected(
        &self,
        shape: &SolidShape,
        r: f64,
        seg: i32,
        selection: &EdgeSelection,
    ) -> Result<SolidShape, KernelError> {
        if matches!(selection, EdgeSelection::All) {
            return self.fillet_solid(shape, r, seg);
        }
        let _guard = lock_occt();
        let solids = solids_from(shape)?;
        let mut out = Vec::new();
        let mut selected_any = false;
        for solid in solids {
            let ids = selected_edge_ids(&solid, selection)?;
            if ids.is_empty() {
                out.push(solid);
                continue;
            }
            selected_any = true;
            let edges: Vec<&Edge> = solid
                .iter_edge()
                .filter(|edge| ids.contains(&edge.id()))
                .collect();
            out.push(solid.fillet_edges(r, edges).map_err(cadrum_error)?);
        }
        if !selected_any {
            return Err(
                KernelError::new("SELECTION_EMPTY", "fillet 的边/面选择没有选中任何边。")
                    .with_hint("检查 :edge-axis / :face-normal / :edge-point / :face-point / :edge-id / :face-id / :edge-index / :face-index，或省略选择器对全部边操作。"),
            );
        }
        Ok(make_solids(out))
    }

    fn fillet_section(
        &self,
        shape: &SectionShape,
        r: f64,
        _seg: i32,
    ) -> Result<SectionShape, KernelError> {
        let _guard = lock_occt();
        let data = section_data(shape)?;
        let prisms = section_prisms(&data, SECTION_PRISM_HEIGHT)?;
        let solids = fillet_section_prisms(prisms, r)?;
        let faces = slice_faces(&solids, SECTION_PRISM_HEIGHT / 2.0)?;
        Ok(make_section(native_section_data(faces)))
    }

    fn chamfer_solid(
        &self,
        shape: &SolidShape,
        c: f64,
        _seg: i32,
    ) -> Result<SolidShape, KernelError> {
        let _guard = lock_occt();
        let solids = solids_from(shape)?;
        solids
            .into_iter()
            .map(|solid| solid.chamfer_edges(c, solid.iter_edge()))
            .collect::<Result<Vec<_>, _>>()
            .map(make_solids)
            .map_err(cadrum_error)
    }

    fn chamfer_solid_selected(
        &self,
        shape: &SolidShape,
        c: f64,
        seg: i32,
        selection: &EdgeSelection,
    ) -> Result<SolidShape, KernelError> {
        if matches!(selection, EdgeSelection::All) {
            return self.chamfer_solid(shape, c, seg);
        }
        let _guard = lock_occt();
        let solids = solids_from(shape)?;
        let mut out = Vec::new();
        let mut selected_any = false;
        for solid in solids {
            let ids = selected_edge_ids(&solid, selection)?;
            if ids.is_empty() {
                out.push(solid);
                continue;
            }
            selected_any = true;
            let edges: Vec<&Edge> = solid
                .iter_edge()
                .filter(|edge| ids.contains(&edge.id()))
                .collect();
            out.push(solid.chamfer_edges(c, edges).map_err(cadrum_error)?);
        }
        if !selected_any {
            return Err(
                KernelError::new("SELECTION_EMPTY", "chamfer 的边/面选择没有选中任何边。")
                    .with_hint("检查 :edge-axis / :face-normal / :edge-point / :face-point / :edge-id / :face-id / :edge-index / :face-index，或省略选择器对全部边操作。"),
            );
        }
        Ok(make_solids(out))
    }

    fn chamfer_section(
        &self,
        shape: &SectionShape,
        c: f64,
        _seg: i32,
    ) -> Result<SectionShape, KernelError> {
        let _guard = lock_occt();
        let data = section_data(shape)?;
        let prisms = section_prisms(&data, SECTION_PRISM_HEIGHT)?;
        let solids = chamfer_section_prisms(prisms, c)?;
        let faces = slice_faces(&solids, SECTION_PRISM_HEIGHT / 2.0)?;
        Ok(make_section(native_section_data(faces)))
    }

    fn shell_solid(
        &self,
        shape: &SolidShape,
        t: f64,
        _seg: i32,
    ) -> Result<SolidShape, KernelError> {
        let _guard = lock_occt();
        let solids = solids_from(shape)?;
        solids
            .into_iter()
            .map(|solid| solid.shell(-t, std::iter::empty::<&Face>()))
            .collect::<Result<Vec<_>, _>>()
            .map(make_solids)
            .map_err(cadrum_error)
    }

    fn offset_section(
        &self,
        shape: &SectionShape,
        d: f64,
        join: JoinKind,
        miter: f64,
        seg: i32,
    ) -> Result<SectionShape, KernelError> {
        let _guard = lock_occt();
        let data = section_data(shape)?;
        if d == 0.0 {
            let faces = native_section_faces(&data)?;
            return Ok(make_section(native_section_data(faces)));
        }
        match join {
            JoinKind::Round | JoinKind::Miter => {
                let join_code = match join {
                    JoinKind::Round => 0,
                    JoinKind::Miter => 2,
                    _ => unreachable!(),
                };
                let faces = native_section_faces(&data)?;
                let mut result = Vec::with_capacity(faces.len());
                for face in &faces {
                    result.push(face.offset(d, join_code).map_err(cadrum_error)?);
                }
                Ok(make_section(native_section_data(result)))
            }
            JoinKind::Bevel | JoinKind::Square => {
                if data.native.is_some() {
                    return Err(KernelError::new(
                        "KERNEL_UNSUPPORTED",
                        "OCCT 原生截面暂不支持 bevel/square offset。",
                    )
                    .with_hint("使用 join \"round\" 或 \"miter\"，或先切换到 Manifold 内核。"));
                }
                let join = match join {
                    JoinKind::Round => ManifoldJoin::Round,
                    JoinKind::Miter => ManifoldJoin::Miter,
                    JoinKind::Bevel => ManifoldJoin::Bevel,
                    JoinKind::Square => ManifoldJoin::Square,
                };
                Ok(make_section(SectionData {
                    cross: data.cross.offset(d, join, miter, seg),
                    exact: None,
                    native: None,
                }))
            }
        }
    }

    fn status(&self, solid: &SolidShape) -> Result<(), KernelError> {
        if let Some(error) = solid_error(solid) {
            return Err(error);
        }
        Ok(())
    }

    fn is_empty_solid(&self, solid: &SolidShape) -> bool {
        if let Some(_error) = solid_error(solid) {
            return true;
        }
        let _guard = lock_occt();
        solids_from(solid)
            .map(|solids| solids.iter().map(|s| s.volume()).sum::<f64>() <= 1e-12)
            .unwrap_or(true)
    }

    fn solid_volume(&self, solid: &SolidShape) -> f64 {
        let _guard = lock_occt();
        solids_from(solid)
            .map(|solids| solids.iter().map(|s| s.volume()).sum())
            .unwrap_or(0.0)
    }

    fn solid_surface_area(&self, solid: &SolidShape) -> f64 {
        let _guard = lock_occt();
        solids_from(solid)
            .map(|solids| solids.iter().map(|s| s.area()).sum())
            .unwrap_or(0.0)
    }

    fn solid_bounding_box(&self, solid: &SolidShape) -> Option<([f64; 3], [f64; 3])> {
        let _guard = lock_occt();
        let solids = solids_from(solid).ok()?;
        let mut bounds: Option<([f64; 3], [f64; 3])> = None;
        for solid in &solids {
            let [min, max] = solid.bounding_box();
            let min = [min.x, min.y, min.z];
            let max = [max.x, max.y, max.z];
            bounds = Some(match bounds {
                None => (min, max),
                Some((bmin, bmax)) => (
                    [
                        bmin[0].min(min[0]),
                        bmin[1].min(min[1]),
                        bmin[2].min(min[2]),
                    ],
                    [
                        bmax[0].max(max[0]),
                        bmax[1].max(max[1]),
                        bmax[2].max(max[2]),
                    ],
                ),
            });
        }
        bounds
    }

    fn edge_ids(&self, solid: &SolidShape) -> Result<Vec<u64>, KernelError> {
        let _guard = lock_occt();
        let solids = solids_from(solid)?;
        let mut ids = Vec::new();
        for solid in &solids {
            for edge in solid.iter_edge() {
                ids.push(edge.id());
            }
        }
        Ok(ids)
    }

    fn face_ids(&self, solid: &SolidShape) -> Result<Vec<u64>, KernelError> {
        let _guard = lock_occt();
        let solids = solids_from(solid)?;
        let mut ids = Vec::new();
        for solid in &solids {
            for face in solid.iter_face() {
                ids.push(face.id());
            }
        }
        Ok(ids)
    }

    fn solid_genus(&self, solid: &SolidShape) -> i32 {
        let _guard = lock_occt();
        solids_from(solid)
            .map(|solids| {
                solids
                    .iter()
                    .map(|solid| {
                        Solid::mesh([solid], Tessellation::default())
                            .map(|mesh| mesh_genus_from_cadrum(&mesh))
                            .unwrap_or(0)
                    })
                    .sum()
            })
            .unwrap_or(0)
    }

    fn solid_decompose_count(&self, solid: &SolidShape) -> usize {
        if solid_error(solid).is_some() {
            0
        } else {
            solids_from(solid).map(|solids| solids.len()).unwrap_or(0)
        }
    }

    fn solid_mesh(&self, solid: &SolidShape) -> Mesh {
        let _guard = lock_occt();
        let Ok(solids) = solids_from(solid) else {
            return empty_mesh();
        };
        let Ok(mesh) = Solid::mesh(&solids, Tessellation::default()) else {
            return empty_mesh();
        };
        cadrum_mesh_to_mesh(&mesh)
    }

    fn supports_step(&self) -> bool {
        true
    }

    fn import_step(&self, bytes: &[u8]) -> Result<Vec<SolidShape>, KernelError> {
        let _guard = lock_occt();
        let mut cursor = std::io::Cursor::new(bytes);
        let solids = Solid::read_step(&mut cursor, Step::default()).map_err(cadrum_error)?;
        Ok(solids.into_iter().map(make_solid).collect())
    }

    fn export_step(&self, solids: &[&SolidShape]) -> Result<Vec<u8>, KernelError> {
        let _guard = lock_occt();
        let values: Vec<Solid> = solids
            .iter()
            .map(|shape| solids_from(shape))
            .collect::<Result<Vec<Vec<Solid>>, KernelError>>()?
            .into_iter()
            .flatten()
            .collect();
        if values.is_empty() {
            return Err(KernelError::new("NO_MODEL", "没有可导出的实体。"));
        }
        let mut bytes = Vec::new();
        Solid::write_step(&values, &mut bytes, Step::default()).map_err(cadrum_error)?;
        Ok(bytes)
    }
}

/* -------------------------------- metrics -------------------------------- */

fn empty_mesh() -> Mesh {
    Mesh {
        positions: Vec::new(),
        normals: None,
        indices: Vec::new(),
    }
}

fn cadrum_mesh_to_mesh(mesh: &cadrum::Mesh) -> Mesh {
    let positions = mesh.vertices.iter().flat_map(|v| [v.x, v.y, v.z]).collect();
    let normals = if mesh.normals.len() == mesh.vertices.len() {
        Some(mesh.normals.iter().flat_map(|n| [n.x, n.y, n.z]).collect())
    } else {
        None
    };
    Mesh {
        positions,
        normals,
        indices: mesh.indices.iter().map(|i| *i as u32).collect(),
    }
}

fn mesh_genus_from_cadrum(mesh: &cadrum::Mesh) -> i32 {
    mesh_genus(&cadrum_mesh_to_mesh(mesh))
}

/// Compute genus from a welded triangle mesh. For a closed oriented surface,
/// χ = V - E + F = 2C - 2g. Our kernel currently represents one connected solid.
fn mesh_genus(mesh: &Mesh) -> i32 {
    let vertex_count = mesh.positions.len() / 3;
    if vertex_count == 0 || mesh.indices.len() < 3 {
        return 0;
    }
    let mut remap = vec![0u32; vertex_count];
    let mut welded: HashMap<(i64, i64, i64), u32> = HashMap::new();
    let mut next = 0u32;
    for i in 0..vertex_count {
        let [x, y, z] = [
            mesh.positions[i * 3],
            mesh.positions[i * 3 + 1],
            mesh.positions[i * 3 + 2],
        ];
        let key = (
            (x * 1e6).round() as i64,
            (y * 1e6).round() as i64,
            (z * 1e6).round() as i64,
        );
        let id = *welded.entry(key).or_insert_with(|| {
            let id = next;
            next += 1;
            id
        });
        remap[i] = id;
    }
    let mut edges: HashMap<(u32, u32), ()> = HashMap::new();
    let mut triangles = 0i64;
    for tri in mesh.indices.chunks_exact(3) {
        let a = remap[tri[0] as usize];
        let b = remap[tri[1] as usize];
        let c = remap[tri[2] as usize];
        if a == b || b == c || c == a {
            continue;
        }
        triangles += 1;
        for (x, y) in [(a, b), (b, c), (c, a)] {
            let key = if x < y { (x, y) } else { (y, x) };
            edges.insert(key, ());
        }
    }
    let chi = next as i64 - edges.len() as i64 + triangles;
    let genus = (2 - chi) / 2;
    genus.max(0) as i32
}
