use glam::Vec3;
use meshwright::{Scene, compile, parse};
use serde_json::json;

fn build(text: &str, lod: u8) -> Result<Scene, String> {
    compile(&parse(text)?, lod)
}

const SOURCE: &str = include_str!("../examples/network.mesh");

#[test]
fn edits_to_either_family_survive_interpolation_and_final_join() {
    for lod in 0..=2 {
        for (crown, width) in [(155, 720), (174, 740)] {
            let text = SOURCE
                .replace("155mm", &format!("{crown}mm"))
                .replace("720mm", &format!("{width}mm"));
            let scene = build(&text, lod).unwrap();
            let at = |s| scene.anchor(s).unwrap().p;
            for (key, xyz) in [
                ("bonnet.surface(0,0.25)", [0, 82, 280]),
                ("bonnet.surface(0.5,0.5)", [171, 118, 5]),
                ("fender.surface(0.5,0.5)", [541, crown, -9]),
                ("fender.surface(1,0.5)", [width, 108, -19]),
            ] {
                assert!(at(key).abs_diff_eq(Vec3::from_array(xyz.map(|n| n as f32 * 0.001)), 1e-6));
            }
            let seam = &scene.seams()[0];
            assert_eq!(seam["base_curvature"]["samples"], 17);
            assert_eq!(
                seam["base_curvature"]["max_cross_curvature_delta_per_m"],
                0.
            );
            let check = &seam["continuity_check"];
            assert_eq!(check["passed"], true);
            assert_eq!(check["enforced"], true);
            assert_eq!(check["samples"], 1 + (64 >> lod));
        }
    }
}

#[test]
fn misses_have_guide_indices_or_can_follow_a_driving_family() {
    let source = SOURCE.replace("axle = [p01,", "axle = [[0,143mm,10mm],");
    let e = build(&source, 0).err().unwrap();
    assert!(
        e.contains("longitudinal[0]")
            && e.contains("transverse[1]")
            && e.contains("20.000")
            && e.contains("'axle' (input:"),
        "{e}"
    );
    for (family, y) in [("longitudinal", 0.123), ("transverse", 0.143)] {
        let text = source.replace("back=[", &format!("reconcile=\"{family}\",back=["));
        let scene = build(&text, 0).unwrap();
        assert!((scene.anchor("bonnet.surface(0,0.5)").unwrap().p.y - y).abs() < 1e-6);
    }
}

#[test]
fn json_network_validates_curve_sizes_and_mirrors_unequal_knots() {
    let mut asset = json!({"name":"Mirror","materials":{"m":{"color":"#FFFFFE","roughness":0.2}},
    "parts":[{"id":"test","material":"m","form":{"patch":{
        "back":[0,-0.01,0],"symmetry":true,"resolution":[16,16],
        "network":{
            "longitudinal":[[[-1,0,1],[-1,0,-1]],[[1,0,1],[1,0.2,0],[1,0,-1]]],
            "transverse":[[[-1,0,1],[1,0,1]],[[-1,0,-1],[1,0,-1]]]
        }
    }}}]});
    for mode in ["G0", "G1", "G2"] {
        asset["parts"][0]["form"]["patch"]["continuity"] = json!(mode);
        let scene = build(&asset.to_string(), 0).unwrap();
        for x in ["0", "1"] {
            let p = scene.anchor(&format!("test.surface({x},0.5)")).unwrap().p;
            assert!((p.y - 0.1).abs() < 1e-6);
        }
    }
    asset["parts"][0]["form"]["patch"]["network"]["transverse"][0] = json!([]);
    assert!(
        build(&asset.to_string(), 0)
            .err()
            .unwrap()
            .contains("landmarks")
    );
}

#[test]
fn final_skin_checks_are_independent_of_copied_shading_normals() {
    let source = r#"asset Test:
    p = material()
    a = patch([[[-1,0,1],[0,0,1]],[[-1,0,-1],[0,0,-1]]],[0,-1cm,0],resolution=[24,32]).material(p)
    b = patch([[[0.01,0.02,1],[1,0,1]],[[0.01,0.02,-1],[1,0,-1]]],[0,-1cm,0],resolution=[16,20])
        .join("left",a.right,"G2",enforce=false,curvature=0.01).material(p)"#;
    let scene = build(source, 0).unwrap();
    let seam = &scene.seams()[0];
    assert_eq!(seam["max_normal_angle_deg"], 0.);
    assert_eq!(seam["continuity_check"]["passed"], false);
    assert!(scene.warnings.iter().any(|w| w.contains("W405")));
    for mode in ["G0", "G1", "G2"] {
        let enforced = source.replace("false", "true").replace("G2", mode);
        for lod in 0..=2 {
            let scene = build(&enforced, lod).unwrap();
            assert_eq!(scene.seams()[0]["continuity_check"]["passed"], true);
        }
    }
    let partial = source
        .replace("false", "true")
        .replace("curvature=0.01", "span=[0.1,0.9]");
    assert!(build(&partial, 0).err().unwrap().contains("seam"));
}

#[test]
fn post_trim_and_adaptive_sampling_reverify_smooth_edges() {
    let source = SOURCE
        .replace(
            ").material(paint)",
            ").screen(0.8,[1,3,7],1080,55deg).material(paint)",
        )
        .replace(
            ".join(",
            r#".region("slot",[[0.45,0.42],[0.68,0.43],[0.65,0.58],[0.4,0.55]],0).join("#,
        );
    for lod in 0..=2 {
        let scene = build(&source, lod).unwrap();
        assert!(scene.anchor("fender.surface(0.5,0.5)").is_err());
        let seam = &scene.seams()[0];
        assert_eq!(seam["status"], "complete");
        assert_eq!(seam["continuity_check"]["passed"], true);
    }
}

#[test]
fn picking_a_component_span_names_the_original_design_curves() {
    let asset = parse(SOURCE).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let hit = meshwright::render::pick(&asset, &scene, [128, 128], 256, 0., 90.).unwrap();
    let guides = &hit["design"]["patch"]["nearest_guides"];
    for (family, name) in [("longitudinal", "crease"), ("transverse", "axle")] {
        let line = SOURCE
            .lines()
            .position(|s| s.trim().starts_with(&format!("{name} =")))
            .unwrap()
            + 1;
        assert_eq!(guides[family]["declaration"]["name"], name, "{hit}");
        assert_eq!(
            guides[family]["declaration"]["source"],
            format!("input:{line}")
        );
    }
}
