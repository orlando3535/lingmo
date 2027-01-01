#![cfg(feature = "occt")]

use std::sync::Arc;

use lingmo::kernel::{Kernel, SolidShape};
use lingmo::model::{BuildOptions, Engine, ModelFailure, ModelSuccess};
use lingmo::occt::OcctKernel;

fn engine() -> Engine {
    Engine::with_kernel(Arc::new(OcctKernel))
}

fn build(source: &str) -> ModelSuccess {
    engine()
        .build(BuildOptions {
            source: Some(source.to_string()),
            ..Default::default()
        })
        .unwrap_or_else(|failure| panic!("OCCT model failed: {}", failure))
}

fn failure(source: &str) -> ModelFailure {
    engine()
        .build(BuildOptions {
            source: Some(source.to_string()),
            ..Default::default()
        })
        .err()
        .expect("model should fail")
}

fn volume(success: &ModelSuccess) -> f64 {
    success.result["model"]["metrics"]["volume"]
        .as_f64()
        .unwrap()
}

fn error_code(failure: &ModelFailure) -> &str {
    failure.json["errors"][0]["code"].as_str().unwrap_or("")
}

#[test]
fn occt_primitives_booleans_and_metrics() {
    let boxed = build("(part \"b\" (box [10 20 30]))");
    assert!((volume(&boxed) - 6000.0).abs() < 1e-3);
    assert_eq!(
        boxed.result["kernel"],
        "OpenCASCADE 8.0.2 (cadrum 0.9.3+vendor)"
    );

    let holed = build(
        "(part \"p\" (subtract (box [40 30 10]) (move [20 15 0] (cylinder :h 30 :r 6 :center true :seg 64))))",
    );
    let v = volume(&holed);
    assert!(v > 10850.0 && v < 10890.0, "volume was {v}");
    assert_eq!(
        holed.result["model"]["metrics"]["genus"].as_f64(),
        Some(1.0)
    );

    let filleted = build("(part \"f\" (fillet (box [40 30 20]) :r 2 :seg 24))");
    assert!(volume(&filleted) > 20000.0 && volume(&filleted) < 24000.0);
    let chamfered = build("(part \"c\" (chamfer (box [40 30 20]) :c 1))");
    assert!(volume(&chamfered) > 20000.0 && volume(&chamfered) < 24000.0);
    let shelled = build("(part \"s\" (shell (box [40 30 20]) :t 2 :seg 24))");
    assert!(volume(&shelled) > 3000.0 && volume(&shelled) < 24000.0);
}

#[test]
fn occt_fillet_and_chamfer_selection() {
    let all_fillet = build("(part \"f\" (fillet (box [40 30 20]) :r 2))");
    let vertical = build("(part \"f\" (fillet (box [40 30 20]) :r 2 :edge-axis [0 0 1]))");
    let top = build("(part \"f\" (fillet (box [40 30 20]) :r 2 :face-normal [0 0 1]))");
    let edge_point = build("(part \"f\" (fillet (box [40 30 20]) :r 2 :edge-point [0 0 10]))");
    let face_point = build("(part \"f\" (fillet (box [40 30 20]) :r 2 :face-point [20 15 20]))");
    assert!(volume(&vertical) > volume(&all_fillet));
    assert!(volume(&vertical) < 24000.0);
    assert!(volume(&top) > volume(&all_fillet));
    assert!(volume(&top) < 24000.0);
    assert!(volume(&edge_point) > volume(&all_fillet));
    assert!(volume(&edge_point) < 24000.0);
    assert!(volume(&face_point) > volume(&all_fillet));
    assert!(volume(&face_point) < 24000.0);

    let all_chamfer = build("(part \"f\" (chamfer (box [40 30 20]) :c 1))");
    let vertical_chamfer = build("(part \"f\" (chamfer (box [40 30 20]) :c 1 :edge-axis [0 0 1]))");
    let top_chamfer = build("(part \"f\" (chamfer (box [40 30 20]) :c 1 :face-normal [0 0 1]))");
    assert!(volume(&vertical_chamfer) > volume(&all_chamfer));
    assert!(volume(&vertical_chamfer) < 24000.0);
    assert!(volume(&top_chamfer) > volume(&all_chamfer));
    assert!(volume(&top_chamfer) < 24000.0);

    let named_face = build("(part \"f\" (fillet (box [40 30 20]) :r 2 :face-name \"top\"))");
    let named_edge = build("(part \"f\" (fillet (box [40 30 20]) :r 2 :edge-name \"z\"))");
    let named_face_edges = build("(part \"f\" (fillet (box [40 30 20]) :r 2 :edge-name \"top\"))");
    assert!((volume(&named_face) - volume(&top)).abs() < 1e-9);
    assert!((volume(&named_edge) - volume(&vertical)).abs() < 1e-9);
    assert!((volume(&named_face_edges) - volume(&top)).abs() < 1e-9);

    let unknown = failure("(part \"f\" (fillet (box [10 10 10]) :r 1 :face-name \"diagonal\"))");
    assert_eq!(error_code(&unknown), "VALUE_RANGE");
}

