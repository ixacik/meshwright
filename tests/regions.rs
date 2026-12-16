use meshwright::{Compiler, compile, parse, render};
use serde_json::{Value, json};
use std::process::Command;

const CORNER: &str = include_str!("../examples/corner.mesh");
const INVALID: &str = include_str!("../examples/failures/penetration.mesh");

#[test]
fn two_authored_edits_update_the_entire_stack_at_each_lod() {
    let revised = CORNER
        .replace("shoulder = 350mm", "shoulder = 380mm")
        .replace("0.89,0.735", "0.86,0.68");
    assert_eq!(
        CORNER
            .lines()
            .zip(revised.lines())
            .filter(|(a, b)| a != b)
            .count(),
        2
    );
    let initial = parse(CORNER).unwrap();
    let edited = parse(&revised).unwrap();
    let a = Compiler::new(&initial).unwrap();
    let b = Compiler::new(&edited).unwrap();
    let mut budget = usize::MAX;
    for lod in 0..=2 {
        let before = a.lod(lod).unwrap();
        let after = b.lod(lod).unwrap();
        assert!(after.triangles < budget);
        budget = after.triangles;
        for scene in [&before, &after] {
            assert!(scene.warnings.is_empty(), "{:?}", scene.warnings);
            assert!(scene.groups.len() > 1);
            let result = &scene.checks[0];
            assert_eq!(result["region"], "lamp");
            assert!(result["max_deviation_mm"].as_f64().unwrap() <= 0.25);
            assert!((result["min_thickness_mm"].as_f64().unwrap() - 3.).abs() < 0.001);
            assert!((result["seal_clearance_mm"].as_f64().unwrap() - 1.).abs() < 0.05);
            for (part, clearance) in [("projector", 14.), ("optic", 12.)] {
                let fit = scene.checks.iter().find(|f| f["part"] == part).unwrap();
                assert!((fit["signed_clearance_mm"].as_f64().unwrap() - clearance).abs() < 0.001);
                assert!(fit["floor_clearance_mm"].as_f64().unwrap() > 0.);
                assert_eq!(fit["penetration_mm"], 0.);
                assert_eq!(scene.parts.contains_key(part), lod < 2);
                if lod == 2 {
                    assert_eq!(fit["stage"], "before_bake");
                }
            }
            if lod == 2 {
                assert!(scene.checks.iter().any(|c| c["baked_into"] == "lamp_floor"
                    && c["covered_texels"].as_u64().unwrap() > 0));
            }
        }
        for kind in ["rim", "wall", "floor", "seal", "cover"] {
            let name = format!("lamp_{kind}");
            assert_eq!(after.parts[&name].parent.as_deref(), Some("fascia"));
            let at = format!("{name}.edge(0.5)");
            assert!(
                before
                    .anchor(&at)
                    .unwrap()
                    .p
                    .distance(after.anchor(&at).unwrap().p)
                    > 0.001,
                "{at}"
            );
        }
        if lod < 2 {
            assert_ne!(before.parts["optic"].frame.p, after.parts["optic"].frame.p);
            assert_eq!(
                before.parts["optic"].mesh.points,
                after.parts["optic"].mesh.points
            );
        }
    }
}

#[test]
fn json_and_language_match_with_forward_reference_and_named_source() {
    let source = r#"asset Window:
    paint = material()
    pupil = cylinder(0.01,0.01).behind(port_cover,[0.5,0.5],4mm).material(paint)
    host = panel([[[-1,-1,0],[1,-1,0]],[[-1,1,0],[1,1,0]]],[0,0,-0.01])
        .region("port",[[0.2,0.2],[0.8,0.2],[0.8,0.8],[0.2,0.8]],0.04,thickness=3mm,cover=paint,floor=paint)
        .split([0.45,0.45],"right",width=3mm).source("controls/17").material(paint)"#;
    let input = json!({"name":"Window","materials":{"paint":{"color":"#ffffff","roughness":0.5}},"parts":[
      {"id":"pupil","material":"paint","form":{"cylinder":{"radius":0.01,"height":0.01}},"behind":{"cover":"port_cover","at":[0.5,0.5],"clearance":0.004}},
      {"id":"host","source":"controls/17","material":"paint","form":{"panel":{"rows":[[[-1,-1,0],[1,-1,0]],[[-1,1,0],[1,1,0]]],"back":[0,0,-0.01]}},
        "regions":[{"name":"port","outline":[[0.2,0.2],[0.8,0.2],[0.8,0.8],[0.2,0.8]],"depth":0.04,"thickness":0.003,"cover":"paint","floor":"paint"}],
        "split":{"gap":[0.45,0.45],"name":"right","width":0.003}}]});
    let a = parse(source).unwrap();
    let b = parse(&input.to_string()).unwrap();
    let left = compile(&a, 0).unwrap();
    let right = compile(&b, 0).unwrap();
    assert_eq!(left.checks, right.checks);
    for (name, p) in &left.parts {
        assert_eq!(p.mesh.points, right.parts[name].mesh.points);
        assert_eq!(p.mesh.triangles, right.parts[name].mesh.triangles);
    }
    let hit = render::pick(&b, &right, [160, 160], 320, 0., 0.).unwrap();
    assert_eq!(hit["id"], "port_cover");
    assert_eq!(hit["source"], "controls/17");
    assert_eq!(hit["design"]["region"], "port");
    assert!(hit["design"]["host_uv"].is_array());
    assert!(hit["design"]["nearest_outline_segment"].is_number());
}

