use glam::Vec3;
use meshwright::{Scene, compile, parse};
use serde_json::json;

fn build(text: &str, lod: u8) -> Result<Scene, String> {
    compile(&parse(text)?, lod)
}

#[test]
fn one_edit_moves_shoulder_and_keeps_shared_highlight() {
    let source = include_str!("../examples/shoulder.mesh");
    for lod in 0..=2 {
        let mut original = None;
        for width in ["710mm", "740mm"] {
            let scene = build(&source.replace("710mm", width), lod).unwrap();
            let report = scene.report();
            let seam = &report["seams"][0];
            assert_eq!(seam["status"], "complete");
            assert_eq!(seam["matched_edges"], 80 >> lod);
            assert_eq!(seam["coverage"], 1.);
            assert_eq!(seam["base_curvature"]["samples"], 17);
            assert_eq!(
                seam["base_curvature"]["max_cross_curvature_delta_per_m"],
                0.
            );
            assert_eq!(seam["max_gap_mm"], 0.);
            assert!(seam["max_normal_angle_deg"].as_f64().unwrap() < 0.01);
            let x = scene.anchor("fender.surface(0.5,0.5)").unwrap().p.x;
            if let Some(first) = original {
                assert!(f32::abs(x - first - 0.03) < 1e-5);
            }
            original = Some(x);
        }
    }
}

const JOIN: &str = r#"asset Joint:
    paint = material()
    a = patch([[[-1,0,1],[0,0,1]],[[-1,0,-1],[0,0,-1]]],[0,-1cm,0],resolution=[24,32]).material(paint)
    b = patch([[[0.01,0.02,1],[1,0,1]],[[0.01,0.02,-1],[1,0,-1]]],[0,-1cm,0],resolution=[32,20])
        .join("left",a.right,"G2").material(paint)"#;

#[test]
fn mismatched_counts_align_and_deliberate_gap_survives() {
    for lod in 0..=2 {
        let scene = build(JOIN, lod).unwrap();
        let report = scene.report();
        assert_eq!(report["seams"][0]["matched_edges"], 32 >> lod);
        for (u, gap) in [(0., 0.), (0.5, 0.), (1., 0.)] {
            let at = scene.anchor(&format!("b.surface(0,{u})")).unwrap();
            assert!(at.p.abs_diff_eq(Vec3::new(gap, 0., 1. - 2. * u), 1e-6));
            assert!(at.normal().abs_diff_eq(Vec3::Y, 1e-6));
        }
        let scene = build(
            &JOIN.replace("\"G2\"", "\"G0\",gap=3mm,sharp=true,span=[0.25,0.75]"),
            lod,
        )
        .unwrap();
        assert!(
            scene
                .anchor("b.surface(0,0.5)")
                .unwrap()
                .p
                .abs_diff_eq(Vec3::X * 0.003, 1e-6)
        );
        assert!(scene.anchor("b.surface(0,0)").unwrap().p.y > 0.019);
        let report = scene.report();
        assert_eq!(report["seams"][0]["continuity_exempt"], true);
        assert!(report["seams"][0]["max_gap_error_mm"].as_f64().unwrap() < 0.001);
    }
    for (old, new, msg) in [
        ("a.right", "a.left", "faces back"),
        ("a.right", "b.left", "cycle"),
        ("\"G2\"", "\"G2\",span=[0.51,0.52]", "no complete edge"),
        ("\"G2\"", "\"G2\",span=[0.7,0.1]", "increasing"),
        (".join(", ".join(\"left\",a.right).join(", "overlap"),
        (".join(", ".offset(x=0.1).join(", "world coordinates"),
    ] {
        let e = build(&JOIN.replace(old, new), 0).err().unwrap();
        assert!(e.contains(msg), "{e}");
    }
}

#[test]
fn json_normal_thickness_and_fold_diagnostics() {
    let mut asset = json!({"name":"Offset","materials":{"m":{"color":"#FFFFFE","roughness":0.2}},
    "parts":[{"id":"test","material":"m","form":{"patch":{
        "rows":[[[0,0,1],[1,1,1]],[[0,0,0],[1,1,0]]],"resolution":[16,8],
        "normal_offset":true, "back":[0,-0.01,0]
    }}}]});
    let scene = build(&asset.to_string(), 0).unwrap();
    let pts = &scene.parts["test"].mesh.points;
    assert!(
        (pts[0] - pts[pts.len() / 2]).abs_diff_eq(Vec3::new(-1., 1., 0.).normalize() * 0.01, 1e-6)
    );
    let patch = &mut asset["parts"][0]["form"]["patch"];
    patch["rows"] = json!([
        [[-1, 0, 1], [0, 1, 1], [1, 0, 1]],
        [[-1, 0, 0], [0, 1, 0], [1, 0, 0]]
    ]);
    patch["back"] = json!([0, -1, 0]);
    let e = build(&asset.to_string(), 0).err().unwrap();
    assert!(
        e.contains("normal offset folds") && e.contains("column") && e.contains("row"),
        "{e}"
    );
}