#[test]
fn occt_extrude_revolve_and_sections() {
    let circle = build("(part \"c\" (extrude (circle :r 5 :seg 64) :h 10))");
    let v = volume(&circle);
    assert!(v > 780.0 && v < 790.0, "volume {v}");

    let revolved = build("(part \"r\" (revolve (square [5 10]) :angle 360))");
    assert!((volume(&revolved) - v).abs() < 5.0);

    let poly = build("(part \"p\" (extrude (poly [[0 0] [10 0] [10 10]]) :h 5))");
    assert!((volume(&poly) - 250.0).abs() < 1e-3);

    let moved = build("(part \"m\" (extrude (move [2 3] (circle :r 2 :seg 32)) :h 5))");
    assert!(volume(&moved) > 0.0);
}

#[test]
fn occt_standard_library_examples_build() {
    for source in [
        "(use \"std\") (part \"e\" (enclosure :w 100 :d 80 :h 40 :wall 2.4 :floor 2.4 :radius 3 :open-top true))",
        "(use \"std\") (part \"g\" (gear :teeth 12 :r 25 :tooth-h 6 :tooth-w 5 :t 6 :bore 8))",
        "(use \"std\") (part \"b\" (bracket :w 80 :d 60 :h 70 :t 6 :hole-d 6 :hole-inset 14 :radius 0))",
        "(use \"mech\") (part \"f\" (flange :od 80 :bore 30 :thickness 8 :bolt-circle 60 :bolt-count 6 :bolt-d 8))",
        "(use \"mech\") (part \"n\" (hex-nut :af 10 :thickness 4 :bore 5))",
        "(use \"mech\") (part \"k\" (keyed-shaft :d 20 :length 60 :key-w 6 :key-depth 3))",
        include_str!("../examples/desk-charger.ling"),
        include_str!("../examples/two-tone.ling"),
        include_str!("../examples/cg-scene.ling"),
        include_str!("../examples/cg-scene-glb.ling"),
    ] {
        let success = build(source);
        assert!(volume(&success) > 0.0, "source: {source}");
    }
}

#[test]
fn occt_extrude_twist_scale_and_div() {
    let twisted =
        build("(part \"t\" (extrude (square [10 20]) :h 30 :twist 90 :scale [1 0.5] :div 8))");
    assert!(
        (volume(&twisted) - 4500.0).abs() < 50.0,
        "twisted volume {}",
        volume(&twisted)
    );

    let tapered =
        build("(part \"c\" (extrude (circle :r 10 :seg 64) :h 20 :twist 90 :scale 0.5 :div 8))");
    assert!(
        (volume(&tapered) - 3665.19).abs() < 40.0,
        "tapered volume {}",
        volume(&tapered)
    );

    let elliptic = build("(part \"e\" (extrude (circle :r 10) :h 20 :scale [1 0.5]))");
    assert!(
        (volume(&elliptic) - 4712.39).abs() < 80.0,
        "elliptic volume {}",
        volume(&elliptic)
    );
}

