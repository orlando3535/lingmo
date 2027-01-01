//! Pluggable geometry-kernel ABI.
//!
//! The language/runtime never calls `manifold3d` directly. Builtins and the
//! model pipeline talk to a [`Kernel`] using opaque [`SolidShape`] and
//! [`SectionShape`] handles. `ManifoldKernel` is the mesh backend; the OCCT
//! backend lives in `occt.rs` and returns its own handle types inside the same
//! wrappers. Custom kernels implement the same high-level operations.

use std::any::Any;
use std::sync::Arc;

use manifold3d::{CrossSection, JoinType, Manifold, OpType};

use crate::error::LingError;

/// A structured error returned by a geometry backend.
#[derive(Clone, Debug)]
pub struct KernelError {
    pub code: &'static str,
    pub message: String,
    pub hint: Option<String>,
}

impl KernelError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            hint: None,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl From<KernelError> for LingError {
    fn from(error: KernelError) -> Self {
        let mut out = LingError::new(error.code, error.message);
        if let Some(hint) = error.hint {
            out = out.with_hint(hint);
        }
        out
    }
}

/// A backend-neutral solid handle. The concrete object is owned by the kernel
/// that created it.
#[derive(Clone)]
pub struct SolidShape(Arc<dyn Any + Send + Sync>);

impl SolidShape {
    pub fn new<T: Any + Send + Sync>(value: T) -> Self {
        Self(Arc::new(value))
    }

    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref::<T>()
    }
}

impl std::fmt::Debug for SolidShape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<solid>")
    }
}

/// A backend-neutral 2D section handle.
#[derive(Clone)]
pub struct SectionShape(Arc<dyn Any + Send + Sync>);

impl SectionShape {
    pub fn new<T: Any + Send + Sync>(value: T) -> Self {
        Self(Arc::new(value))
    }

    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        self.0.downcast_ref::<T>()
    }
}

impl std::fmt::Debug for SectionShape {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("<section>")
    }
}

/// Render/export triangle mesh.
#[derive(Clone, Debug)]
pub struct Mesh {
    pub positions: Vec<f64>,
    pub normals: Option<Vec<f64>>,
    pub indices: Vec<u32>,
    /// Optional per-vertex render colors (one RGB triple per vertex).
    pub colors: Option<Vec<[u8; 3]>>,
    /// Per-vertex material palette index; 0 means the caller's default material.
    pub materials: Option<Vec<u16>>,
    /// Material preset names referenced by `materials` (index 1 maps to entry 0).
    pub material_palette: Vec<String>,
}

impl Mesh {
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    pub fn vertex_count(&self) -> usize {
        self.positions.len() / 3
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinKind {
    Round,
    Miter,
    Bevel,
    Square,
}

/// Orientation policy for a swept profile along a path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SweepFrame {
    Fixed,
    Torsion,
    Up([f64; 3]),
}

/// Subset of a solid's edges used by a feature operation.
///
/// `EdgesParallel` keeps edges whose direction is parallel to a vector.
/// `FacesNormal` keeps edges of faces whose plane normal (or analytic surface
/// axis) points in the given direction. `EdgesNear` and `FacesNear` pick the
/// closest edge/face to a world-space point. `EdgesById`/`FacesById` use
/// OCCT TShape handles from `edge-ids`/`face-ids`; `EdgesByIndex`/`FacesByIndex`
/// use deterministic iteration order. Only kernels with B-rep topology can
/// implement the non-`All` variants.
#[derive(Clone, Debug)]
pub enum EdgeSelection {
    All,
    EdgesParallel([f64; 3]),
    FacesNormal([f64; 3]),
    EdgesNear([f64; 3]),
    FacesNear([f64; 3]),
    EdgesById(Vec<u64>),
    FacesById(Vec<u64>),
    EdgesByIndex(Vec<usize>),
    FacesByIndex(Vec<usize>),
}

impl JoinKind {
    fn to_manifold(self) -> JoinType {
        match self {
            JoinKind::Round => JoinType::Round,
            JoinKind::Miter => JoinType::Miter,
            JoinKind::Bevel => JoinType::Bevel,
            JoinKind::Square => JoinType::Square,
        }
    }
}

/// High-level geometry operations required by the Ling runtime.
///
/// Every method is backend-agnostic: inputs and outputs are opaque handles.
/// This is the ABI a B-rep/OCCT backend must implement.
pub trait Kernel: Send + Sync {
    fn name(&self) -> &'static str;
    fn version(&self) -> String;

