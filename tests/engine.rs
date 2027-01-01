use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Once};

use lingmo::model::{
    build_model, select_kernel, BuildOptions, Engine, ModelFailure, ModelSuccess, PartTransform,
};
use lingmo::parser::parse;
use lingmo::render::{render_png, render_turntable, render_view, RenderOptions};
use lingmo::value::Value;

fn use_manifold() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        select_kernel("manifold").expect("manifold kernel is always available");
    });
}

fn build(source: &str) -> ModelSuccess {
    use_manifold();
    build_model(BuildOptions {
        source: Some(source.to_string()),
        ..Default::default()
    })
    .unwrap_or_else(|failure| panic!("model failed: {}", failure))
}

fn build_params(source: &str, params: &[(&str, f64)]) -> Result<ModelSuccess, ModelFailure> {
    use_manifold();
    let mut map = HashMap::new();
    for (name, value) in params {
        map.insert((*name).to_string(), Value::Number(*value));
    }
    build_model(BuildOptions {
        source: Some(source.to_string()),
        params: map,
        ..Default::default()
    })
}

fn failure(source: &str) -> ModelFailure {
    use_manifold();
    build_model(BuildOptions {
        source: Some(source.to_string()),
        ..Default::default()
    })
    .err()
    .expect("expected model failure")
}

fn error_code(failure: &ModelFailure) -> &str {
    failure.json["errors"][0]["code"].as_str().unwrap_or("")
}

fn volume(success: &ModelSuccess) -> f64 {
    success.result["model"]["metrics"]["volume"]
        .as_f64()
        .unwrap()
}

fn size(success: &ModelSuccess) -> [f64; 3] {
    let s = &success.result["model"]["metrics"]["size"];
    [
        s["x"].as_f64().unwrap(),
        s["y"].as_f64().unwrap(),
        s["z"].as_f64().unwrap(),
    ]
}

fn bbox_min(success: &ModelSuccess) -> [f64; 3] {
    let b = &success.result["model"]["metrics"]["boundingBox"]["min"];
    [
        b[0].as_f64().unwrap(),
        b[1].as_f64().unwrap(),
        b[2].as_f64().unwrap(),
    ]
}

fn bbox_max(success: &ModelSuccess) -> [f64; 3] {
    let b = &success.result["model"]["metrics"]["boundingBox"]["max"];
    [
        b[0].as_f64().unwrap(),
        b[1].as_f64().unwrap(),
        b[2].as_f64().unwrap(),
    ]
}

#[test]
fn parser_units_and_comments() {
    let forms = parse("; comment\n(box [1in 2cm 10mm]) // trailing\n", "<test>").unwrap();
    assert_eq!(forms.len(), 1);
    let items = forms[0].list().unwrap();
    assert_eq!(items[0].symbol(), Some("box"));
}

#[test]
fn parser_reports_unclosed_list() {
    let err = parse("(box [1 2 3]", "<test>").unwrap_err();
    assert_eq!(err.code, "PARSE_UNCLOSED");
    assert_eq!(err.loc.unwrap().line, 1);
}

#[test]
fn parser_rejects_unknown_unit() {
    let err = parse("(box [10 20 30px])", "<test>").unwrap_err();
    assert_eq!(err.code, "PARSE_UNIT");
}

#[test]
fn box_metrics_and_units() {
    let success = build("(part \"box\" (box [1in 2cm 10mm]))");
    let expected = 25.4 * 20.0 * 10.0;
    assert!((volume(&success) - expected).abs() < 1e-6);
    let s = size(&success);
    assert!((s[0] - 25.4).abs() < 1e-6);
    assert!((s[1] - 20.0).abs() < 1e-6);
    assert!((s[2] - 10.0).abs() < 1e-6);
    assert_eq!(success.result["model"]["metrics"]["triangles"], 12);
    assert_eq!(success.result["model"]["metrics"]["bodies"], 1);
}

#[test]
fn parameters_and_overrides() {
    let source = "(part \"p\" (param w 10 \"width\") (box [w 20 30]))";
    let success = build(source);
    assert!((volume(&success) - 6000.0).abs() < 1e-6);
    let success = build_params(source, &[("w", 25.0)]).unwrap();
    assert!((volume(&success) - 15000.0).abs() < 1e-6);
    assert_eq!(success.result["model"]["params"][0]["value"], 25.0);

    let failure = build_params(source, &[("nope", 1.0)]).unwrap_err();
    assert_eq!(error_code(&failure), "UNKNOWN_PARAM");
}

#[test]
fn components_and_defaults() {
    let source = "\
(component plate
  (param w 10)
  (param h 5)
  (box [w 20 h]))
(part \"p\" (plate :w 20))";
    let success = build(source);
    assert!((volume(&success) - 2000.0).abs() < 1e-6);
    assert_eq!(size(&success), [20.0, 20.0, 5.0]);
}

#[test]
fn standard_library_component() {
    let success = build(
        "(use \"std\")\n(part \"g\" (gear :teeth 10 :r 25 :tooth-h 6 :tooth-w 5 :t 6 :bore 8))",
    );
    assert!(volume(&success) > 1000.0);
    assert_eq!(success.result["model"]["metrics"]["bodies"], 1);
    assert!(size(&success)[0] > 50.0);
}

#[test]
fn boolean_and_hole() {
    let source = "\
(part \"plate\"
  (subtract (box [40 30 10])
    (move [20 15 0] (cylinder :h 30 :r 6 :center true :seg 64))))";
    let success = build(source);
    let v = volume(&success);
    assert!(v > 10860.0 && v < 10880.0, "volume was {v}");
    assert_eq!(
        success.result["model"]["metrics"]["genus"].as_f64(),
        Some(1.0)
    );
}