#[test]
fn occt_hull_builds_a_brep() {
    let hull = build("(part \"h\" (hull (box [10 10 10]) (move [20 0 0] (box [10 10 10]))))");
    assert!(
        (volume(&hull) - 3000.0).abs() < 1e-3,
        "hull volume {}",
        volume(&hull)
    );
    let single = build("(part \"h\" (hull (box [10 10 10])))");
    assert!((volume(&single) - 1000.0).abs() < 1e-3);
}

#[test]
fn occt_nonuniform_scale_is_supported() {
    let scaled = build("(part \"s\" (scale [2 3 1] (box [10 10 10])))");
    assert!((volume(&scaled) - 6000.0).abs() < 1e-6);
    let cylinder = build("(part \"s\" (scale [2 3 1] (cylinder 10 5)))");
    let cylinder_volume = volume(&cylinder);
    // OCCT's BRepBuilderAPI_GTransform is exact for planar geometry; for curved
    // surfaces it converts to B-splines, so allow its approximation error.
    assert!(
        (cylinder_volume - 4712.38898038469).abs() < 47.0,
        "scaled cylinder volume {cylinder_volume}"
    );
}

#[test]
fn occt_slice_uses_native_faces() {
    let box_slice = build("(part \"s\" (extrude (slice (box [10 10 10]) :z 5) :h 3))");
    assert!((volume(&box_slice) - 300.0).abs() < 1e-3);

    let cylinder_slice = build("(part \"s\" (extrude (slice (cylinder 10 5) :z 5) :h 1))");
    assert!(
        (volume(&cylinder_slice) - 78.539816).abs() < 1e-3,
        "cylinder slice volume {}",
        volume(&cylinder_slice)
    );

    let annulus = build(
        "(part \"s\" (extrude (slice (subtract (box [20 20 20]) (move [10 10 0] (cylinder 20 5))) :z 10) :h 1))",
    );
    assert!(
        (volume(&annulus) - 321.460184).abs() < 1e-2,
        "annulus volume {}",
        volume(&annulus)
    );

    let native_revolve = build(
        "(part \"r\" (revolve (slice (extrude (move [5 0] (square [5 10])) :h 10) :z 5) :angle 360))",
    );
    let direct_revolve = build("(part \"r\" (revolve (move [5 0] (square [5 10])) :angle 360))");
    assert!((volume(&native_revolve) - volume(&direct_revolve)).abs() < 1e-3);
}

#[test]
fn occt_native_section_booleans() {
    let union =
        build("(part \"u\" (extrude (union (square [10 10]) (move [5 0] (square [10 10]))) :h 1))");
    assert!((volume(&union) - 150.0).abs() < 1e-3);

    let subtract =
        build("(part \"s\" (extrude (subtract (square [20 20]) (move [10 10] (circle 5))) :h 1))");
    assert!((volume(&subtract) - 321.460184).abs() < 1e-2);

    let intersect = build(
        "(part \"i\" (extrude (intersect (square [10 10]) (move [5 0] (square [10 10]))) :h 1))",
    );
    assert!((volume(&intersect) - 50.0).abs() < 1e-3);

    let chained = build(
        "(part \"c\" (extrude (subtract (union (square [10 10]) (move [5 0] (square [10 10]))) (move [7 5] (circle 2))) :h 1))",
    );
    assert!((volume(&chained) - 137.433629).abs() < 1e-2);
}

