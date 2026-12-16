use meshwright::{compile, diagnostics, parse, render};
use std::fs;

#[test]
fn planar_seam_has_no_curvature_and_measures_gap() {
    let source = r##"
asset Seam:
    paint = material("#709797",0.3)
    a = box(1,1,1).material(paint)
    b = box(1,1,1).material(paint).offset(x=1.00002)
    c = box(1,1,1).material(paint).offset(z=3)
"##;
    let scene = compile(&parse(source).unwrap(), 0).unwrap();
    let result = diagnostics::inspect(&scene, "a", Some("b")).unwrap();
    assert_eq!(result["curvature"]["max_per_m"], 0.);
    assert_eq!(result["normal_split_edges"], 12);
    assert_eq!(result["curvature_reversals"]["edges"], 0);
    assert_eq!(result["self_intersections"]["triangle_pairs"], 0);
    assert_eq!(result["symmetry"]["max_mm"], 0.);
    let seam = &result["seam"];
    assert_eq!(seam["matched_edges"], 4);
    assert!((seam["max_gap_mm"].as_f64().unwrap() - 0.02).abs() < 0.0001);
    assert_eq!(seam["max_normal_angle_deg"], 0.);
    assert_eq!(seam["max_cross_curvature_delta_per_m"], 0.);
    let result = diagnostics::inspect(&scene, "a", Some("c")).unwrap();
    assert_eq!(result["seam"]["matched_edges"], 0);
    assert!(result["seam"]["max_gap_mm"].is_null());
    assert!(diagnostics::inspect(&scene, "a", Some("a")).is_err());
    assert!(diagnostics::inspect(&scene, "missing", None).is_err());
}

#[test]
fn curvature_uses_metric_units_and_local_symmetry() {
    let source = r##"
asset Test:
    paint = material("#709797",0.3)
    post = cylinder(0.25,1).material(paint).offset(7,3,2).rotate(24,56,17)
    offset = extrude([[0,0],[1,0],[1,1],[0,1]],1).material(paint)
"##;
    let scene = compile(&parse(source).unwrap(), 0).unwrap();
    let result = diagnostics::inspect(&scene, "post", None).unwrap();
    assert!((result["curvature"]["p95_per_m"].as_f64().unwrap() - 4.).abs() < 1e-4);
    assert!(result["symmetry"]["max_mm"].as_f64().unwrap() < 0.001);
    let result = diagnostics::inspect(&scene, "offset", None).unwrap();
    assert_eq!(result["symmetry"]["max_mm"], 1000.);
}

#[test]
fn diagnostic_passes_render_and_validate_arguments() {
    let source = r##"
asset Ring:
    paint = material("#709797",0.3)
    rim = ring(0.5,1,0.3,0.04).material(paint)
"##;
    let asset = parse(source).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let render = |name: &str| render::render(&asset, &scene, 96, 0., 90., name);
    let mut images = std::collections::HashSet::new();
    for pass in [
        "curvature",
        "curvature:10",
        "section",
        "zebra",
        "zebra:90",
        "studio-reflections",
        "studio-reflections:180",
        "glossy-black",
        "silhouette",
    ] {
        let data = render(pass).unwrap();
        let mut reader = png::Decoder::new(data.as_slice()).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size()];
        reader.next_frame(&mut pixels).unwrap();
        assert_ne!(pixels.iter().max(), pixels.iter().min(), "{pass}");
        if pass == "silhouette" {
            assert_eq!(pixels[(48 * 96 + 48) * 3], 255);
            assert_eq!(pixels[(48 * 96 + 78) * 3], 0);
        }
        assert!(images.insert(pixels), "{pass}");
    }
    let file = std::env::temp_dir().join(format!("mw-diag-{}.png", std::process::id()));
    fs::write(&file, render("beauty").unwrap()).unwrap();
    let result = render(&format!("overlay:{}", file.display())).unwrap();
    assert_ne!(result, fs::read(&file).unwrap());
    fs::remove_file(file).unwrap();
    for invalid in [
        "overlay",
        "curvature:0",
        "curvature:NaN",
        "silhouette:1",
        "section:1.1",
        "zebra:inf",
        "studio-reflections:",
    ] {
        assert!(render(invalid).is_err(), "{invalid}");
    }
}