#[test]
fn metric_strokes_keep_width_and_locks_hold_the_cage() {
    for w in [1., 2.] {
        let asset = json!({"name":"Stroke","materials":{"m":{"color":"#FFFFFE","roughness":0.2}},
        "parts":[{"id":"test","material":"m","form":{"patch":{
            "rows":[[[0,0,1],[w,0,1]],[[0,0,0],[w,0,0]]],"resolution":[80,16],
            "back":[0,-0.01,0],
            "features":[{"groove":{"path":[[0.5,0],[0.5,1]],"width":0.1,"depth":0.01,"metric":true,"until_lod":0}}],
            "locks":[{"path":[[0,0],[1,0]],"width":0.1,"metric":true}]
        }}}]});
        let scene = build(&asset.to_string(), 0).unwrap();
        let sample = |s: &Scene, x: f32, v: f32| {
            s.anchor(&format!("test.surface({},{v})", 0.5 + x / w))
                .unwrap()
                .p
                .y
        };
        assert!(sample(&scene, 0., 0.).abs() < 1e-6);
        assert!((sample(&scene, 0., 0.5) + 0.01).abs() < 1e-6);
        assert!((sample(&scene, 0.05, 0.5) + 0.005).abs() < 1e-6);
        assert!(sample(&scene, 0.1, 0.5).abs() < 1e-6);
        assert!(sample(&build(&asset.to_string(), 1).unwrap(), 0., 0.5).abs() < 1e-6);
    }
}

#[test]
fn screen_budget_reduces_grid_while_limiting_surface_error() {
    let src = r#"asset Lods:
    paint = material()
    test = patch([[[0,0,1],[0.5,0.15,1],[1,0,1]],[[0,0,0],[0.5,0.15,0],[1,0,0]]],[0,-1cm,0],resolution=[64,32])
        .screen(0.5,[1,5,20],1080,60deg).material(paint)"#;
    let reference = build(&src.replace(".screen(0.5,[1,5,20],1080,60deg)", ""), 0).unwrap();
    let mut previous = usize::MAX;
    for (lod, d) in [1., 5., 20.].into_iter().enumerate() {
        let scene = build(src, lod as u8).unwrap();
        assert!(scene.triangles < previous);
        previous = scene.triangles;
        for i in 0..=64 {
            let key = format!("test.surface({},0.5)", i as f32 / 64.);
            let err = scene
                .anchor(&key)
                .unwrap()
                .p
                .distance(reference.anchor(&key).unwrap().p);
            assert!(err <= d * 30f32.to_radians().tan() / 1080. + 1e-6);
        }
    }
}

#[test]
fn trimmed_panel_keeps_the_named_edge() {
    let source = JOIN.replace(
        ".join(",
        r#".region("slot",[[0.42,0.42],[0.68,0.43],[0.65,0.58],[0.4,0.55]],0).join("#,
    );
    for lod in 0..=2 {
        let scene = build(&source, lod).unwrap();
        assert!(scene.anchor("b.surface(0.5,0.5)").is_err());
        assert_eq!(scene.report()["seams"][0]["coverage"], 1.);
    }
}

#[test]
fn json_join_compares_analytic_cage_curvature_before_sculpting() {
    // At the middle knot of a natural cubic through heights [0,1,0],
    // with unit X spacing, the normal curvature of the extrusion is -3/m.
    let curved = json!({
        "rows":[[[-1,0,1],[0,1,1],[1,0,1]],[[-1,0,0],[0,1,0],[1,0,0]]],
        "back":[0,-0.01,0],"span":[[0,0],[0.5,1]]
    });
    let flat = json!({
        "rows":[[[0,1,1],[1,1,1]],[[0,1,0],[1,1,0]]],
        "back":[0,-0.01,0],
        "joins":[{"edge":"left","target":"a.right","continuity":"G0"}]
    });
    let asset = json!({"name":"Curved","materials":{"m":{"color":"#FFFFFE","roughness":0.2}},
        "parts":[{"id":"a","material":"m","form":{"patch":curved}},
                 {"id":"b","material":"m","form":{"patch":flat}}]});
    let scene = build(&asset.to_string(), 0).unwrap();
    let report = scene.report();
    let base = &report["seams"][0]["base_curvature"];
    assert_eq!(base["samples"], 17);
    assert!((base["max_cross_curvature_delta_per_m"].as_f64().unwrap() - 3.).abs() < 1e-6);
}

#[test]
fn flare_and_spoiler_edits_preserve_protected_boundaries() {
    for (source, initial, changed, id, affected, axis, mm) in [
        (
            include_str!("../examples/arch.mesh"),
            "flare = 11mm",
            "flare = 23mm",
            "quarter",
            "0.5,0.28",
            2,
            12.,
        ),
        (
            include_str!("../examples/spoiler.mesh"),
            "kick = 36mm",
            "kick = 72mm",
            "roof",
            "0.5,1",
            1,
            36.,
        ),
    ] {
        for lod in 0..=2 {
            let a = build(source, lod).unwrap();
            let b = build(&source.replace(initial, changed), lod).unwrap();
            for scene in [&a, &b] {
                assert!(scene.warnings.is_empty());
                assert_eq!(scene.parts.len(), 1);
            }
            for i in 0..=24 {
                let key = format!("{id}.surface({},0)", i as f32 / 24.);
                assert!(
                    a.anchor(&key)
                        .unwrap()
                        .p
                        .distance(b.anchor(&key).unwrap().p)
                        < 1e-6
                );
            }
            let key = format!("{id}.surface({affected})");
            let delta = 1000. * (b.anchor(&key).unwrap().p[axis] - a.anchor(&key).unwrap().p[axis]);
            assert!(
                (delta - mm).abs() < 0.5,
                "{key} LOD {lod}: measured {delta} mm"
            );
        }
    }
}