#[test]
fn occt_native_section_features() {
    let filleted = build("(part \"f\" (extrude (fillet (square [20 20]) :r 2) :h 1))");
    assert!(
        (volume(&filleted) - 396.566371).abs() < 1e-2,
        "filleted section volume {}",
        volume(&filleted)
    );

    let chamfered = build("(part \"f\" (extrude (chamfer (square [20 20]) :c 1) :h 1))");
    assert!(
        (volume(&chamfered) - 398.0).abs() < 1e-2,
        "chamfered section volume {}",
        volume(&chamfered)
    );

    let circle = build("(part \"c\" (extrude (fillet (circle 5) :r 2) :h 1))");
    assert!((volume(&circle) - 78.539816).abs() < 1e-2);

    let moved = build("(part \"m\" (extrude (move [5 0] (square [10 10])) :h 1))");
    assert!((volume(&moved) - 100.0).abs() < 1e-6);
    let scaled = build("(part \"s\" (extrude (scale [2 1] (square [10 10])) :h 1))");
    assert!((volume(&scaled) - 200.0).abs() < 1e-6);
    let rotated = build("(part \"r\" (extrude (rotate 90 (square [10 20])) :h 1))");
    assert!((volume(&rotated) - 200.0).abs() < 1e-6);
    let mirrored = build("(part \"m\" (extrude (mirror [1 0] (move [5 0] (square [5 10]))) :h 1))");
    assert!((volume(&mirrored) - 50.0).abs() < 1e-6);

    let transformed_slice =
        build("(part \"t\" (extrude (move [1 0] (slice (box [10 10 10]) :z 5)) :h 1))");
    assert!((volume(&transformed_slice) - 100.0).abs() < 1e-3);

    let boolean_then_fillet = build(
        "(part \"bf\" (extrude (fillet (subtract (square [20 20]) (move [10 10] (circle 3))) :r 1) :h 1))",
    );
    assert!(
        (volume(&boolean_then_fillet) - 370.867260).abs() < 1e-2,
        "boolean then fillet volume {}",
        volume(&boolean_then_fillet)
    );
}

#[test]
fn occt_native_section_offset() {
    let round_out = build("(part \"o\" (extrude (offset (square [20 20]) :d 1) :h 1))");
    assert!(
        (volume(&round_out) - 483.141593).abs() < 1e-2,
        "round offset volume {}",
        volume(&round_out)
    );
    let round_in = build("(part \"o\" (extrude (offset (square [20 20]) :d -1) :h 1))");
    assert!(
        (volume(&round_in) - 324.0).abs() < 1e-2,
        "inner offset volume {}",
        volume(&round_in)
    );
    let miter = build("(part \"o\" (extrude (offset (square [20 20]) :d 1 :join \"miter\") :h 1))");
    assert!((volume(&miter) - 484.0).abs() < 1e-2);

    let hole = build(
        "(part \"o\" (extrude (offset (subtract (square [20 20]) (move [10 10] (circle 5))) :d 1) :h 1))",
    );
    assert!(
        (volume(&hole) - 432.876104).abs() < 2e-2,
        "offset with hole volume {}",
        volume(&hole)
    );

    let native = build("(part \"o\" (extrude (offset (slice (box [10 10 10]) :z 5) :d 1) :h 1))");
    assert!(
        (volume(&native) - 143.141593).abs() < 2e-2,
        "native slice offset volume {}",
        volume(&native)
    );

    let bevel = build("(part \"o\" (extrude (offset (square [20 20]) :d 1 :join \"bevel\") :h 1))");
    assert!(
        (volume(&bevel) - 482.0).abs() < 2e-2,
        "bevel offset volume {}",
        volume(&bevel)
    );
    let square =
        build("(part \"o\" (extrude (offset (square [20 20]) :d 1 :join \"square\") :h 1))");
    assert!(
        (volume(&square) - 483.313708).abs() < 2e-2,
        "square offset volume {}",
        volume(&square)
    );
    let bevel_hole = build(
        "(part \"o\" (extrude (offset (subtract (square [20 20]) (move [5 5] (square [10 10]))) :d 1 :join \"bevel\") :h 1))",
    );
    assert!(
        (volume(&bevel_hole) - 418.0).abs() < 2e-2,
        "bevel offset with hole volume {}",
        volume(&bevel_hole)
    );
    let square_hole = build(
        "(part \"o\" (extrude (offset (subtract (square [20 20]) (move [5 5] (square [10 10]))) :d -1 :join \"square\") :h 1))",
    );
    assert!(
        (volume(&square_hole) - 180.686292).abs() < 2e-2,
        "negative square offset with hole volume {}",
        volume(&square_hole)
    );
    let circle = build("(part \"o\" (extrude (offset (circle 10) :d 1 :join \"bevel\") :h 1))");
    assert!(
        (volume(&circle) - 380.132711).abs() < 2e-2,
        "bevel offset on a circle volume {}",
        volume(&circle)
    );
}