#[test]
fn hole_feature() {
    let blind = build("(part \"h\" (hole (box [20 20 20]) :r 3 :depth 10 :at [10 10 20]))");
    assert!(
        (volume(&blind) - 7717.256662).abs() < 2.0,
        "blind hole volume {}",
        volume(&blind)
    );
    let through = build("(part \"h\" (hole (box [20 20 20]) :r 3 :through true :at [10 10 20]))");
    assert!(
        (volume(&through) - 7434.513322).abs() < 3.0,
        "through hole volume {}",
        volume(&through)
    );
    let cbore =
        build("(part \"h\" (hole (box [20 20 20]) :r 3 :depth 10 :at [10 10 20] :cbore [6 3]))");
    assert!(
        (volume(&cbore) - 7462.787645).abs() < 3.0,
        "counterbore volume {}",
        volume(&cbore)
    );
    let csink =
        build("(part \"h\" (hole (box [20 20 20]) :r 3 :depth 10 :at [10 10 20] :csink [6 3]))");
    assert!(
        (volume(&csink) - 7604.159327).abs() < 3.0,
        "countersink volume {}",
        volume(&csink)
    );
    let csink_conflict = failure(
        "(part \"h\" (hole (box [20 20 20]) :r 3 :depth 10 :at [10 10 20] :cbore [6 3] :csink [6 3]))",
    );
    assert_eq!(error_code(&csink_conflict), "ARG_CONFLICT");
    let side =
        build("(part \"h\" (hole (box [20 20 20]) :r 3 :depth 10 :at [20 10 10] :axis [1 0 0]))");
    assert!(
        (volume(&side) - 7717.256662).abs() < 2.0,
        "side hole volume {}",
        volume(&side)
    );
    let missing = failure("(part \"h\" (hole (box [20 20 20]) :r 3 :at [10 10 20]))");
    assert_eq!(error_code(&missing), "ARG_COUNT");
}

#[test]
fn extrude_revolve_and_polygon() {
    let circle = build("(part \"c\" (extrude (circle :r 5 :seg 64) :h 10))");
    let v = volume(&circle);
    assert!(v > 780.0 && v < 790.0, "volume {v}");
    let revolved = build("(part \"r\" (revolve (square [5 10]) :angle 360))");
    assert!((volume(&revolved) - v).abs() < 1.0);
    let poly = build("(part \"p\" (extrude (poly [[0 0] [10 0] [10 10]]) :h 5))");
    assert!((volume(&poly) - 250.0).abs() < 1e-6);
}

#[test]
fn arrays_and_hull() {
    let pattern = build("(part \"p\" (pattern (box [10 10 10]) :count 3 :step [15 0 0]))");
    assert!((volume(&pattern) - 3000.0).abs() < 1e-6);
    let ring = build("(part \"p\" (ring (box [4 4 6]) :count 4 :radius 20))");
    assert!((volume(&ring) - 384.0).abs() < 1e-6);
    let hull = build("(part \"h\" (hull (box [10 10 10]) (move [10 10 10] (box [10 10 10]))))");
    assert!(volume(&hull) > 1000.0);
}

#[test]
fn fillet_chamfer_shell() {
    let boxed = build("(part \"b\" (box [40 30 20]))");
    let filleted = build("(part \"f\" (fillet (box [40 30 20]) :r 2 :seg 24))");
    assert!(volume(&filleted) < volume(&boxed));
    assert!(volume(&filleted) > 23000.0, "volume {}", volume(&filleted));
    let s = size(&filleted);
    assert!((s[0] - 40.0).abs() < 0.01 && (s[2] - 20.0).abs() < 0.01);

    let chamfered = build("(part \"c\" (chamfer (box [40 30 20]) :c 1))");
    assert!(volume(&chamfered) < volume(&boxed));

    let shelled = build("(part \"s\" (shell (box [40 30 20]) :t 2 :seg 24))");
    assert!(volume(&shelled) < volume(&boxed));
    assert!(volume(&shelled) > 3000.0);

    let section = build("(part \"sf\" (extrude (fillet (square [40 30]) :r 2 :seg 16) :h 10))");
    assert!(volume(&section) < 12000.0 && volume(&section) > 11000.0);
}

#[test]
fn drawing_export_has_three_views_and_tolerances() {
    let success = build("(part \"box\" (param w 20 \"width\" :tol 0.1) (box [w 30 40]))");
    let svg = lingmo::drawing::drawing_svg(
        lingmo::model::global_engine().kernel(),
        success.solid.as_ref().unwrap(),
        "box",
        &success.params,
    )
    .expect("drawing");
    assert!(svg.starts_with("<svg"));
    assert!(svg.contains("viewBox=\"0 0 420 297\""));
    for label in ["TOP", "FRONT", "RIGHT", "SECTION A-A", "MID-Z CUT"] {
        assert!(svg.contains(label), "missing {label} view");
    }
    assert!(svg.contains("PARAMETRIC DIMENSIONS / SYMMETRIC TOLERANCES"));
    assert!(svg.contains("w = 20.00 ± 0.10"));
    assert!(svg.contains("class=\"outline\""));
    assert!(svg.contains("20.00"));
    assert!(svg.contains("40.00"));
}