    fn cube_solid(&self, size: [f64; 3], center: bool) -> SolidShape;
    fn square_section(&self, size: [f64; 2], center: bool) -> SectionShape;
    fn cylinder_solid(&self, h: f64, r: f64, r2: f64, seg: i32, center: bool) -> SolidShape;
    fn sphere_solid(&self, r: f64, seg: i32) -> SolidShape;
    fn torus_solid(&self, r: f64, r2: f64, seg: i32) -> SolidShape;
    fn circle_section(&self, r: f64, seg: i32) -> SectionShape;
    fn poly_section(&self, contours: &[Vec<[f64; 2]>]) -> SectionShape;

    fn extrude(
        &self,
        section: &SectionShape,
        h: f64,
        center: bool,
        div: i32,
        twist: f64,
        sx: f64,
        sy: f64,
    ) -> SolidShape;
    fn revolve(&self, section: &SectionShape, seg: i32, angle: f64) -> SolidShape;

    /// Loft through the given sections placed at explicit Z heights.
    fn loft_sections(
        &self,
        sections: &[&SectionShape],
        heights: &[f64],
        ruled: bool,
    ) -> Result<SolidShape, KernelError> {
        let _ = (sections, heights, ruled);
        Err(
            KernelError::new("KERNEL_UNSUPPORTED", "当前内核不支持 loft。")
                .with_hint("使用 OCCT 内核进行多截面放样。"),
        )
    }

    /// Sweep a single-loop section along a 3D polyline path.
    fn sweep_section(
        &self,
        section: &SectionShape,
        path: &[[f64; 3]],
        frame: SweepFrame,
    ) -> Result<SolidShape, KernelError> {
        let _ = (section, path, frame);
        Err(
            KernelError::new("KERNEL_UNSUPPORTED", "当前内核不支持 sweep。")
                .with_hint("使用 OCCT 内核进行路径扫掠。"),
        )
    }

    /// Sweep a single-loop section along a helix with given radius, pitch and height.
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
        let _ = (section, radius, pitch, height, axis, start, x_ref);
        Err(
            KernelError::new("KERNEL_UNSUPPORTED", "当前内核不支持 helical sweep。")
                .with_hint("使用 OCCT 内核进行螺旋扫掠。"),
        )
    }

    fn union_solids(&self, shapes: &[&SolidShape]) -> SolidShape;
    fn subtract_solids(&self, shapes: &[&SolidShape]) -> SolidShape;
    fn intersect_solids(&self, shapes: &[&SolidShape]) -> SolidShape;
    fn union_sections(&self, shapes: &[&SectionShape]) -> SectionShape;
    fn subtract_sections(&self, shapes: &[&SectionShape]) -> SectionShape;
    fn intersect_sections(&self, shapes: &[&SectionShape]) -> SectionShape;
    fn hull_solids(&self, shapes: &[&SolidShape]) -> SolidShape;
    fn hull_sections(&self, shapes: &[&SectionShape]) -> SectionShape;

    fn translate_solid(&self, shape: &SolidShape, v: [f64; 3]) -> SolidShape;
    fn rotate_solid(&self, shape: &SolidShape, angles: [f64; 3]) -> SolidShape;
    fn scale_solid(&self, shape: &SolidShape, v: [f64; 3]) -> SolidShape;
    fn mirror_solid(&self, shape: &SolidShape, normal: [f64; 3]) -> SolidShape;
    fn translate_section(&self, shape: &SectionShape, v: [f64; 2]) -> SectionShape;
    fn rotate_section(&self, shape: &SectionShape, angle: f64) -> SectionShape;
    fn scale_section(&self, shape: &SectionShape, v: [f64; 2]) -> SectionShape;
    fn mirror_section(&self, shape: &SectionShape, normal: [f64; 2]) -> SectionShape;