#[test]
fn occt_project_uses_hlr_silhouettes() {
    let boxed = build("(part \"p\" (extrude (project (box [10 20 30])) :h 1))");
    assert!(
        (volume(&boxed) - 200.0).abs() < 1e-2,
        "box projection volume {}",
        volume(&boxed)
    );
    let cylinder = build("(part \"p\" (extrude (project (cylinder 10 5)) :h 1))");
    assert!(
        (volume(&cylinder) - 78.539816).abs() < 1e-2,
        "cylinder projection volume {}",
        volume(&cylinder)
    );
    let through_hole = build(
        "(part \"p\" (extrude (project (subtract (box [20 20 20]) (move [10 10 0] (cylinder 20 5)))) :h 1))",
    );
    assert!(
        (volume(&through_hole) - 321.460184).abs() < 2e-2,
        "holed projection volume {}",
        volume(&through_hole)
    );
    let boss = build(
        "(part \"p\" (extrude (project (union (box [20 20 10]) (move [5 5 10] (box [10 10 10])))) :h 1))",
    );
    assert!(
        (volume(&boss) - 400.0).abs() < 2e-2,
        "boss projection volume {}",
        volume(&boss)
    );
    let sphere = build("(part \"p\" (extrude (project (sphere 5)) :h 1))");
    assert!(
        (volume(&sphere) - 78.539816).abs() < 2e-2,
        "sphere projection volume {}",
        volume(&sphere)
    );
}

#[test]
fn occt_loft_builtin() {
    let square = build("(part \"l\" (loft (square [10 10]) (square [20 20]) :z [0 10]))");
    assert!(
        (volume(&square) - 2333.333333).abs() < 1e-2,
        "square loft volume {}",
        volume(&square)
    );
    let circle = build("(part \"l\" (loft (circle 5) (circle 10) :z [0 10]))");
    assert!(
        (volume(&circle) - 1832.595744).abs() < 1e-2,
        "circle loft volume {}",
        volume(&circle)
    );
    let native =
        build("(part \"l\" (loft (slice (box [10 10 10]) :z 5) (square [20 20]) :z [0 10]))");
    assert!(
        (volume(&native) - 2333.333333).abs() < 1e-2,
        "native-section loft volume {}",
        volume(&native)
    );
    let holed = failure(
        "(part \"l\" (loft (subtract (square [10 10]) (move [5 5] (circle 2))) (square [20 20]) :z [0 10]))",
    );
    assert_eq!(error_code(&holed), "KERNEL_UNSUPPORTED");
    let mismatch = failure("(part \"l\" (loft (square [10 10]) (square [20 20]) :z [0]))");
    assert_eq!(error_code(&mismatch), "ARG_COUNT");
}