#[test]
fn mechanical_library_components() {
    let flange = build(
        "(use \"mech\")
         (part \"flange\"
           (flange :od 80 :bore 30 :thickness 8 :bolt-circle 60 :bolt-count 6 :bolt-d 8))",
    );
    let fv = volume(&flange);
    assert!(fv > 31500.0 && fv < 32600.0, "flange volume was {fv}");

    let shaft = build(
        "(use \"mech\")
         (part \"shaft\" (shaft :d1 20 :l1 50 :d2 30 :l2 30))",
    );
    let s = size(&shaft);
    assert!((s[2] - 80.0).abs() < 1e-6, "shaft height was {s:?}");
    assert!(s[0] >= 30.0 - 1e-6 && s[1] >= 30.0 - 1e-6);
    assert!(volume(&shaft) > 35000.0);

    for (name, call) in [
        (
            "bushing",
            "(bushing :od 16 :id 10 :length 20 :flange-d 24 :flange-t 3)",
        ),
        ("spacer", "(spacer :od 20 :id 10 :length 15)"),
        ("washer", "(washer :od 20 :id 10 :thickness 2)"),
        ("hex-nut", "(hex-nut :af 10 :thickness 4 :bore 5)"),
        (
            "keyed-shaft",
            "(keyed-shaft :d 20 :length 60 :key-w 6 :key-depth 3)",
        ),
    ] {
        let success = build(&format!("(use \"mech\")\n(part \"{name}\" {call})"));
        assert!(volume(&success) > 0.0, "{name} produced no volume");
    }
}

#[test]
fn parameter_tolerance_metadata() {
    let top = build("(part \"p\" (param w 10 \"width\" :tol 0.05) (box [w 2 3]))");
    assert_eq!(
        top.result["model"]["params"][0]["tolerance"].as_f64(),
        Some(0.05)
    );
    assert_eq!(top.result["model"]["params"][0]["description"], "width");

    let component = build(
        "(component plate (param w 20 \"width\" :tol 0.2) (box [w 10 2]))
         (plate :w 30)",
    );
    assert_eq!(
        component.result["model"]["params"][0]["tolerance"].as_f64(),
        Some(0.2)
    );

    let with_unit = build("(part \"p\" (param w 10 :tol 0.1mm) (box [w 2 3]))");
    assert_eq!(
        with_unit.result["model"]["params"][0]["tolerance"].as_f64(),
        Some(0.1)
    );

    let negative = failure("(part \"p\" (param w 10 :tol -0.1) (box [w 2 3]))");
    assert_eq!(error_code(&negative), "VALUE_RANGE");
    let angle = failure("(part \"p\" (param w 10 :tol 1deg) (box [w 2 3]))");
    assert_eq!(error_code(&angle), "PARAM_SYNTAX");
}

#[test]
fn mate_assembly_constraint() {
    let translated = build("(part \"m\" (mate (box [2 3 4]) :from [0 0 0] :to [5 6 7]))");
    assert_eq!(bbox_min(&translated), [5.0, 6.0, 7.0]);

    let aligned = build(
        "(part \"m\" (mate (cylinder :h 10 :r 2) :from [0 0 0] :axis [0 0 1] :to [10 0 0] :to-axis [1 0 0]))",
    );
    let s = size(&aligned);
    assert!((s[0] - 10.0).abs() < 1e-6, "x size was {s:?}");
    assert!((s[1] - 4.0).abs() < 1e-6, "y size was {s:?}");
    assert!((s[2] - 4.0).abs() < 1e-6, "z size was {s:?}");
    assert!((bbox_min(&aligned)[0] - 10.0).abs() < 1e-6);

    let rolled = build(
        "(part \"m\" (mate (box [1 2 3]) :from [0 0 0] :axis [0 0 1] :to [0 0 0] :to-axis [0 0 1] :roll 90))",
    );
    let s = size(&rolled);
    assert!((s[0] - 2.0).abs() < 1e-6, "rolled x size was {s:?}");
    assert!((s[1] - 1.0).abs() < 1e-6, "rolled y size was {s:?}");
    assert!((s[2] - 3.0).abs() < 1e-6, "rolled z size was {s:?}");

    let flipped = build(
        "(part \"m\" (mate (cylinder :h 10 :r 2) :from [0 0 0] :axis [0 0 1] :to [0 0 0] :to-axis [0 0 1] :flip true))",
    );
    assert!((bbox_min(&flipped)[2] + 10.0).abs() < 1e-5);
    assert!((bbox_max(&flipped)[2]).abs() < 1e-5);

    let bad_axis =
        failure("(part \"m\" (mate (box [1 1 1]) :from [0 0 0] :axis [0 0 0] :to [0 0 0]))");
    assert_eq!(error_code(&bad_axis), "VALUE_RANGE");
}

#[test]
fn transforms_and_colors() {
    let success =
        build("(part \"p\" (color \"#ff7f50\") (mirror [1 0 0] (move [10 0 0] (box [10 10 10]))))");
    assert_eq!(success.result["model"]["color"], "#ff7f50");
    let min = success.result["model"]["metrics"]["boundingBox"]["min"][0]
        .as_f64()
        .unwrap();
    assert!((min + 20.0).abs() < 1e-6);
    let rotated = build("(part \"p\" (rotate [0 0 90] (box [20 10 10])))");
    let s = size(&rotated);
    assert!((s[0] - 10.0).abs() < 1e-6 && (s[1] - 20.0).abs() < 1e-6);
}

#[test]
fn errors_are_structured() {
    let cases = [
        ("(part \"p\" (boxx [1 2 3]))", "UNKNOWN_OPERATION"),
        ("(part \"p\" (circle 5))", "NOT_A_SOLID"),
        (
            "(part \"p\" (subtract (box [10 10 10]) (box [20 20 20])))",
            "EMPTY_MODEL",
        ),
        (
            "(part \"p\" (assert false \"no\") (box [1 1 1]))",
            "ASSERTION_FAILED",
        ),
        ("(part \"p\" (box [1 2 3]", "PARSE_UNCLOSED"),
        ("(part \"p\" (box [1 2 3] :zz 1))", "UNKNOWN_KEYWORD"),
        ("(part \"p\" (move [1 2] (box [1 2 3])))", "TYPE_ERROR"),
    ];
    for (source, code) in cases {
        let failure = failure(source);
        assert_eq!(error_code(&failure), code, "source: {source}");
        let error = &failure.json["errors"][0];
        assert!(error["message"].as_str().is_some_and(|m| !m.is_empty()));
        if code.starts_with("PARSE") || code == "UNKNOWN_KEYWORD" || code == "TYPE_ERROR" {
            assert!(error["snippet"].as_str().is_some_and(|s| !s.is_empty()));
            assert!(error["line"].as_u64().is_some());
        }
    }
}

#[test]
fn missing_library_is_a_load_error() {
    let failure = failure("(use \"does-not-exist\")\n(part \"p\" (box [1 1 1]))");
    assert_eq!(error_code(&failure), "LOAD_ERROR");
}

#[test]
fn render_png_and_export() {
    let success = build("(part \"p\" (color \"#3b82f6\") (box [40 30 20]))");
    let options = RenderOptions {
        view: "iso".to_string(),
        width: 320,
        height: 240,
        color: "#3b82f6".to_string(),
        ..RenderOptions::default()
    };
    let (png, w, h, views) = render_png(&success.mesh, &options, false).unwrap();
    assert_eq!((w, h), (320, 240));
    assert_eq!(views, vec!["iso".to_string()]);
    assert_eq!(&png[..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    assert!(png.len() > 1000);

    let sheet = render_png(&success.mesh, &options, true).unwrap();
    assert_eq!((sheet.1, sheet.2), (320, 240));
    assert_eq!(sheet.3.len(), 4);

    let metal = RenderOptions {
        material: "metal".to_string(),
        ..options.clone()
    };
    let (metal_png, _, _, _) = render_png(&success.mesh, &metal, false).unwrap();
    assert_eq!(
        &metal_png[..8],
        &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]
    );
    assert_ne!(png, metal_png, "material preset should change shading");
    let invalid_material = render_view(
        &success.mesh,
        &RenderOptions {
            material: "unobtainium".to_string(),
            ..options.clone()
        },
    );
    assert!(invalid_material.is_err());
    let chrome = RenderOptions {
        material: "chrome".to_string(),
        ..options.clone()
    };
    let (chrome_png, _, _, _) = render_png(&success.mesh, &chrome, false).unwrap();
    assert_ne!(
        metal_png, chrome_png,
        "chrome and metal should use different material responses"
    );
    let dark_env = RenderOptions {
        material: "chrome".to_string(),
        environment: "dark".to_string(),
        ..options.clone()
    };
    let (dark_env_png, _, _, _) = render_png(&success.mesh, &dark_env, false).unwrap();
    assert_ne!(
        chrome_png, dark_env_png,
        "environment preset should change reflections"
    );
    let invalid_env = render_view(
        &success.mesh,
        &RenderOptions {
            environment: "unobtainium".to_string(),
            ..options.clone()
        },
    );
    assert!(invalid_env.is_err());
    let flat_background = RenderOptions {
        gradient: false,
        ..options.clone()
    };
    let (flat_background_png, _, _, _) =
        render_png(&success.mesh, &flat_background, false).unwrap();
    assert_ne!(
        png, flat_background_png,
        "gradient flag should change the background"
    );

    let (no_shadow, _, _, _) = render_png(
        &success.mesh,
        &RenderOptions {
            shadow: false,
            ..options.clone()
        },
        false,
    )
    .unwrap();
    assert_ne!(png, no_shadow, "ground shadow should alter the render");

    let scene = build(
        "\
(part \"two-tone\"
  (scene
    (paint \"#ff0000\" (box [10 10 10]) :material \"matte\")
    (paint \"#0000ff\" (move [20 0 0] (box [10 10 10])) :material \"chrome\")))",
    );
    assert_eq!(scene.result["model"]["multiColor"], true);
    assert_eq!(scene.result["model"]["parts"][0]["material"], "matte");
    assert_eq!(scene.result["model"]["parts"][1]["material"], "chrome");
    assert_eq!(scene.result["model"]["parts"].as_array().unwrap().len(), 2);
    let scene_image = render_view(
        &scene.mesh,
        &RenderOptions {
            view: "iso".to_string(),
            width: 320,
            height: 240,
            ..RenderOptions::default()
        },
    )
    .unwrap();
    let red_pixels = scene_image
        .rgba
        .chunks_exact(4)
        .filter(|pixel| {
            pixel[3] == 255
                && pixel[0] as i32 > pixel[1] as i32 + 25
                && pixel[0] as i32 > pixel[2] as i32 + 25
        })
        .count();
    let blue_pixels = scene_image
        .rgba
        .chunks_exact(4)
        .filter(|pixel| {
            pixel[3] == 255
                && pixel[2] as i32 > pixel[0] as i32 + 25
                && pixel[2] as i32 > pixel[1] as i32 + 25
        })
        .count();
    assert!(
        red_pixels > 20 && blue_pixels > 20,
        "scene should render both red and blue parts (red={red_pixels}, blue={blue_pixels})"
    );
    let bad_scene = failure("(part \"bad\" (scene (box [10 10 10])))");
    assert_eq!(error_code(&bad_scene), "TYPE_ERROR");
    let bad_paint_material =
        failure("(part \"bad\" (paint \"#ffffff\" (box [1 1 1]) :material \"unobtainium\"))");
    assert_eq!(error_code(&bad_paint_material), "VALUE_RANGE");

    let stl = lingmo::export::export_mesh(&success.mesh, "stl", "p").unwrap();
    assert_eq!(stl.data.len(), 84 + success.mesh.triangle_count() * 50);
    let obj = lingmo::export::export_mesh(&success.mesh, "obj", "p").unwrap();
    let text = String::from_utf8(obj.data).unwrap();
    assert!(text.starts_with("# LingMo export"));
    assert!(text.contains("\nv "));
    assert!(text.contains("\nf "));
}

#[test]
fn glb_export_roundtrips_geometry_and_colors() {
    use_manifold();
    let success = build("(part \"p\" (scene (paint \"#ff0000\" (box [10 20 30]) :name \"red\")))");
    let exported = lingmo::export::export_mesh(&success.mesh, "glb", "p").unwrap();
    assert_eq!(&exported.data[..4], b"glTF");
    let json_len = u32::from_le_bytes(exported.data[12..16].try_into().unwrap()) as usize;
    let json: serde_json::Value =
        serde_json::from_slice(&exported.data[20..20 + json_len]).unwrap();
    assert!(json["meshes"][0]["primitives"][0]["attributes"]
        .get("COLOR_0")
        .is_some());
    assert!(json["accessors"][0]["min"].is_array());
    let path = std::env::temp_dir().join(format!("lingmo-export-{}.glb", std::process::id()));
    std::fs::write(&path, &exported.data).unwrap();
    let path_text = path.to_string_lossy().replace('\\', "/");
    let roundtrip = build(&format!(
        "(part \"roundtrip\" (import-glb \"{path_text}\"))"
    ));
    let _ = std::fs::remove_file(&path);
    assert_eq!(
        roundtrip.mesh.triangle_count(),
        success.mesh.triangle_count()
    );
    assert!(
        (roundtrip.result["model"]["metrics"]["size"]["z"]
            .as_f64()
            .unwrap()
            - 30.0)
            .abs()
            < 1e-4
    );
    assert!(lingmo::export::export_mesh(&success.mesh, "gltf", "p").is_err());
}

#[test]
fn turntable_and_transparent_rendering() {
    let success = build("(part \"p\" (box [20 20 20]))");
    let options = RenderOptions {
        width: 1080,
        height: 810,
        transparent: true,
        ..RenderOptions::default()
    };
    let turntable = render_turntable(&success.mesh, &options, 12, 20.0).unwrap();
    assert_eq!(turntable.frames.len(), 12);
    assert_eq!(turntable.sheet.width, 1080);
    assert_eq!(turntable.azimuths.len(), 12);
    assert!((turntable.azimuths[0] - 0.0).abs() < 1e-9);
    assert!((turntable.azimuths[1] - 30.0).abs() < 1e-9);
    let has_transparent = turntable.frames[0]
        .rgba
        .chunks_exact(4)
        .any(|pixel| pixel[3] == 0);
    let has_opaque = turntable.frames[0]
        .rgba
        .chunks_exact(4)
        .any(|pixel| pixel[3] == 255);
    assert!(
        has_transparent,
        "transparent background should have alpha 0 pixels"
    );
    assert!(has_opaque, "the solid should have opaque pixels");

    let custom = render_view(
        &success.mesh,
        &RenderOptions {
            azimuth: Some(30.0),
            elevation: Some(15.0),
            transparent: true,
            ..RenderOptions::default()
        },
    )
    .unwrap();
    assert_eq!(custom.views[0], "az=30.0°,el=15.0°");

    let missing = render_view(
        &success.mesh,
        &RenderOptions {
            azimuth: Some(30.0),
            elevation: None,
            ..RenderOptions::default()
        },
    );
    assert!(missing.is_err());
}

#[test]
fn compiler_static_errors_and_ir_semantics() {
    let unknown = failure("(part \"p\" (boxx [1 2 3]))");
    assert_eq!(error_code(&unknown), "UNKNOWN_OPERATION");
    assert_eq!(
        unknown.json["errors"][0]["phase"].as_str(),
        Some("compile"),
        "symbol resolution happens at compile time"
    );

    let recursive = failure(
        "\
(component loop
  (param n 3)
  (if (> n 0) (loop :n (- n 1)) (box [1 1 1])))
(part \"p\" (loop :n 2))",
    );
    assert_eq!(error_code(&recursive), "RECURSION_UNSUPPORTED");

    let non_literal_use = failure("(use (if true \"std\" \"std\"))\n(part \"p\" (box [1 1 1]))");
    assert_eq!(error_code(&non_literal_use), "TYPE_ERROR");
}

#[test]
fn geometry_kind_is_checked_at_compile_time() {
    let cases = [
        ("(part \"p\" (circle 5))", "NOT_A_SOLID"),
        ("(part \"p\" (extrude (box [1 1 1]) :h 5))", "TYPE_ERROR"),
        (
            "(part \"p\" (union (box [1 1 1]) (circle 5)))",
            "TYPE_ERROR",
        ),
        ("(part \"p\" (shell (circle 5)))", "TYPE_ERROR"),
        ("(part \"p\" (offset (box [1 1 1]) :d 1))", "TYPE_ERROR"),
    ];
    for (source, expected) in cases {
        let failure = failure(source);
        assert_eq!(error_code(&failure), expected, "source: {source}");
        assert_eq!(
            failure.json["errors"][0]["phase"].as_str(),
            Some("compile"),
            "source: {source}"
        );
    }

    // Branches with different kinds stay `Any` and are checked at run time.
    let dynamic = build("(part \"p\" (if true (box [1 1 1]) (circle 5)))");
    assert!((volume(&dynamic) - 1.0).abs() < 1e-9);
    let runtime = failure("(part \"p\" (if false (box [1 1 1]) (circle 5)))");
    assert_eq!(error_code(&runtime), "NOT_A_SOLID");
    assert_eq!(runtime.json["errors"][0]["phase"].as_str(), Some("eval"));
}

#[test]
fn length_and_angle_dimensions_are_checked() {
    let valid = [
        "(part \"p\" (box [1in 2cm 10mm]))",
        "(part \"p\" (cylinder :h 10cm :r 5mm :seg 64))",
        "(part \"p\" (scale 2 (box [10 10 10])))",
        "(part \"p\" (rotate 90 (box [10 10 10])))",
        "(part \"p\" (rotate [90deg 45 0] (box [10 10 10])))",
        "(part \"p\" (move [1cm 2 3] (box [1 1 1])))",
        "(part \"p\" (fillet (box [10 10 10]) :r 2mm :seg 24))",
        "(part \"p\" (ring (box [1 1 1]) :count 4 :radius 2cm :angle 90deg))",
        "(part \"p\" (pattern (box [1 1 1]) :count 2 :step [1cm 0 0]))",
        "(part \"p\" (extrude (circle 5mm) :h 1cm :twist 45deg))",
        "(part \"p\" (revolve (square [5 10]) :angle 360deg))",
        "(part \"p\" (box [(* 2 5mm) 10 10]))",
        "(part \"p\" (box [(* 2mm 5) 10 10]))",
        "(part \"p\" (box [(/ 10mm 2) 10 10]))",
        "(part \"p\" (box [(* 10mm (sin 30)) 10 10]))",
        "(part \"p\" (box [(* 10mm (sin 30deg)) 10 10]))",
        "(part \"p\" (box [(if true 1mm 2mm) 10 10]))",
        "(part \"p\" (box [1 2 3]))",
    ];
    for source in valid {
        build(source);
    }

    let invalid = [
        ("(part \"p\" (box [10deg 20 30]))", "UNIT_MISMATCH"),
        ("(part \"p\" (box [(+ 1mm 2deg) 3 4]))", "UNIT_MISMATCH"),
        (
            "(part \"p\" (move [10deg 0 0] (box [10 10 10])))",
            "UNIT_MISMATCH",
        ),
        (
            "(part \"p\" (rotate [10mm 0 0] (box [10 10 10])))",
            "UNIT_MISMATCH",
        ),
        (
            "(part \"p\" (rotate [90mm 0 0] (box [1 1 1])))",
            "UNIT_MISMATCH",
        ),
        (
            "(part \"p\" (fillet (box [10 10 10]) :r 2deg))",
            "UNIT_MISMATCH",
        ),
        (
            "(part \"p\" (ring (box [1 1 1]) :radius 2deg))",
            "UNIT_MISMATCH",
        ),
        (
            "(part \"p\" (cylinder :h 10mm :r 5mm :seg 64mm))",
            "UNIT_MISMATCH",
        ),
        ("(part \"p\" (scale 2deg (box [2 2 2])))", "UNIT_MISMATCH"),
        (
            "(part \"p\" (extrude (circle 5) :h 2mm :twist 30mm))",
            "UNIT_MISMATCH",
        ),
        (
            "(part \"p\" (assert (> 1mm 1deg)) (box [1 1 1]))",
            "UNIT_MISMATCH",
        ),
        ("(part \"p\" (box [(* 1mm 1mm) 1 1]))", "UNIT_MISMATCH"),
        ("(part \"p\" (box [(/ 1mm 1deg) 1 1]))", "UNIT_MISMATCH"),
        ("(part \"p\" (box [(/ 1mm 2mm) 1 1]))", "UNIT_MISMATCH"),
        (
            "(part \"p\" (box [(if true 1mm 2deg) 1 1]))",
            "UNIT_MISMATCH",
        ),
        ("(part \"p\" (box [(sin 30mm) 1 1]))", "UNIT_MISMATCH"),
    ];
    for (source, expected) in invalid {
        let failure = failure(source);
        assert_eq!(error_code(&failure), expected, "source: {source}");
        assert_eq!(
            failure.json["errors"][0]["phase"].as_str(),
            Some("compile"),
            "source: {source}"
        );
        assert!(
            failure.json["errors"][0]["message"]
                .as_str()
                .is_some_and(|message| message.contains("长度")
                    || message.contains("角度")
                    || message.contains("维度")),
            "source: {source}"
        );
    }
}

#[test]
fn kernel_surface_smoke_tests() {
    for source in [
        "(part \"t\" (torus :r 20 :r2 4 :seg 32))",
        "(part \"p\" (extrude (slice (box [10 10 10]) :z 5) :h 2))",
        "(part \"p\" (extrude (project (box [10 10 10])) :h 2))",
        "(part \"p\" (extrude (offset (square [10 10]) :d 2) :h 5))",
        "(part \"p\" (extrude (pattern (circle 2) :count 3 :step [10 0]) :h 1))",
        "(part \"p\" (extrude (ring (square [2 2]) :count 4 :radius 10) :h 1))",
        "(part \"p\" (extrude (union (square [5 5]) (move [2 2] (square [5 5]))) :h 3))",
        "(part \"p\" (extrude (subtract (square [10 10]) (circle 2)) :h 3))",
        "(part \"p\" (extrude (intersect (square [10 10]) (circle 6)) :h 3))",
    ] {
        let success = build(source);
        assert!(volume(&success) > 0.0, "source: {source}");
    }
}

#[test]
fn engine_accepts_an_injected_kernel() {
    let kernel = lingmo::kernel::default_kernel();
    assert_eq!(kernel.name(), "manifold");
    assert!(kernel.version().starts_with("manifold3d"));

    let engine = Engine::with_kernel(Arc::new(lingmo::kernel::ManifoldKernel));
    let success = engine
        .build(BuildOptions {
            source: Some("(part \"p\" (box [2 3 4]))".to_string()),
            ..Default::default()
        })
        .unwrap();
    assert!((volume(&success) - 24.0).abs() < 1e-9);
    assert_eq!(success.result["kernel"], kernel.version());
}

#[test]
fn value_and_engine_are_send_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Value>();
    assert_send_sync::<Engine>();
    assert_send_sync::<lingmo::model::ModelSuccess>();
}

#[test]
fn incremental_engine_reuses_unaffected_subgraphs() {
    let engine = Engine::new();
    let source = "\
(part \"incremental\"
  (param w 10)
  (union
    (box [w 20 30])
    (move [100 0 0] (cylinder :h 20 :r 5 :seg 32))))";
    let first = engine
        .build(BuildOptions {
            source: Some(source.to_string()),
            ..Default::default()
        })
        .unwrap();
    let second = engine
        .build(BuildOptions {
            source: Some(source.to_string()),
            params: HashMap::from([("w".to_string(), Value::Number(20.0))]),
            ..Default::default()
        })
        .unwrap();
    let first_volume = volume(&first);
    let second_volume = volume(&second);
    assert!(second_volume > first_volume);
    let first_hits = first.result["timing"]["cacheHits"].as_u64().unwrap_or(0);
    let second_hits = second.result["timing"]["cacheHits"].as_u64().unwrap_or(0);
    assert!(
        second_hits > first_hits,
        "a changed parameter should reuse unchanged geometry nodes (first={first_hits}, second={second_hits})"
    );
    assert_eq!(second.result["irVersion"], 2);
}

#[test]
fn mesh_asset_scene_imports_obj_and_keeps_cad_pedestal() {
    use_manifold();
    let source = r##"(part "mesh-scene"
  (scene
    (paint "#1f2937" (cylinder :h 6 :r 55 :seg 32) :material "matte" :name "pedestal")
    (import-obj "examples/assets/robot.obj"
      :name "robot"
      :color "#60a5fa"
      :material "glossy"
      :translate [0 0 6]
      :rotate [0 0 20]
      :scale 1.0)))"##;
    let success = build(source);
    assert!(success.solid.is_none());
    assert_eq!(success.result["model"]["solid"], false);
    assert_eq!(success.result["model"]["parts"][0]["name"], "pedestal");
    assert_eq!(success.result["model"]["parts"][1]["name"], "robot");
    assert_eq!(success.result["model"]["parts"][1]["geometry"], "mesh");
    assert!(success.mesh.colors.is_some());
    assert_eq!(success.part_ranges.len(), 2);
    assert_eq!(
        success
            .part_ranges
            .iter()
            .map(|range| range.index_count)
            .sum::<usize>(),
        success.mesh.indices.len()
    );
    assert!(success
        .mesh
        .material_palette
        .iter()
        .any(|material| material == "glossy"));
    assert!(success.mesh.triangle_count() > 72);
    let warning_codes: Vec<&str> = success.result["model"]["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|warning| warning["code"].as_str())
        .collect();
    assert!(warning_codes.contains(&"MESH_ASSET"));
    assert!(!warning_codes.contains(&"MULTI_BODY"));
    let no_normals = build("(part \"quad\" (import-obj \"examples/assets/quad.obj\"))");
    assert!(no_normals.solid.is_none());
    assert_eq!(no_normals.mesh.triangle_count(), 2);
    assert!(no_normals.mesh.normals.is_some());
    let bad = failure("(part \"bad\" (import-obj \"examples/assets/no-such.obj\"))");
    assert_eq!(error_code(&bad), "LOAD_ERROR");
}

#[test]
fn glb_import_applies_node_transforms() {
    use_manifold();
    let transformed = build("(part \"glb\" (import-glb \"examples/assets/node-transform.glb\"))");
    assert!(transformed.solid.is_none());
    assert_eq!(transformed.mesh.triangle_count(), 2);
    assert_eq!(transformed.mesh.vertex_count(), 6);
    assert!(
        (transformed.result["model"]["metrics"]["size"]["x"]
            .as_f64()
            .unwrap()
            - 20.0)
            .abs()
            < 1e-6
    );
    assert!(
        (transformed.result["model"]["metrics"]["size"]["z"]
            .as_f64()
            .unwrap()
            - 20.0)
            .abs()
            < 1e-6
    );
    let split = build(
        "(part \"split\" (import-glb \"examples/assets/node-transform.glb\" :split true :name \"nodes\"))",
    );
    assert!(split.solid.is_none());
    assert_eq!(split.mesh.triangle_count(), 2);
    let split_parts = split.result["model"]["parts"].as_array().unwrap();
    assert_eq!(split_parts.len(), 2);
    let split_names: Vec<&str> = split_parts
        .iter()
        .filter_map(|part| part["name"].as_str())
        .collect();
    assert!(split_names.contains(&"nodes/plain"));
    assert!(split_names.contains(&"nodes/placed"));
    let robot = build(
        "(part \"robot\" (import-glb \"examples/assets/robot.glb\" :name \"glb-robot\" :color \"#60a5fa\"))",
    );
    assert!(robot.solid.is_none());
    assert_eq!(robot.mesh.triangle_count(), 72);
    let split_robot =
        build("(part \"robot-parts\" (import-glb \"examples/assets/robot.glb\" :split true))");
    let robot_parts = split_robot.result["model"]["parts"].as_array().unwrap();
    assert_eq!(robot_parts.len(), 6);
    let robot_names: Vec<&str> = robot_parts
        .iter()
        .filter_map(|part| part["name"].as_str())
        .collect();
    assert!(robot_names.contains(&"head"));
    assert!(robot_names.contains(&"torso"));
    assert!(robot_names.contains(&"left_arm"));
    assert!(robot_names.contains(&"right_leg"));
    let bad = failure("(part \"bad\" (import-glb \"examples/assets/no-such.glb\"))");
    assert_eq!(error_code(&bad), "LOAD_ERROR");
}

#[test]
fn glb_material_colors_are_preserved_and_overridable() {
    use_manifold();
    let colored = build("(part \"red\" (import-glb \"examples/assets/colored.glb\"))");
    assert_eq!(colored.result["model"]["parts"][0]["color"], "#ff0000");
    assert_eq!(colored.mesh.colors.as_ref().unwrap()[0], [255, 0, 0]);
    let overridden =
        build("(part \"green\" (import-glb \"examples/assets/colored.glb\" :color \"#00ff00\"))");
    assert_eq!(overridden.result["model"]["parts"][0]["color"], "#00ff00");
    assert_eq!(overridden.mesh.colors.as_ref().unwrap()[0], [0, 255, 0]);
    let merged =
        build("(part \"merged\" (import-glb \"examples/assets/colored.glb\" :split true))");
    assert_eq!(merged.mesh.colors.as_ref().unwrap()[0], [255, 0, 0]);
}

#[test]
fn part_transform_edits_mesh_scene() {
    use_manifold();
    let source = r##"(part "robot" (import-obj "examples/assets/robot.obj" :name "robot"))"##;
    let base = build(source);
    let base_min_z = base.result["model"]["metrics"]["boundingBox"]["min"][2]
        .as_f64()
        .unwrap();
    let transformed = build_model(BuildOptions {
        source: Some(source.to_string()),
        part_transforms: HashMap::from([(
            "robot".to_string(),
            PartTransform {
                translate: [0.0, 0.0, 10.0],
                rotate: [0.0, 0.0, 0.0],
                scale: [1.0, 1.0, 1.0],
            },
        )]),
        ..Default::default()
    })
    .unwrap();
    assert_ne!(base.id, transformed.id);
    let moved_min_z = transformed.result["model"]["metrics"]["boundingBox"]["min"][2]
        .as_f64()
        .unwrap();
    assert!((moved_min_z - (base_min_z + 10.0)).abs() < 1e-6);

    let solid_edit = build_model(BuildOptions {
        source: Some("(part \"box\" (paint \"#f00\" (box [10 10 10]) :name \"box\"))".to_string()),
        part_transforms: HashMap::from([("box".to_string(), PartTransform::default())]),
        ..Default::default()
    });
    // A default transform is an identity no-op, so it must still build.
    assert!(solid_edit.is_ok());
    let solid_move = build_model(BuildOptions {
        source: Some("(part \"box\" (paint \"#f00\" (box [10 10 10]) :name \"box\"))".to_string()),
        part_transforms: HashMap::from([(
            "box".to_string(),
            PartTransform {
                translate: [5.0, 0.0, 0.0],
                ..Default::default()
            },
        )]),
        ..Default::default()
    })
    .expect_err("CAD solid page transforms should be rejected");
    assert_eq!(error_code(&solid_move), "EDIT_UNSUPPORTED");
}

#[test]
fn every_example_builds() {
    use_manifold();
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples");
    let entries = std::fs::read_dir(&dir).unwrap();
    let mut count = 0;
    for entry in entries {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("ling") {
            continue;
        }
        let outcome = build_model(BuildOptions {
            source: None,
            file: Some(path.clone()),
            ..Default::default()
        });
        match outcome {
            Ok(success) => {
                assert!(volume(&success) > 0.0, "example {:?} has no volume", path);
                assert_eq!(success.result["ok"], true, "example {:?}", path);
                count += 1;
            }
            Err(failure) => panic!("example {:?} failed: {}", path, failure),
        }
    }
    assert!(count >= 5, "expected at least 5 examples, got {count}");
}

#[test]
fn standard_library_examples_are_available() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples");
    let examples = lingmo::examples::list_examples();
    assert!(examples.iter().any(|e| e.name == "gear"));
    assert!(dir.join("gear.ling").exists());
}

#[test]
fn configurable_gear_through_ling_set_equivalent() {
    let source = "(use \"std\")\n(part \"g\" (param teeth 12) (gear :teeth teeth :r 30))";
    let first = build(source);
    let second = build_params(source, &[("teeth", 16.0)]).unwrap();
    assert_ne!(first.id, second.id);
    assert_ne!(
        first.result["model"]["metrics"]["volume"],
        second.result["model"]["metrics"]["volume"]
    );
    assert_eq!(second.result["model"]["params"][0]["name"], "teeth");
}

#[test]
fn adt_variants_match_and_errors() {
    let rect = build(
        "\
(datatype Shape (Circle r) (Rect w h))
(part \"adt\"
  (define shape (Rect 20 30))
  (match shape
    ((Circle r) (cylinder :h 5 :r r :seg 48))
    ((Rect w h) (box [w h 5]))))",
    );
    assert!((volume(&rect) - 3000.0).abs() < 1e-6);

    let circle = build(
        "\
(datatype Shape (Circle r) (Rect w h))
(part \"adt\"
  (define shape (Circle 10))
  (match shape
    ((Circle r) (cylinder :h 5 :r r :seg 64))
    ((Rect w h) (box [w h 5]))))",
    );
    let circle_volume = volume(&circle);
    assert!(
        (1500.0..1600.0).contains(&circle_volume),
        "circle payload volume {circle_volume}"
    );

    let wildcard = build(
        "\
(datatype Shape (Circle r) (Rect w h))
(part \"adt\"
  (define shape (Circle 3))
  (match shape
    ((Rect w h) (box [w h 1]))
    (_ (box [2 3 4]))))",
    );
    assert!((volume(&wildcard) - 24.0).abs() < 1e-6);

    let fields = build(
        "\
(datatype Boxed (Box x))
(part \"adt\"
  (define value (Box 7))
  (assert (== (variant-tag value) \"Box\"))
  (define n (variant-field value 0))
  (box [n 2 3]))",
    );
    assert!((volume(&fields) - 42.0).abs() < 1e-6);

    let unknown = failure(
        "\
(datatype Shape (Circle r))
(part \"adt\"
  (match (Circle 1)
    ((Rect w) (box [w 1 1]))))",
    );
    assert_eq!(error_code(&unknown), "UNKNOWN_CONSTRUCTOR");

    let arity = failure(
        "\
(datatype Shape (Circle r))
(part \"adt\" (Circle 1 2))",
    );
    assert_eq!(error_code(&arity), "CONSTRUCTOR_ARITY");

    let as_value = failure(
        "\
(datatype Shape (Circle r))
(part \"adt\" Circle)",
    );
    assert_eq!(error_code(&as_value), "CONSTRUCTOR_AS_VALUE");
}

#[test]
fn functions_recursion_and_first_class_errors() {
    let factorial = build(
        "\
(defun fact (n)
  (if (<= n 1) 1 (* n (fact (- n 1)))))
(part \"fact\"
  (box [(fact 5) 1 1]))",
    );
    assert!((volume(&factorial) - 120.0).abs() < 1e-6);

    let first_class = build(
        "\
(defun inc (x) (+ x 1))
(defun apply-twice (f x) (f (f x)))
(part \"first-class\"
  (box [(apply-twice inc 5) 1 1]))",
    );
    assert!((volume(&first_class) - 7.0).abs() < 1e-6);

    let returned = build(
        "\
(defun add1 (x) (+ x 1))
(defun pick () add1)
(part \"returned\"
  (define g (pick))
  (box [(g 9) 1 1]))",
    );
    assert!((volume(&returned) - 10.0).abs() < 1e-6);

    let geometry = build(
        "\
(defun block (w h) (box [w h 2]))
(part \"geometry\" (block 10 20))",
    );
    assert!((volume(&geometry) - 400.0).abs() < 1e-6);

    let captured = build(
        "\
(param w 10)
(defun make () (box [w w 2]))
(part \"captured\" (make))",
    );
    assert!((volume(&captured) - 200.0).abs() < 1e-6);

    let arity = failure(
        "\
(defun f (x) x)
(part \"arity\" (f 1 2))",
    );
    assert_eq!(error_code(&arity), "FUNCTION_ARITY");

    let not_callable = failure(
        "\
(part \"not-callable\" (apply (box [1 1 1]) 1))",
    );
    assert_eq!(error_code(&not_callable), "NOT_CALLABLE");
}

#[test]
fn anonymous_lambdas_and_closures() {
    let captured = build(
        "\
(param w 10)
(define make (lambda (x) (box [w x 2])))
(part \"lambda-captured\" (make 20))",
    );
    assert!((volume(&captured) - 400.0).abs() < 1e-6);

    let passed = build(
        "\
(defun apply-twice (f x) (f (f x)))
(part \"lambda-passed\"
  (box [(apply-twice (lambda (x) (+ x 1)) 5) 1 1]))",
    );
    assert!((volume(&passed) - 7.0).abs() < 1e-6);

    let closure = build(
        "\
(defun make-adder (x) (lambda (y) (+ x y)))
(part \"closure\"
  (define add5 (make-adder 5))
  (box [(add5 7) 1 1]))",
    );
    assert!((volume(&closure) - 12.0).abs() < 1e-6);

    let nested = build(
        "\
(defun make-adder (x)
  (lambda (y) (lambda (z) (+ x y z))))
(part \"nested-closure\"
  (define add5 (make-adder 5))
  (define add7 (add5 2))
  (box [(add7 3) 1 1]))",
    );
    assert!((volume(&nested) - 10.0).abs() < 1e-6);

    let local = build(
        "\
(defun make-scaled (x)
  (define y (* x 2))
  (lambda (z) (+ y z)))
(part \"local-closure\"
  (define add4 (make-scaled 2))
  (box [(add4 1) 1 1]))",
    );
    assert!((volume(&local) - 5.0).abs() < 1e-6);

    let component = build(
        "\
(component adder
  (param base 10)
  (lambda (x) (+ base x)))
(defun make-adder (base) (adder :base base))
(part \"component-closure\"
  (define add5 (make-adder 5))
  (box [(add5 7) 1 1]))",
    );
    assert!((volume(&component) - 12.0).abs() < 1e-6);
}

#[test]
fn function_forward_references_and_mutual_recursion() {
    let forward = build(
        "\
(part \"forward\" (box [(later 5) 1 1]))
(defun later (x) x)",
    );
    assert!((volume(&forward) - 5.0).abs() < 1e-6);

    let mutual = build(
        "\
(defun even (n) (if (== n 0) true (odd (- n 1))))
(defun odd (n) (if (== n 0) false (even (- n 1))))
(part \"mutual\"
  (if (even 10) (box [20 1 1]) (box [10 1 1])))",
    );
    assert!((volume(&mutual) - 20.0).abs() < 1e-6);
}