#[test]
fn detects_crossed_tube_and_sloped_panel_join() {
    let source = r##"
asset Test:
    paint = material("#709797",0.3)
    tube = sweep([[-1,0,-1],[1,0,1],[1,0,-1],[-1,0,1]],0.04,0.2).material(paint)
    left = panel([[[-1,0,0],[0,0,0]],[[-1,0,1],[0,0,1]]],[0,-0.05,0]).material(paint)
    right = panel([[[0,0,0],[1,0.2,0]],[[0,0,1],[1,0.2,1]]],[0,-0.05,0]).material(paint)
"##;
    let scene = compile(&parse(source).unwrap(), 0).unwrap();
    let result = diagnostics::inspect(&scene, "tube", None).unwrap();
    assert!(
        result["self_intersections"]["triangle_pairs"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(
        !result["self_intersections"]["examples"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let result = diagnostics::inspect(&scene, "left", Some("right")).unwrap();
    assert_eq!(result["seam"]["matched_edges"], 1);
    let angle = result["seam"]["max_normal_angle_deg"].as_f64().unwrap();
    assert!((angle - 0.2f64.atan().to_degrees()).abs() < 0.001);
}

#[test]
fn command_line_can_inspect_and_render_to_default_folder() {
    use std::process::Command;
    let dir = std::env::temp_dir().join(format!("mw-diag-cli-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("sample.mesh");
    fs::write(&file, r##"
asset Test:
    paint = material("#709797",0.3)
    skin = panel([[[-1,0,0],[0,0,0],[1,0,0]],[[-1,0,1],[0,0,1],[1,0,1]]],[0,-0.05,0]).material(paint)
"##).unwrap();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_meshwright"))
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
    };
    let report = run(&["inspect", "sample.mesh", "--surface", "skin"]);
    assert_eq!(report["surface"], "skin");
    let render = run(&["render", "sample.mesh", "--mode", "zebra:45", "skin"]);
    let output = dir.join(render["output"].as_str().unwrap());
    assert_eq!(output, dir.join("out").join("Test").join("zebra.png"));
    assert_eq!(&fs::read(output).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn explicit_seam_reports_missing_span_and_fails_even_on_contact() {
    let source = include_str!("../examples/failures/seam.mesh");
    let mut asset = parse(source).unwrap();
    assert!(compile(&asset, 0).err().unwrap().contains("E402"));
    asset.checks.clear();
    let scene = compile(&asset, 0).unwrap();
    assert_eq!(scene.groups.len(), 1);
    let seam = diagnostics::inspect_seam(&scene, "left.right", "right.left").unwrap();
    assert_eq!(seam["status"], "partial");
    assert_eq!(seam["measured_length_mm"], 1000.);
    assert_eq!(seam["expected_length_mm"], 2000.);
    assert_eq!(seam["coverage"], 0.5);
    assert_eq!(seam["unmatched_spans"], serde_json::json!([[0.5, 1.]]));
    assert_eq!(seam["max_gap_mm"], 4.);
    assert!(diagnostics::inspect_seam(&scene, "left.right", "right.top").is_err());
    let result = std::process::Command::new(env!("CARGO_BIN_EXE_meshwright"))
        .args(["check", "examples/failures/seam.mesh"])
        .output()
        .unwrap();
    assert!(!result.status.success());
    let error: serde_json::Value = serde_json::from_slice(&result.stderr).unwrap();
    assert!(error["error"].as_str().unwrap().contains("E402"));
    assert_eq!(error["seam"]["unmatched_spans"], seam["unmatched_spans"]);
    let fixed = compile(&parse(&source.replace("4mm", "0")).unwrap(), 0).unwrap();
    let seam = diagnostics::inspect_seam(&fixed, "left.right", "right.left").unwrap();
    assert_eq!(seam["status"], "complete");
    assert_eq!(seam["matched_edges"], 2);
    assert_eq!(seam["coverage"], 1.);
    let detached = diagnostics::inspect_seam(&fixed, "left.left", "right.right").unwrap();
    assert_eq!(detached["status"], "detached");
    assert_eq!(detached["max_gap_mm"], 2000.);
}

#[test]
fn folded_grid_reports_index_world_position_and_debug_image() {
    let dir = std::env::temp_dir().join(format!("mw-diag-fold-{}", std::process::id()));
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_meshwright"))
        .args(["build", "examples/failures/fold.mesh"])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(!output.status.success());
    let result: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    let grid = &result["grid"];
    assert_eq!(grid["part"], "skin");
    assert_eq!(grid["column"], 1);
    assert_eq!(grid["row"], 0);
    assert_eq!(grid["lod"], 0);
    assert!(grid["suggestion"].as_str().is_some_and(|s| !s.is_empty()));
    assert!(
        (grid["world_position"][0].as_f64().unwrap()
            - grid["local_position"][0].as_f64().unwrap()
            - 2.)
            .abs()
            < 1e-6
    );
    let path = dir.join("grid-error.png");
    assert_eq!(result["debug_image"], path.to_str().unwrap());
    assert_eq!(&fs::read(path).unwrap()[..8], b"\x89PNG\r\n\x1a\n");
    assert!(!dir.join("model.glb").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cost_breakdown_counts_reused_vertices_and_shared_textures() {
    let source = r#"
asset Cost:
    lightmap = 512
    m = material(finish="paint", resolution=64)
    body = box(2,1,1).material(m)
    dots = ellipsoid([1mm,1mm,1mm]).radial(4,0.2).material(m)
"#;
    let asset = parse(source).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let cost = diagnostics::costs(&scene);
    let dots = &cost["features"]["dots"];
    assert_eq!(dots["instances"], 4);
    assert_eq!(dots["unique_meshes"], 1);
    assert_eq!(
        dots["vertices"].as_u64().unwrap(),
        dots["stored_vertices"].as_u64().unwrap() * 4
    );
    assert_eq!(cost["total"]["texture_bytes"], 3 * 64 * 64 * 4);
    assert_eq!(cost["materials"]["m"]["triangles"], scene.triangles);
    assert_eq!(cost["review"][0]["feature"], "dots");
    let glb = meshwright::export::glb(&asset, &scene).unwrap();
    let len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let data: serde_json::Value = serde_json::from_slice(&glb[20..20 + len]).unwrap();
    let stored = data["meshes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            let i = m["primitives"][0]["attributes"]["POSITION"]
                .as_u64()
                .unwrap() as usize;
            data["accessors"][i]["count"].as_u64().unwrap()
        })
        .sum::<u64>();
    assert_eq!(cost["total"]["stored_vertices"], stored);
}

#[test]
fn bridge_keeps_nonuniform_boundary_knots_at_all_lods() {
    let source = r#"
asset Mixed:
    m = material()
    a = patch([[[-2,0,1],[-1,0,1]],[[-2,0,-1],[-1,0,-1]]],[0,-0.01,0],resolution=[8,17]).material(m)
    b = patch([[[1,0,1],[2,0,1]],[[1,0,-1],[2,0,-1]]],[0,-0.01,0],resolution=[8,23]).material(m)
    link = bridge(a.right,b.left,[0,-0.01,0]).material(m)
"#;
    for lod in 0..=2 {
        let scene = compile(&parse(source).unwrap(), lod).unwrap();
        let seams = scene.seams();
        assert_eq!(seams.len(), 2);
        for seam in seams {
            assert_eq!(seam["status"], "complete", "{seam}");
            assert_eq!(seam["coverage"], 1.);
            assert!(seam["max_gap_mm"].as_f64().unwrap() < 0.001);
        }
    }
}

#[test]
fn sharp_gaps_report_design_clearance_and_base_derivatives() {
    let source = r#"
asset Gap:
    m=material()
    a=patch([[[-1,0,1],[0,0,1]],[[-1,0,-1],[0,0,-1]]],[0,-5mm,0],resolution=[16,16]).material(m)
    b=patch([[[3mm,0,1],[1,0.2,1]],[[3mm,0,-1],[1,0.2,-1]]],[0,-5mm,0],resolution=[24,24])
        .join("left",a.right,"G0",gap=3mm, sharp=true, span=[0.25,0.75]).material(m)
"#;
    let asset = parse(source).unwrap();
    for lod in 0..=2 {
        let scene = compile(&asset, lod).unwrap();
        let seam = diagnostics::inspect_seam(&scene, "a.right", "b.left").unwrap();
        assert_eq!(seam["status"], "complete", "{seam}");
        assert_eq!(seam["continuity_exempt"], true);
        assert_eq!(seam["measured_length_mm"], 1000.);
        assert_eq!(seam["base_curvature"]["samples"], 17);
        assert_eq!(
            seam["base_curvature"]["max_cross_curvature_delta_per_m"],
            0.
        );
        assert!(seam["max_facet_angle_deg"].as_f64().unwrap() > 10.);
        assert!(seam["max_gap_error_mm"].as_f64().unwrap() < 0.001);
        assert_eq!(seam["design_gap_mm"], 3.);
    }
}

#[test]
fn moved_declared_seam_surfaces_in_regular_warnings() {
    let asset = parse(
        r#"
asset Drift:
    m=material()
    a=patch([[[-1,0,1],[0,0,1]],[[-1,0,-1],[0,0,-1]]],[0,-5mm,0]).material(m)
    b=surface(front=[[0,0,1],[1,0,1]],rear=[[0,0,-1],[1,0,-1]],
        left=a.right,right=[[1,0,1],[1,0,-1]],back=[0,-5mm,0]).material(m).offset(y=2mm)
"#,
    )
    .unwrap();
    let scene = compile(&asset, 1).unwrap();
    assert!(scene.warnings.iter().any(|w| w.contains("W404")));
    let seam = &scene.seams()[0];
    assert_eq!(seam["status"], "detached");
    assert_eq!(seam["matched_edges"], 0);
    assert_eq!(seam["max_gap_mm"], 2.);
    assert_eq!(seam["unmatched_spans"], serde_json::json!([[0., 1.]]));
}

#[test]
fn world_dust_splits_stored_meshes_only_when_needed() {
    let source = r#"
asset Dust:
    m=material(dust=0.6)
    body=box(1,1,1).material(m)
    dots=cylinder(0.02,0.01).attach(body.side(0,0.5)).radial(4,0.2).material(m)
"#;
    for (dust, count) in [("0.6", 4), ("0", 1)] {
        let scene = compile(&parse(&source.replace("0.6", dust)).unwrap(), 0).unwrap();
        assert_eq!(
            diagnostics::costs(&scene)["features"]["dots"]["unique_meshes"],
            count
        );
    }
}

#[test]
fn json_edge_check_enforces_physical_gap_at_each_lod() {
    let source = r##"{
        "name":"Clearance","materials":{"m":{"color":"#999999","roughness":0.4}},
        "parts":[
          {"id":"a","material":"m","form":{"patch":{"rows":[[[-1,0,1],[0,0,1]],[[-1,0,-1],[0,0,-1]]],"back":[0,-0.01,0]}}},
          {"id":"b","material":"m","offset":[0.003,0,0],"form":{"patch":{"rows":[[[0,0,1],[1,0,1]],[[0,0,-1],[1,0,-1]]],"back":[0,-0.01,0]}}}
        ],
        "checks":[{"from":"a.right","to":"b.left","distance":0.003,"tolerance":0.00005}]
    }"##;
    let mut asset = parse(source).unwrap();
    for lod in 0..=2 {
        let scene = compile(&asset, lod).unwrap();
        assert_eq!(scene.checks[0]["coverage"], 1.);
        assert_eq!(scene.checks[0]["design_gap_mm"], 3.);
    }
    asset.parts[1].offset.x += 0.0001;
    assert!(compile(&asset, 0).err().unwrap().contains("E402"));
}

#[test]
fn detects_crossed_gap_between_regular_samples() {
    let source = r#"
asset Crossing:
    m=material()
    a=panel([[[-1,0,1],[0,0,1]],[[-1,0,-1],[0,0,-1]]],[0,-5mm,0]).material(m)
    b=panel([[[-1mm,0,1],[1,0,1]],[[3mm,0,-1],[1,0,-1]]],[0,-5mm,0]).material(m)
    check(a.right,b.left,distance=2mm,tolerance=1.1mm)
"#;
    let err = compile(&parse(source).unwrap(), 0).err().unwrap();
    let data = diagnostics::error_report(&err, std::path::Path::new("."));
    assert_eq!(data["seam"]["status"], "detached");
    assert!(data["seam"]["min_gap_mm"].as_f64().unwrap() < 1e-5);
    assert!(
        (data["seam"]["worst_gap_error_position"][2]
            .as_f64()
            .unwrap()
            - 0.5)
            .abs()
            < 1e-5
    );
}