#[test]
fn occt_sweep_builtin() {
    let circle = build("(part \"s\" (sweep (circle 2) :path [[0 0 0] [0 0 10]]))");
    assert!(
        (volume(&circle) - 125.663706).abs() < 1e-2,
        "circle sweep volume {}",
        volume(&circle)
    );
    let square = build("(part \"s\" (sweep (square [4 4]) :path [[0 0 0] [0 0 10]]))");
    assert!(
        (volume(&square) - 160.0).abs() < 1e-2,
        "square sweep volume {}",
        volume(&square)
    );
    let offset = build("(part \"s\" (sweep (circle 2) :path [[10 0 5] [10 0 15]]))");
    assert!(
        (volume(&offset) - 125.663706).abs() < 1e-2,
        "offset sweep volume {}",
        volume(&offset)
    );
    let x_axis = build("(part \"s\" (sweep (circle 2) :path [[0 0 0] [10 0 0]]))");
    assert!(
        (volume(&x_axis) - 125.663706).abs() < 1e-2,
        "x-axis sweep volume {}",
        volume(&x_axis)
    );
    let native = build("(part \"s\" (sweep (slice (box [4 4 4]) :z 2) :path [[0 0 0] [0 0 10]]))");
    assert!(
        (volume(&native) - 160.0).abs() < 1e-2,
        "native sweep volume {}",
        volume(&native)
    );
    let segmented = build("(part \"s\" (sweep (square [4 4]) :path [[0 0 0] [0 0 5] [0 0 10]]))");
    assert!(
        (volume(&segmented) - 160.0).abs() < 1e-2,
        "segmented sweep volume {}",
        volume(&segmented)
    );
    let up =
        build("(part \"s\" (sweep (circle 2) :path [[0 0 0] [0 0 10]] :frame \"up\" :up [0 1 0]))");
    assert!(
        (volume(&up) - 125.663706).abs() < 1e-2,
        "up-frame sweep volume {}",
        volume(&up)
    );
    let bent = build(
        "(part \"s\" (sweep (circle 2) :path [[0 0 0] [0 0 10] [10 0 10]] :frame \"torsion\"))",
    );
    assert!(
        volume(&bent) > 1.0,
        "bent torsion sweep volume {}",
        volume(&bent)
    );
    let missing = failure("(part \"s\" (sweep (circle 2)))");
    assert_eq!(error_code(&missing), "ARG_COUNT");
}

#[test]
fn occt_hole_feature() {
    let blind = build("(part \"h\" (hole (box [20 20 20]) :r 3 :depth 10 :at [10 10 20]))");
    assert!(
        (volume(&blind) - 7717.256662).abs() < 1e-2,
        "blind hole volume {}",
        volume(&blind)
    );
    let through = build("(part \"h\" (hole (box [20 20 20]) :r 3 :through true :at [10 10 20]))");
    assert!(
        (volume(&through) - 7434.513322).abs() < 2e-2,
        "through hole volume {}",
        volume(&through)
    );
    let cbore =
        build("(part \"h\" (hole (box [20 20 20]) :r 3 :depth 10 :at [10 10 20] :cbore [6 3]))");
    assert!(
        (volume(&cbore) - 7462.787645).abs() < 2e-2,
        "counterbore volume {}",
        volume(&cbore)
    );
    let csink =
        build("(part \"h\" (hole (box [20 20 20]) :r 3 :depth 10 :at [10 10 20] :csink [6 3]))");
    assert!(
        (volume(&csink) - 7604.159327).abs() < 0.1,
        "countersink volume {}",
        volume(&csink)
    );
    let side =
        build("(part \"h\" (hole (box [20 20 20]) :r 3 :depth 10 :at [20 10 10] :axis [1 0 0]))");
    assert!(
        (volume(&side) - 7717.256662).abs() < 1e-2,
        "side hole volume {}",
        volume(&side)
    );
}

