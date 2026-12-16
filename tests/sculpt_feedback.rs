use glam::Vec3;
use meshwright::{Scene, compile, parse, warnings};
use serde_json::json;

fn part(ops: &str, lod: u8) -> Result<Scene, String> {
    let source =
        format!("asset ChairArm:\n    oak = material()\n    pad = box(2,1,2){ops}.material(oak)\n");
    compile(&parse(&source)?, lod)
}

#[test]
fn no_hit_is_actionable_without_changing_geometry() {
    let base = part("", 0).unwrap();
    let unchanged = warnings::explain(&base, "W303", None).unwrap();
    assert_eq!(unchanged["checked"], 0);
    for brush in [
        ".sculpt([0.3,1,0.2],0.08,[0,0.02,0])",
        ".sculpt([0.3,5,0.2],0.08,[0,0.02,0],samples=4)",
        ".sculpt([0.3,1,0.2],0.08,[0,0,0],samples=4)",
    ] {
        let scene = part(brush, 0).unwrap();
        assert_eq!(
            scene.parts["pad"].mesh.points,
            base.parts["pad"].mesh.points
        );
        assert!(
            scene
                .warnings
                .iter()
                .any(|w| w.starts_with("W303 pad sculpt 1"))
        );
        let result = warnings::explain(&scene, "W303", Some("pad")).unwrap();
        assert_eq!(result["missed"], 1);
        assert_eq!(result["checked"], 1);
        assert_eq!(result["flagged"], true);
        let row = &result["sculpts"][0];
        assert_eq!(row["moved_vertices"], 0);
        assert_eq!(row["affected_faces"], 0);
        assert_eq!(row["added_vertices"], 0);
        assert_eq!(row["moved_bounds"], json!(null));
        assert_eq!(row["witnesses"], json!([]));
        assert!(warnings::explain(&scene, "W303", Some("unknown")).is_err());
    }
}

#[test]
fn ellipsoid_hits_face_interior_and_keeps_welds_uvs_and_untouched_side() {
    let brush = ".sculpt([0.3,1,0.2],[0.2,0.1,0.12],[0,-0.02,0],samples=4)";
    let input = json!({"name":"ChairArm","materials":{"oak":{"color":"#999999","roughness":0.5}},
        "parts":[{"id":"pad","material":"oak","form":{"box":{"width":2,"height":1,"depth":2}},
        "modifiers":[{"sculpt":{"center":[0.3,1,0.2],"radius":[0.2,0.1,0.12],"delta":[0,-0.02,0],"samples":4}}]}]});
    let asset = parse(&input.to_string()).unwrap();
    for lod in 0..=2 {
        let base = part("", lod).unwrap();
        let authored = part(brush, lod).unwrap();
        let parsed = compile(&asset, lod).unwrap();
        let pad = &authored.parts["pad"].mesh;
        let other = &parsed.parts["pad"].mesh;
        let old = &base.parts["pad"].mesh;
        assert_eq!(pad.points, other.points);
        assert_eq!(pad.triangles, other.triangles);
        assert_eq!(pad.uv, other.uv);
        assert_eq!(pad.points[..old.points.len()], old.points);
        assert_eq!(
            pad.points.iter().filter(|p| p.y == 0.).count(),
            old.points.iter().filter(|p| p.y == 0.).count()
        );
        assert!(pad.tangents.iter().flatten().all(|t| t.is_finite()));
        assert!(pad.normals.iter().flatten().all(|n| n.is_normalized()));
        let report = warnings::explain(&authored, "W303", None).unwrap();
        assert_eq!(report["flagged"], false);
        assert_eq!(report["sculpts"], authored.report()["sculpts"]);
        let row = &report["sculpts"][0];
        assert_eq!(row["part"], "pad");
        assert_eq!(row["vertices_before"], old.points.len());
        assert_eq!(row["vertices_after"], pad.points.len());
        let added = pad.points.len() - old.points.len();
        assert_eq!(row["added_vertices"], added);
        assert_eq!(pad.triangles.len(), old.triangles.len() + 2 * added);
        assert!(
            added < 2000,
            "local refinement should avoid global subdivision"
        );
        let target = Vec3::new(0.3, 1., 0.2);
        let touched = |p: Vec3| ((p.with_y(1.) - target) / Vec3::new(0.2, 0.1, 0.12)).length() < 1.;
        let moved = pad
            .points
            .iter()
            .filter(|&&p| touched(p) && p.y < 1. && p.y > 0.95)
            .count();
        assert!(moved > 30);
        assert_eq!(row["moved_vertices"], moved);
        let peak = row["max_displacement_mm"].as_f64().unwrap();
        assert!((18.0..20.001).contains(&peak));
        let witnesses = row["witnesses"].as_array().unwrap();
        assert!(!witnesses.is_empty() && witnesses.len() <= 64);
        assert!(
            witnesses
                .iter()
                .any(|w| ((1. - w["after"][1].as_f64().unwrap()) * 1000. - peak).abs() < 1e-4)
        );
        for w in witnesses {
            assert_eq!(w["before"][1], 1.0);
            let vertex = w["vertex"].as_u64().unwrap() as usize;
            assert_eq!(w["after"], json!(pad.points[vertex]));
        }
    }
}