    fn slice(&self, solid: &SolidShape, z: f64) -> SectionShape;
    fn project(&self, solid: &SolidShape) -> SectionShape;

    /// Export a section/projection as 2D polylines (curves discretized).
    fn section_paths(&self, shape: &SectionShape) -> Result<Vec<Vec<[f64; 2]>>, KernelError> {
        let _ = shape;
        Err(
            KernelError::new("KERNEL_UNSUPPORTED", "当前内核不支持导出二维轮廓路径。")
                .with_hint("使用 OCCT 或 Manifold 内核导出工程图 SVG。"),
        )
    }

    /// Export the visible HLR view of a solid as 2D polylines. Paths may be
    /// open; callers must not assume closed silhouettes (unlike `project`).
    fn view_paths(&self, solid: &SolidShape) -> Result<Vec<Vec<[f64; 2]>>, KernelError> {
        let _ = solid;
        Err(
            KernelError::new("KERNEL_UNSUPPORTED", "当前内核不支持导出可见轮廓路径。")
                .with_hint("使用 OCCT 或 Manifold 内核导出工程图 SVG。"),
        )
    }

    /// Export hidden HLR lines for a solid view. Backends without hidden-line
    /// extraction return an empty list.
    fn hidden_view_paths(&self, solid: &SolidShape) -> Result<Vec<Vec<[f64; 2]>>, KernelError> {
        let _ = solid;
        Ok(Vec::new())
    }

    fn fillet_solid(&self, shape: &SolidShape, r: f64, seg: i32)
        -> Result<SolidShape, KernelError>;

    /// Fillet a selected subset of edges.
    fn fillet_solid_selected(
        &self,
        shape: &SolidShape,
        r: f64,
        seg: i32,
        selection: &EdgeSelection,
    ) -> Result<SolidShape, KernelError> {
        match selection {
            EdgeSelection::All => self.fillet_solid(shape, r, seg),
            _ => Err(
                KernelError::new("KERNEL_UNSUPPORTED", "当前内核不支持按边/面选择 fillet。")
                    .with_hint("使用 OCCT B-rep 内核，或省略 :edge-axis/:face-normal。"),
            ),
        }
    }

    fn fillet_section(
        &self,
        shape: &SectionShape,
        r: f64,
        seg: i32,
    ) -> Result<SectionShape, KernelError>;
    fn chamfer_solid(
        &self,
        shape: &SolidShape,
        c: f64,
        seg: i32,
    ) -> Result<SolidShape, KernelError>;

    /// Chamfer a selected subset of edges.
    fn chamfer_solid_selected(
        &self,
        shape: &SolidShape,
        c: f64,
        seg: i32,
        selection: &EdgeSelection,
    ) -> Result<SolidShape, KernelError> {
        match selection {
            EdgeSelection::All => self.chamfer_solid(shape, c, seg),
            _ => Err(
                KernelError::new("KERNEL_UNSUPPORTED", "当前内核不支持按边/面选择 chamfer。")
                    .with_hint("使用 OCCT B-rep 内核，或省略 :edge-axis/:face-normal。"),
            ),
        }
    }

    fn chamfer_section(
        &self,
        shape: &SectionShape,
        c: f64,
        seg: i32,
    ) -> Result<SectionShape, KernelError>;
    fn shell_solid(&self, shape: &SolidShape, t: f64, seg: i32) -> Result<SolidShape, KernelError>;
    fn offset_section(
        &self,
        shape: &SectionShape,
        d: f64,
        join: JoinKind,
        miter: f64,
        seg: i32,
    ) -> Result<SectionShape, KernelError>;

