use super::edge::{wires_from_edges, Edge};
use super::ffi;
use super::solid::Solid;
use crate::common::error::Error;
use crate::common::surface::{Surface, SurfaceKind};
use crate::traits::FaceStruct;
use glam::DVec3;
use std::sync::OnceLock;

/// A face topology shape.
///
/// `edges` is a lazy `OnceLock` cache populated on first `iter_edge` call,
/// matching the pattern used by `Solid`. Faces yielded from `Solid::iter_face`
/// are constructed fresh each time the parent solid's face cache is built, so
/// the OnceLock matches the lifetime of the enclosing `Vec<Face>`.
pub struct Face {
	pub(crate) inner: cxx::UniquePtr<ffi::TopoDS_Face>,
	edges: OnceLock<Vec<Edge>>,
}

impl Face {
	/// Create a Face wrapping a `TopoDS_Face`.
	pub(crate) fn new(inner: cxx::UniquePtr<ffi::TopoDS_Face>) -> Self {
		Face { inner, edges: OnceLock::new() }
	}

	/// Shallow copy sharing the same underlying OCCT face.
	pub fn shallow(&self) -> Face {
		Face::new(ffi::clone_face_handle(&self.inner))
	}

	/// Number of wires on the face (1 for a simple loop, >1 with holes).
	pub fn wire_count(&self) -> u32 {
		ffi::face_wire_count(&self.inner)
	}

	/// Offset a planar face's outer and inner wires. `join` is 0 = Arc,
	/// 1 = Tangent, 2 = Intersection, 3 = Bevel, 4 = Square.
	pub fn offset(&self, distance: f64, join: u32) -> Result<Face, Error> {
		let inner = ffi::face_offset(&self.inner, distance, join).map_err(|e| Error::Offset(e.what().into()))?;
		Ok(Face::new(inner))
	}

	/// Extrude this face into a solid (face may contain holes).
	pub fn extrude(&self, vector: DVec3) -> Result<Solid, Error> {
		let inner = ffi::extrude_face(&self.inner, vector.x, vector.y, vector.z)
			.map_err(|e| Error::Extrude(e.what().into()))?;
		Ok(Solid::new(inner, std::collections::HashMap::new(), Vec::new()))
	}

	/// Revolve this face into a solid around an axis.
	pub fn revolve(&self, axis_origin: DVec3, axis_dir: DVec3, angle: f64) -> Result<Solid, Error> {
		let inner = ffi::revolve_face(
			&self.inner,
			axis_origin.x, axis_origin.y, axis_origin.z,
			axis_dir.x, axis_dir.y, axis_dir.z,
			angle,
		)
		.map_err(|e| Error::Revolve(e.what().into()))?;
		Ok(Solid::new(inner, std::collections::HashMap::new(), Vec::new()))
	}
}

impl std::fmt::Debug for Face {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "Face({})", self.id())
	}
}

impl FaceStruct for Face {
	type Edge = Edge;

	fn face<'a>(surface: &Surface, profile: impl IntoIterator<Item = &'a Edge>) -> Result<Self, Error> {
		let wires = wires_from_edges(profile).map_err(|e| Error::Validation(format!("face: {}", e.what())))?;
		let (kind, p1, p2) = match surface.kind {
			SurfaceKind::Plane => (1, 0.0, 0.0),
			SurfaceKind::Cylinder { radius } => (2, radius, 0.0),
			SurfaceKind::Cone { radius, semi_angle } => (3, radius, semi_angle),
			SurfaceKind::Sphere { radius } => (4, radius, 0.0),
			SurfaceKind::Torus { major_radius, minor_radius } => (5, major_radius, minor_radius),
		};
		let (o, z, x) = (surface.origin, surface.axis_z, surface.axis_x);
		let inner = ffi::make_face(kind, o.x, o.y, o.z, z.x, z.y, z.z, x.x, x.y, x.z, p1, p2, &wires).map_err(|e| Error::Validation(format!("face: surface={surface:?}: {}", e.what())))?;
		Ok(Face::new(inner))
	}

	fn id(&self) -> u64 {
		ffi::face_tshape_id(&self.inner)
	}

	fn surface(&self) -> Option<Surface> {
		let (mut ox, mut oy, mut oz) = (0.0_f64, 0.0_f64, 0.0_f64);
		let (mut zx, mut zy, mut zz) = (0.0_f64, 0.0_f64, 0.0_f64);
		let (mut xx, mut xy, mut xz) = (0.0_f64, 0.0_f64, 0.0_f64);
		let (mut p1, mut p2) = (0.0_f64, 0.0_f64);
		let kind = match ffi::face_surface(&self.inner, &mut ox, &mut oy, &mut oz, &mut zx, &mut zy, &mut zz, &mut xx, &mut xy, &mut xz, &mut p1, &mut p2) {
			1 => SurfaceKind::Plane,
			2 => SurfaceKind::Cylinder { radius: p1 },
			3 => SurfaceKind::Cone { radius: p1, semi_angle: p2 },
			4 => SurfaceKind::Sphere { radius: p1 },
			5 => SurfaceKind::Torus { major_radius: p1, minor_radius: p2 },
			_ => return None,
		};
		Some(Surface { origin: DVec3::new(ox, oy, oz), axis_z: DVec3::new(zx, zy, zz), axis_x: DVec3::new(xx, xy, xz), kind })
	}

	fn area(&self) -> f64 {
		ffi::face_surface_area(&self.inner)
	}

	fn center(&self) -> DVec3 {
		let (mut x, mut y, mut z) = (0.0_f64, 0.0_f64, 0.0_f64);
		ffi::face_center_of_mass(&self.inner, &mut x, &mut y, &mut z);
		DVec3::new(x, y, z)
	}

	fn project(&self, p: DVec3) -> (DVec3, DVec3) {
		let (mut cpx, mut cpy, mut cpz) = (0.0_f64, 0.0_f64, 0.0_f64);
		let (mut nx, mut ny, mut nz) = (0.0_f64, 0.0_f64, 0.0_f64);
		// FFI returns false only when OCCT throws or the face is unbounded: a
		// bounded face always has a boundary to fall back on.
		assert!(ffi::face_project_point(&self.inner, p.x, p.y, p.z, &mut cpx, &mut cpy, &mut cpz, &mut nx, &mut ny, &mut nz), "Face::project: OCCT threw or the face has no boundary (this is a bug)");
		(DVec3::new(cpx, cpy, cpz), DVec3::new(nx, ny, nz))
	}

	fn iter_edge(&self) -> impl Iterator<Item = &Edge> + '_ {
		self.edges.get_or_init(|| ffi::face_edges(&self.inner).iter().map(|e_ref| Edge { inner: ffi::clone_edge_handle(e_ref) }).collect()).iter()
	}
}