#[test]
fn history_survives_subdivision_and_warm_compile() {
    let source = "asset ChairArm:\n    oak = material()\n    pad = box(2,1,2)
        .sculpt([0.3,1,0.2],0.08,[0,-0.01,0])
        .refine(1)
        .sculpt([0.3,1,0.2],0.08,[0,-0.01,0],samples=3)
        .material(oak)\n";
    let asset = parse(source).unwrap();
    let mut cache = meshwright::CompileCache::default();
    let first = cache.compile(&asset, 0).unwrap();
    let second = cache.compile(&asset, 0).unwrap();
    assert_eq!(cache.reused(), 1);
    assert_eq!(first.warnings, second.warnings);
    assert_eq!(first.sculpts(), second.sculpts());
    let data = first.sculpts();
    assert_eq!(data.len(), 2);
    assert_eq!(data[0]["final_shape"], false);
    assert_eq!(data[0]["moved_vertices"], 0);
    assert_eq!(data[1]["final_shape"], true);
    assert!(data[1]["moved_vertices"].as_u64().unwrap() > 0);
    assert_eq!(data[1]["stroke"], 2);
}

#[test]
fn reject_invalid_density_and_unresolvable_sampling() {
    for s in ["0", "17", "1.5"] {
        assert!(part(&format!(".sculpt([0,1,0],0.3,[0,-0.01,0],samples={s})"), 0).is_err());
    }
    let unresolved = part(".sculpt([0,1,0],0.000001,[0,-0.0000001,0],samples=4)", 0);
    assert!(unresolved.err().unwrap().contains("16 passes"));
}

#[test]
fn cross_sections_compare_measured_heights_on_all_local_axes() {
    for (brush, axis, original) in [
        ("[1,0.5,0],0.2,[0.02,0,0]", "x", 1.0),
        ("[0,1,0],0.2,[0,0.02,0]", "y", 1.0),
        ("[0,0.5,1],0.2,[0,0,0.02]", "z", 1.0),
    ] {
        let scene = part(&format!(".sculpt({brush},samples=4)"), 0).unwrap();
        let data = scene.sculpts();
        let sections = data[0]["sections"].as_array().unwrap();
        assert_eq!(sections.len(), 2);
        assert_ne!(sections[0]["axis"], sections[1]["axis"]);
        for section in sections {
            assert_ne!(section["axis"], axis);
            assert_eq!(section["height"], axis);
            let before = section["before"].as_array().unwrap();
            let after = section["after"].as_array().unwrap();
            assert_eq!(before.len(), 33);
            assert_eq!(after.len(), 33);
            assert!(before.iter().all(|h| h.as_f64() == Some(original)));
            assert!((after[16].as_f64().unwrap() - original - 0.02).abs() < 1e-5);
            assert!(after[8].as_f64().unwrap() > original);
            assert!(after[8].as_f64().unwrap() < after[16].as_f64().unwrap());
        }
    }

    // A missed stroke must draw coincident profiles even when its intended
    // displacement is large. An off-surface brush returns two empty profiles.
    for y in [1.0, 1.3] {
        let scene = part(&format!(".sculpt([0.3,{y},0.2],0.08,[0,-0.5,0])"), 0).unwrap();
        let data = scene.sculpts();
        for section in data[0]["sections"].as_array().unwrap() {
            assert_eq!(section["before"], section["after"]);
            assert_eq!(section["before"][16].is_null(), y > 1.);
        }
    }
}

#[test]
fn material_edits_cannot_change_reported_profiles() {
    let source = |color: &str| {
        format!(
            r##"asset ChairArm:
    oak = material("{color}",0.4)
    pad = box(2,1,2).sculpt([0.3,1,0.2],0.2,[0,-0.02,0],samples=3).material(oak)
"##
        )
    };
    let mut cache = meshwright::CompileCache::default();
    let first = cache
        .compile(&parse(&source("#333333")).unwrap(), 0)
        .unwrap();
    let second = cache
        .compile(&parse(&source("#FDEDCB")).unwrap(), 0)
        .unwrap();
    assert_eq!(
        first.sculpts()[0]["sections"],
        second.sculpts()[0]["sections"]
    );
}

#[test]
fn requested_strokes_distinguish_small_missing_and_effective_edits() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("mw-stroke-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let source = "asset ChairArm:\n    oak=material()\n    pad=box(2,1,2).sculpt([0,1,0],0.2,[0,-0.01,0],samples=3).material(oak)";
    let asset = parse(source).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let plan = root.join("plan.json");
    let run = |threshold, stroke| {
        fs::write(&plan,json!({"sculpts":[{"part":"pad","stroke":stroke,"min_displacement":threshold,"min_vertices":4}]}).to_string()).unwrap();
        meshwright::review::run(&asset, &scene, 0, Some(&plan), &root).unwrap()
    };
    assert_eq!(run(0.008, 1)["state"], "passed");
    assert_eq!(run(0.012, 1)["state"], "failed");
    assert_eq!(run(0.008, 2)["state"], "unchecked");
    fs::remove_dir_all(root).unwrap();
}