    fn status(&self, solid: &SolidShape) -> Result<(), KernelError>;
    fn is_empty_solid(&self, solid: &SolidShape) -> bool;
    fn solid_volume(&self, solid: &SolidShape) -> f64;
    fn solid_surface_area(&self, solid: &SolidShape) -> f64;
    fn solid_bounding_box(&self, solid: &SolidShape) -> Option<([f64; 3], [f64; 3])>;
    fn solid_genus(&self, solid: &SolidShape) -> i32;
    fn solid_decompose_count(&self, solid: &SolidShape) -> usize;
    fn solid_mesh(&self, solid: &SolidShape) -> Mesh;

    /// Stable-in-this-build B-rep edge handles, in iteration order.
    fn edge_ids(&self, solid: &SolidShape) -> Result<Vec<u64>, KernelError> {
        let _ = solid;
        Err(
            KernelError::new("KERNEL_UNSUPPORTED", "当前内核不暴露边 ID。")
                .with_hint("使用 OCCT 内核进行按边 ID 的拓扑选择。"),
        )
    }

    /// Stable-in-this-build B-rep face handles, in iteration order.
    fn face_ids(&self, solid: &SolidShape) -> Result<Vec<u64>, KernelError> {
        let _ = solid;
        Err(
            KernelError::new("KERNEL_UNSUPPORTED", "当前内核不暴露面 ID。")
                .with_hint("使用 OCCT 内核进行按面 ID 的拓扑选择。"),
        )
    }

    /// STEP export is optional; B-rep kernels override these.
    fn supports_step(&self) -> bool {
        false
    }

    /// Read all solids from a STEP payload.
    fn import_step(&self, _bytes: &[u8]) -> Result<Vec<SolidShape>, KernelError> {
        Err(
            KernelError::new("STEP_UNSUPPORTED", "当前几何内核不支持 STEP 导入。")
                .with_hint("请使用 OCCT/B-rep 内核（LINGMO_KERNEL=occt 或 --kernel occt）。"),
        )
    }

    /// Write the given solids as a STEP payload.
    fn export_step(&self, _solids: &[&SolidShape]) -> Result<Vec<u8>, KernelError> {
        Err(
            KernelError::new("STEP_UNSUPPORTED", "当前几何内核不支持 STEP 导出。")
                .with_hint("请使用 OCCT/B-rep 内核（LINGMO_KERNEL=occt 或 --kernel occt）。"),
        )
    }
}

/// The Manifold mesh-CSG implementation of [`Kernel`].
#[derive(Clone, Copy, Debug, Default)]
pub struct ManifoldKernel;

impl ManifoldKernel {
    fn solid<'a>(&self, shape: &'a SolidShape) -> &'a Manifold {
        shape
            .downcast_ref::<Manifold>()
            .expect("ManifoldKernel received a non-Manifold solid handle")
    }

    fn section<'a>(&self, shape: &'a SectionShape) -> &'a CrossSection {
        shape
            .downcast_ref::<CrossSection>()
            .expect("ManifoldKernel received a non-Manifold section handle")
    }
}