#[test]
fn penetration_and_invalid_mount_do_not_pass_structural_checks() {
    for (text, code) in [
        (INVALID.to_owned(), "E422"),
        (INVALID.replace("24mm", "200mm"), "E421"),
        (INVALID.replace("window_cover", "no_cover"), "E102"),
        (INVALID.replace("y=16mm", "y=-42mm"), "E424"),
    ] {
        let err = compile(&parse(&text).unwrap(), 0).err().unwrap();
        assert!(err.contains(code) && err.contains("reflector"), "{err}");
    }
    let good = INVALID.replace(".offset(y=16mm)", "");
    compile(&parse(&good).unwrap(), 0).unwrap();
    let failure = Command::new(env!("CARGO_BIN_EXE_meshwright"))
        .args(["check", "examples/failures/penetration.mesh"])
        .output()
        .unwrap();
    assert!(!failure.status.success());
    let info: Value = serde_json::from_slice(&failure.stderr).unwrap();
    assert!((info["fit"]["penetration_mm"].as_f64().unwrap() - 4.).abs() < 0.001);
}

#[test]
fn pick_identifies_the_actual_layer_behind_a_cover() {
    let run = |part: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_meshwright"))
            .args([
                "pick",
                "examples/corner.mesh",
                "565",
                "272",
                "--view",
                "examples/views/corner.json",
            ])
            .args(part)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice::<Value>(&result.stdout).unwrap()
    };
    assert_eq!(run(&[])["id"], "lamp_cover");
    let pick = run(&["lamp_floor"]);
    assert_eq!(pick["design"]["host"], "fascia");
    assert_eq!(pick["design"]["region"], "lamp");
    assert!(
        pick["layers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["id"] == "daylight" && m["segment"] == 2)
    );
}

#[test]
fn machine_window_uses_the_same_fit_and_lod_contract() {
    let asset = parse(include_str!("../examples/instrument.mesh")).unwrap();
    let compiler = Compiler::new(&asset).unwrap();
    for level in 0..=2 {
        let scene = compiler.lod(level).unwrap();
        assert!(scene.warnings.is_empty(), "{:?}", scene.warnings);
        assert_eq!(scene.parts.len(), 6);
        assert!(scene.checks[0]["max_deviation_mm"].as_f64().unwrap() < 0.5);
        assert_eq!(scene.parts["scope_floor"].material, "dial");
    }
}

#[test]
fn trimmed_panel_does_not_borrow_normals_from_shallow_return() {
    // At x=0 the return is 45 degrees from the skin and inside the
    // normal smoothing threshold. Only the return should shade as a bevel.
    let asset = parse(
        r##"asset Test:
    paint = material("#FFFEEE",0.3)
    skin = panel([[[0,0,0],[1,0,0]],[[0,0,1],[1,0,1]]],[0.02,-0.02,0])
        .region("hole",[[0.3,0.3],[0.7,0.3],[0.7,0.7],[0.3,0.7]],depth=0.1)
        .material(paint)"##,
    )
    .unwrap();
    let scene = Compiler::new(&asset).unwrap().lod(0).unwrap();
    let mesh = &scene.parts["skin"].mesh;
    let mut matched = 0;
    for (tri, normals) in mesh.triangles.iter().zip(&mesh.normals) {
        if tri.iter().all(|&i| mesh.points[i].y.abs() < 1e-6) {
            for (&i, n) in tri.iter().zip(normals) {
                if mesh.points[i].x > 0.999 {
                    matched += 1;
                    assert!(n.y > 0.99999, "{n:?}");
                }
            }
        }
    }
    assert!(matched > 0);
}