#[test]
fn occt_thread_feature() {
    let plain = build("(part \"t\" (hole (box [20 20 20]) :r 3 :depth 10 :at [10 10 20]))");
    let threaded =
        build("(part \"t\" (thread (box [20 20 20]) :r 3 :pitch 1.5 :depth 10 :at [10 10 20]))");
    let plain_volume = volume(&plain);
    let threaded_volume = volume(&threaded);
    assert!(
        threaded_volume > plain_volume + 5.0,
        "threaded blind volume {threaded_volume} vs plain {plain_volume}"
    );
    assert!(
        threaded_volume < plain_volume + 200.0,
        "threaded blind volume {threaded_volume} vs plain {plain_volume}"
    );

    let plain_through =
        build("(part \"t\" (hole (box [20 20 20]) :r 3 :through true :at [10 10 20]))");
    let threaded_through = build(
        "(part \"t\" (thread (box [20 20 20]) :r 3 :pitch 1.5 :through true :at [10 10 20]))",
    );
    assert!(
        volume(&threaded_through) > volume(&plain_through) + 5.0
            && volume(&threaded_through) < volume(&plain_through) + 250.0,
        "threaded through volume {} vs plain {}",
        volume(&threaded_through),
        volume(&plain_through)
    );

    let side = build(
        "(part \"t\" (thread (box [20 20 20]) :r 3 :pitch 1.5 :depth 10 :at [20 10 10] :axis [1 0 0]))",
    );
    assert!(
        volume(&side) > plain_volume + 5.0 && volume(&side) < plain_volume + 200.0,
        "side threaded volume {} vs plain {plain_volume}",
        volume(&side)
    );

    let rod = build("(part \"t\" (thread-rod :r 5 :length 20 :pitch 1.5))");
    let rod_volume = volume(&rod);
    assert!(
        rod_volume > 1000.0 && rod_volume < 1600.0,
        "external thread rod volume {rod_volume}"
    );
    let size = &rod.result["model"]["metrics"]["size"];
    assert!((size["x"].as_f64().unwrap() - 10.0).abs() < 0.05);
    assert!((size["y"].as_f64().unwrap() - 10.0).abs() < 0.05);
    assert!((size["z"].as_f64().unwrap() - 20.0).abs() < 0.05);
    let invalid_rod = failure("(part \"t\" (thread-rod :r 5 :length 20 :pitch 1.5 :tooth 5))");
    assert_eq!(error_code(&invalid_rod), "VALUE_RANGE");

    let missing = failure("(part \"t\" (thread (box [20 20 20]) :r 3 :depth 10 :at [10 10 20]))");
    assert_eq!(error_code(&missing), "ARG_COUNT");
}

#[test]
fn occt_topology_id_selection() {
    let one_edge = build("(part \"p\" (fillet (cube [10 10 10]) :r 1 :edge-index 0))");
    assert!(
        (volume(&one_edge) - 997.853982).abs() < 2e-2,
        "one-edge fillet volume {}",
        volume(&one_edge)
    );
    let by_face_index = build("(part \"p\" (fillet (cube [10 10 10]) :r 1 :face-index 0))");
    let by_face_normal = build("(part \"p\" (fillet (cube [10 10 10]) :r 1 :face-normal [0 0 1]))");
    assert!(
        (volume(&by_face_index) - volume(&by_face_normal)).abs() < 1e-4,
        "face-index volume {} vs face-normal {}",
        volume(&by_face_index),
        volume(&by_face_normal)
    );

    let all_edges = build("(part \"p\" (fillet (cube [10 10 10]) :r 1))");
    let all_faces = build("(part \"p\" (fillet (cube [10 10 10]) :r 1))");
    let via_edges = build(
        "(define c (cube [10 10 10])) (define ids (edge-ids c)) (part \"p\" (fillet c :r 1 :edge-id ids))",
    );
    let via_faces = build(
        "(define c (cube [10 10 10])) (define ids (face-ids c)) (part \"p\" (fillet c :r 1 :face-id ids))",
    );
    assert!((volume(&via_edges) - volume(&all_edges)).abs() < 1e-4);
    assert!((volume(&via_faces) - volume(&all_faces)).abs() < 1e-4);

    let out_of_range = failure("(part \"p\" (fillet (cube [10 10 10]) :r 1 :edge-index 99))");
    assert_eq!(error_code(&out_of_range), "SELECTION_EMPTY");
}

#[test]
fn occt_remaining_unsupported_operations_fail_cleanly() {
    let hull = failure(
        "(part \"p\" (extrude (hull (slice (box [10 10 10]) :z 5) (slice (box [10 10 10]) :z 6)) :h 1))",
    );
    assert_eq!(error_code(&hull), "KERNEL_UNSUPPORTED");
}

#[test]
fn occt_step_via_engine_and_import_builtin() {
    let engine = engine();
    let source = "(part \"p\" (box [2 3 4]))";
    let success = engine
        .build(BuildOptions {
            source: Some(source.to_string()),
            ..Default::default()
        })
        .unwrap();
    let bytes = engine
        .export_step(&[success.solid.as_ref().unwrap()])
        .expect("export from model solid");
    assert!(bytes.starts_with(b"ISO-10303-21"));
    let path = std::env::temp_dir().join(format!("lingmo-occt-{}.step", std::process::id()));
    std::fs::write(&path, &bytes).unwrap();
    let path_text = path.to_string_lossy().replace('\\', "/");
    let imported = engine
        .build(BuildOptions {
            source: Some(format!("(part \"i\" (import-step \"{path_text}\"))")),
            ..Default::default()
        })
        .unwrap();
    assert!((volume(&imported) - 24.0).abs() < 1e-3);
    let _ = std::fs::remove_file(path);
}