impl Kernel for ManifoldKernel {
    fn name(&self) -> &'static str {
        "manifold"
    }

    fn version(&self) -> String {
        let version = manifold3d::manifold_version();
        format!("manifold3d {}.{}.{}", version[0], version[1], version[2])
    }

    fn cube_solid(&self, size: [f64; 3], center: bool) -> SolidShape {
        SolidShape::new(Manifold::cube(size[0], size[1], size[2], center))
    }

    fn square_section(&self, size: [f64; 2], center: bool) -> SectionShape {
        SectionShape::new(CrossSection::square(size[0], size[1], center))
    }

    fn cylinder_solid(&self, h: f64, r: f64, r2: f64, seg: i32, center: bool) -> SolidShape {
        SolidShape::new(Manifold::cylinder(h, r, r2, seg, center))
    }

    fn sphere_solid(&self, r: f64, seg: i32) -> SolidShape {
        SolidShape::new(Manifold::sphere(r, seg))
    }

    fn torus_solid(&self, r: f64, r2: f64, seg: i32) -> SolidShape {
        let profile = CrossSection::circle(r2, seg).translate(r, 0.0);
        SolidShape::new(Manifold::revolve(&profile, seg, 360.0))
    }

    fn circle_section(&self, r: f64, seg: i32) -> SectionShape {
        SectionShape::new(CrossSection::circle(r, seg))
    }

    fn poly_section(&self, contours: &[Vec<[f64; 2]>]) -> SectionShape {
        SectionShape::new(CrossSection::from_polygons(contours))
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
        let mut solid =
            Manifold::extrude_with_options(self.section(section), h, div, twist, sx, sy);
        if center {
            solid = solid.translate(0.0, 0.0, -h / 2.0);
        }
        SolidShape::new(solid)
    }

    fn revolve(&self, section: &SectionShape, seg: i32, angle: f64) -> SolidShape {
        SolidShape::new(Manifold::revolve(self.section(section), seg, angle))
    }

    fn union_solids(&self, shapes: &[&SolidShape]) -> SolidShape {
        if shapes.len() == 1 {
            return shapes[0].clone();
        }
        let values: Vec<Manifold> = shapes.iter().map(|s| self.solid(s).clone()).collect();
        SolidShape::new(Manifold::batch_union(&values))
    }

    fn subtract_solids(&self, shapes: &[&SolidShape]) -> SolidShape {
        let values: Vec<Manifold> = shapes.iter().map(|s| self.solid(s).clone()).collect();
        SolidShape::new(Manifold::batch_difference(&values))
    }

    fn intersect_solids(&self, shapes: &[&SolidShape]) -> SolidShape {
        let values: Vec<Manifold> = shapes.iter().map(|s| self.solid(s).clone()).collect();
        SolidShape::new(Manifold::batch_boolean(&values, OpType::Intersect))
    }

    fn union_sections(&self, shapes: &[&SectionShape]) -> SectionShape {
        if shapes.len() == 1 {
            return shapes[0].clone();
        }
        let values: Vec<CrossSection> = shapes.iter().map(|s| self.section(s).clone()).collect();
        SectionShape::new(CrossSection::batch_union(&values))
    }

    fn subtract_sections(&self, shapes: &[&SectionShape]) -> SectionShape {
        let values: Vec<CrossSection> = shapes.iter().map(|s| self.section(s).clone()).collect();
        SectionShape::new(CrossSection::batch_boolean(&values, OpType::Subtract))
    }

    fn intersect_sections(&self, shapes: &[&SectionShape]) -> SectionShape {
        let values: Vec<CrossSection> = shapes.iter().map(|s| self.section(s).clone()).collect();
        SectionShape::new(CrossSection::batch_boolean(&values, OpType::Intersect))
    }

    fn hull_solids(&self, shapes: &[&SolidShape]) -> SolidShape {
        let values: Vec<Manifold> = shapes.iter().map(|s| self.solid(s).clone()).collect();
        SolidShape::new(Manifold::batch_hull(&values))
    }

    fn hull_sections(&self, shapes: &[&SectionShape]) -> SectionShape {
        let values: Vec<CrossSection> = shapes.iter().map(|s| self.section(s).clone()).collect();
        SectionShape::new(CrossSection::batch_hull(&values))
    }

    fn translate_solid(&self, shape: &SolidShape, v: [f64; 3]) -> SolidShape {
        SolidShape::new(self.solid(shape).translate(v[0], v[1], v[2]))
    }

    fn rotate_solid(&self, shape: &SolidShape, angles: [f64; 3]) -> SolidShape {
        SolidShape::new(self.solid(shape).rotate(angles[0], angles[1], angles[2]))
    }

    fn scale_solid(&self, shape: &SolidShape, v: [f64; 3]) -> SolidShape {
        SolidShape::new(self.solid(shape).scale(v[0], v[1], v[2]))
    }

    fn mirror_solid(&self, shape: &SolidShape, normal: [f64; 3]) -> SolidShape {
        SolidShape::new(self.solid(shape).mirror(normal))
    }

    fn translate_section(&self, shape: &SectionShape, v: [f64; 2]) -> SectionShape {
        SectionShape::new(self.section(shape).translate(v[0], v[1]))
    }

    fn rotate_section(&self, shape: &SectionShape, angle: f64) -> SectionShape {
        SectionShape::new(self.section(shape).rotate(angle))
    }

    fn scale_section(&self, shape: &SectionShape, v: [f64; 2]) -> SectionShape {
        SectionShape::new(self.section(shape).scale(v[0], v[1]))
    }

    fn mirror_section(&self, shape: &SectionShape, normal: [f64; 2]) -> SectionShape {
        SectionShape::new(self.section(shape).mirror(normal[0], normal[1]))
    }

    fn slice(&self, solid: &SolidShape, z: f64) -> SectionShape {
        SectionShape::new(self.solid(solid).slice_to_cross_section(z))
    }

    fn project(&self, solid: &SolidShape) -> SectionShape {
        let polygons = self.solid(solid).project();
        SectionShape::new(CrossSection::from_polygons(&polygons))
    }

    fn section_paths(&self, shape: &SectionShape) -> Result<Vec<Vec<[f64; 2]>>, KernelError> {
        let paths = self.section(shape).to_polygons();
        if paths.is_empty() {
            return Err(KernelError::new(
                "EMPTY_MODEL",
                "截面/投影没有可导出的二维轮廓。",
            ));
        }
        Ok(paths)
    }

    fn view_paths(&self, solid: &SolidShape) -> Result<Vec<Vec<[f64; 2]>>, KernelError> {
        let section = self.project(solid);
        self.section_paths(&section)
    }

    fn fillet_solid(
        &self,
        shape: &SolidShape,
        r: f64,
        seg: i32,
    ) -> Result<SolidShape, KernelError> {
        let solid = self.solid(shape);
        let sphere = Manifold::sphere(r, seg);
        let eroded = solid.minkowski_difference(&sphere);
        if eroded.is_empty() {
            return Err(KernelError::new(
                "VALUE_RANGE",
                format!("fillet 的半径 {r} 太大，实体被完全腐蚀掉了。"),
            )
            .with_hint("减小 :r，或先对更简单的毛坯倒圆后再做布尔运算。"));
        }
        Ok(SolidShape::new(eroded.minkowski_sum(&sphere)))
    }

    fn fillet_section(
        &self,
        shape: &SectionShape,
        r: f64,
        seg: i32,
    ) -> Result<SectionShape, KernelError> {
        let result = self
            .section(shape)
            .offset(-r, JoinType::Round, 2.0, seg)
            .offset(r, JoinType::Round, 2.0, seg);
        Ok(SectionShape::new(result))
    }

    fn chamfer_solid(
        &self,
        shape: &SolidShape,
        c: f64,
        _seg: i32,
    ) -> Result<SolidShape, KernelError> {
        let solid = self.solid(shape);
        let octa = Manifold::hull_pts(&[
            [c, 0.0, 0.0],
            [-c, 0.0, 0.0],
            [0.0, c, 0.0],
            [0.0, -c, 0.0],
            [0.0, 0.0, c],
            [0.0, 0.0, -c],
        ]);
        let eroded = solid.minkowski_difference(&octa);
        if eroded.is_empty() {
            return Err(KernelError::new(
                "VALUE_RANGE",
                format!("chamfer 的尺寸 {c} 太大，实体被完全腐蚀掉了。"),
            )
            .with_hint("减小 :c。"));
        }
        Ok(SolidShape::new(eroded.minkowski_sum(&octa)))
    }

    fn chamfer_section(
        &self,
        shape: &SectionShape,
        c: f64,
        seg: i32,
    ) -> Result<SectionShape, KernelError> {
        let result = self
            .section(shape)
            .offset(-c, JoinType::Bevel, 2.0, seg)
            .offset(c, JoinType::Bevel, 2.0, seg);
        Ok(SectionShape::new(result))
    }

    fn shell_solid(&self, shape: &SolidShape, t: f64, seg: i32) -> Result<SolidShape, KernelError> {
        let solid = self.solid(shape);
        let inner = solid.minkowski_difference(&Manifold::sphere(t, seg));
        if inner.is_empty() {
            return Err(KernelError::new(
                "VALUE_RANGE",
                format!("shell 的壁厚 {t} 太大，内部空腔消失。"),
            )
            .with_hint("减小 :t。"));
        }
        Ok(SolidShape::new(solid.difference(&inner)))
    }

    fn offset_section(
        &self,
        shape: &SectionShape,
        d: f64,
        join: JoinKind,
        miter: f64,
        seg: i32,
    ) -> Result<SectionShape, KernelError> {
        Ok(SectionShape::new(self.section(shape).offset(
            d,
            join.to_manifold(),
            miter,
            seg,
        )))
    }

    fn status(&self, solid: &SolidShape) -> Result<(), KernelError> {
        match self.solid(solid).status() {
            Ok(()) => Ok(()),
            Err(err) => Err(
                KernelError::new("GEOMETRY_ERROR", format!("几何内核报告错误：{err}"))
                    .with_hint("请检查最近的构造、布尔运算或尺寸参数。"),
            ),
        }
    }

    fn is_empty_solid(&self, solid: &SolidShape) -> bool {
        self.solid(solid).is_empty()
    }

    fn solid_volume(&self, solid: &SolidShape) -> f64 {
        self.solid(solid).volume()
    }

    fn solid_surface_area(&self, solid: &SolidShape) -> f64 {
        self.solid(solid).surface_area()
    }

    fn solid_bounding_box(&self, solid: &SolidShape) -> Option<([f64; 3], [f64; 3])> {
        self.solid(solid).bounding_box().map(|bb| {
            let min = bb.min();
            let max = bb.max();
            ([min[0], min[1], min[2]], [max[0], max[1], max[2]])
        })
    }

    fn solid_genus(&self, solid: &SolidShape) -> i32 {
        self.solid(solid).genus()
    }

    fn solid_decompose_count(&self, solid: &SolidShape) -> usize {
        self.solid(solid).decompose().len()
    }

    fn solid_mesh(&self, solid: &SolidShape) -> Mesh {
        let normals_shape = self.solid(solid).calculate_normals(30.0);
        let (props, n_props, tri_verts) = normals_shape.to_mesh_f64();
        if n_props < 3 {
            return Mesh {
                positions: Vec::new(),
                normals: None,
                indices: Vec::new(),
                colors: None,
                materials: None,
                material_palette: Vec::new(),
            };
        }
        let vertex_count = props.len() / n_props;
        let mut positions = Vec::with_capacity(vertex_count * 3);
        let mut normals = if n_props >= 6 {
            Some(Vec::with_capacity(vertex_count * 3))
        } else {
            None
        };
        for i in 0..vertex_count {
            let base = i * n_props;
            positions.push(props[base]);
            positions.push(props[base + 1]);
            positions.push(props[base + 2]);
            if let Some(normals) = &mut normals {
                normals.push(props[base + 3]);
                normals.push(props[base + 4]);
                normals.push(props[base + 5]);
            }
        }
        let indices: Vec<u32> = tri_verts.iter().map(|v| *v as u32).collect();
        Mesh {
            positions,
            normals,
            indices,
            colors: None,
            materials: None,
            material_palette: Vec::new(),
        }
    }
}

static DEFAULT_KERNEL: ManifoldKernel = ManifoldKernel;

pub fn default_kernel() -> &'static dyn Kernel {
    &DEFAULT_KERNEL
}