#[test]
fn occt_drawing_export_uses_hlr_outlines() {
    let e = engine();
    let success = build("(part \"box\" (box [20 30 40]))");
    let svg = lingmo::drawing::drawing_svg(
        e.kernel(),
        success.solid.as_ref().unwrap(),
        "box",
        &success.params,
    )
    .expect("OCCT drawing");
    assert!(svg.starts_with("<svg"));
    for label in ["TOP", "FRONT", "RIGHT", "SECTION A-A", "MID-Z CUT"] {
        assert!(svg.contains(label), "missing {label} view");
    }
    assert!(svg.contains("class=\"outline\""));
    assert!(svg.contains("20.00"));
    assert!(svg.contains("30.00"));
    assert!(svg.contains("40.00"));

    let flange = build(
        "(use \"mech\") (part \"flange\" (flange :od 80 :bore 30 :thickness 8 :bolt-circle 60 :bolt-count 6 :bolt-d 8))",
    );
    let svg = lingmo::drawing::drawing_svg(
        e.kernel(),
        flange.solid.as_ref().unwrap(),
        "flange",
        &flange.params,
    )
    .expect("OCCT flange drawing");
    assert!(svg.contains("class=\"outline\""));
    assert!(svg.contains("80.00"));

    let drilled =
        build("(part \"drilled\" (subtract (box [40 30 10]) (cylinder :h 14 :r 5 :center true)))");
    let svg = lingmo::drawing::drawing_svg(
        e.kernel(),
        drilled.solid.as_ref().unwrap(),
        "drilled",
        &drilled.params,
    )
    .expect("OCCT hidden-line drawing");
    assert!(
        svg.contains("class=\"hidden\""),
        "drilled part should include hidden HLR lines"
    );
}

#[test]
fn occt_mate_assembly_constraint() {
    let aligned = build(
        "(part \"m\" (mate (cylinder :h 10 :r 2) :from [0 0 0] :axis [0 0 1] :to [10 0 0] :to-axis [1 0 0]))",
    );
    let s = &aligned.result["model"]["metrics"]["size"];
    assert!((s["x"].as_f64().unwrap() - 10.0).abs() < 1e-5);
    assert!((s["y"].as_f64().unwrap() - 4.0).abs() < 1e-5);
    assert!((s["z"].as_f64().unwrap() - 4.0).abs() < 1e-5);
    assert!((volume(&aligned) - 125.6637).abs() < 0.1);

    let rolled = build(
        "(part \"m\" (mate (box [1 2 3]) :from [0 0 0] :axis [0 0 1] :to [0 0 0] :to-axis [0 0 1] :roll 90))",
    );
    let s = &rolled.result["model"]["metrics"]["size"];
    assert!((s["x"].as_f64().unwrap() - 2.0).abs() < 1e-6);
    assert!((s["y"].as_f64().unwrap() - 1.0).abs() < 1e-6);
    assert!((s["z"].as_f64().unwrap() - 3.0).abs() < 1e-6);
}

#[test]
fn occt_step_roundtrip() {
    let kernel = OcctKernel;
    let boxed = kernel.cube_solid([10.0, 20.0, 30.0], false);
    let bytes = kernel.export_step(&[&boxed]).expect("OCCT STEP export");
    assert!(bytes.starts_with(b"ISO-10303-21"));
    let solids: Vec<SolidShape> = kernel.import_step(&bytes).expect("OCCT STEP import");
    assert_eq!(solids.len(), 1);
    assert!((kernel.solid_volume(&solids[0]) - 6000.0).abs() < 1e-3);
}
