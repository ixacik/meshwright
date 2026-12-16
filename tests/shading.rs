use glam::Vec3;
use meshwright::{CompileCache, Mesh, Scene, compile, parse, warnings};

fn bevel(mode: &str, lod: u8) -> Scene {
    let source = format!(
        r#"asset Deck:
    m = material()
    top = loft([[0,356mm,248mm,14mm],[4mm,356mm,248mm,14mm],
        [4.1mm,355.8mm,247.8mm,13.9mm]]).material(m){mode}
"#
    );
    compile(&parse(&source).unwrap(), lod).unwrap()
}

fn max_top_error(mesh: &Mesh) -> f32 {
    let top = mesh.bounds()[1].y;
    mesh.triangles
        .iter()
        .zip(&mesh.normals)
        .filter(|(t, _)| t.iter().all(|&i| (mesh.points[i].y - top).abs() < 1e-8))
        .flat_map(|(_, tri)| tri)
        .map(|&n| n.distance(Vec3::Y))
        .reduce(f32::max)
        .expect("top cap")
}

#[test]
fn machined_land_is_planar_without_support_loops() {
    for lod in 0..=2 {
        let stock = bevel("", lod);
        let auto = bevel(r#".shading("auto")"#, lod);
        let machined = bevel(r#".shading("machined")"#, lod);
        let weighted = bevel(r#".shading("weighted")"#, lod);
        let flat = bevel(r#".shading("flat")"#, lod);
        let base = &stock.parts["top"].mesh;
        let clean = &machined.parts["top"].mesh;
        let weighted = &weighted.parts["top"].mesh;
        let flat = &flat.parts["top"].mesh;
        assert_eq!(base.normals, auto.parts["top"].mesh.normals);
        assert!(max_top_error(base) < 1e-6);
        assert!(max_top_error(clean) < 1e-6);
        assert!(max_top_error(weighted) < 0.01);
        assert!(max_top_error(weighted) > 0.);
        assert_ne!(clean.normals, flat.normals);
        for mesh in [clean, weighted, flat] {
            assert_eq!(mesh.points, base.points);
            assert_eq!(mesh.triangles, base.triangles);
            assert_eq!(mesh.uv, base.uv);
            for (normals, tangents) in mesh.normals.iter().zip(&mesh.tangents) {
                for (n, t) in normals.iter().zip(tangents) {
                    assert!(n.is_normalized());
                    assert!(n.dot(t.truncate()).abs() < 1e-5);
                }
            }
        }
        for (&tri, ns) in flat.triangles.iter().zip(&flat.normals) {
            let [a, b, c] = tri.map(|k| flat.points[k]);
            let n = (b - a).cross(c - a).normalize();
            assert!(ns.iter().all(|&x| x.distance(n) < 1e-6));
        }
    }
}

#[test]
fn polygon_loft_satin_caps_keep_their_plane_and_smooth_rim() {
    let source = r#"asset Palm:
    m = material()
    top = profile_loft([[0,[[0,0],[4,0],[4,2],[0,2]]],
        [0.2,[[0,0],[4,0],[4,2],[0,2]]],
        [0.21,[[0.14,0.14],[3.86,0.14],[3.86,1.86],[0.14,1.86]]]],smooth=false).material(m)
"#;
    let asset = parse(source).unwrap();
    for lod in 0..=2 {
        let scene = compile(&asset, lod).unwrap();
        let mesh = &scene.parts["top"].mesh;
        assert_eq!(max_top_error(mesh), 0.);
        for (tri, normals) in mesh.triangles.iter().zip(&mesh.normals) {
            for (&i, &normal) in tri.iter().zip(normals) {
                if mesh.points[i].y == mesh.bounds()[1].y {
                    assert_eq!(normal, Vec3::Y);
                }
            }
        }
    }
}

#[test]
fn rounded_box_keeps_all_six_faces_planar() {
    let source = r#"asset Swatch:
    m = material()
    top = box(120mm,90mm,22mm,10mm).material(m)
"#;
    let asset = parse(source).unwrap();
    for lod in 0..=2 {
        let scene = compile(&asset, lod).unwrap();
        let mesh = &scene.parts["top"].mesh;
        let [lo, hi] = mesh.bounds();
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            for n in [axis, -axis] {
                let plane = n.dot(lo).max(n.dot(hi));
                let mut count = 0;
                for (tri, normals) in mesh.triangles.iter().zip(&mesh.normals) {
                    if tri
                        .iter()
                        .all(|&i| (n.dot(mesh.points[i]) - plane).abs() < 1e-7)
                    {
                        count += 1;
                        assert!(normals.iter().all(|v| v.distance(n) < 1e-6));
                    }
                }
                assert!(count >= 2);
            }
        }
    }
}

#[test]
fn shading_round_trips_through_the_shared_part_type_and_cache() {
    let m = parse(
        r#"asset Test:
    m = material()
    pin = cylinder(5mm,4mm,0.2mm).material(m).shading("machined")
"#,
    )
    .unwrap();
    let json = r##"{"name":"Test","materials":{"m":{"color":"#000000","roughness":0.4}},"parts":[
        {"id":"pin","material":"m","shading":"machined","form":{"cylinder":{"radius":0.005,"height":0.004,"bevel":0.0002}}}
    ]}"##;
    let mut cache = CompileCache::default();
    let a = cache.compile(&parse(json).unwrap(), 0).unwrap();
    let b = compile(&m, 0).unwrap();
    assert_eq!(a.parts["pin"].mesh.normals, b.parts["pin"].mesh.normals);
    cache.compile(&parse(json).unwrap(), 0).unwrap();
    assert_eq!(cache.reused(), 1);
    cache
        .compile(&parse(&json.replace("machined", "flat")).unwrap(), 0)
        .unwrap();
    assert_eq!(cache.reused(), 0);
    assert!(parse(&json.replace("machined", "oops")).is_err());
}

#[test]
fn warning_summary_and_detail_distinguish_instances_from_declarations() {
    let a = parse(
        r#"asset Gaps:
    m = material()
    strip = box(300mm,1mm,10mm).material(m).radial(4,500mm)
    edge = box(200mm,1mm,8mm).material(m)
    knob = box(5mm,5mm,5mm).material(m)
"#,
    )
    .unwrap();
    let scene = compile(&a, 0).unwrap();
    let summary = warnings::summary(&scene);
    let g = &summary["groups"][0];
    assert_eq!(g["code"], "W301");
    assert_eq!(g["count"], 2);
    assert_eq!(g["worst"]["source"], "input:3");
    assert_eq!(g["worst"]["part"], "strip[0]");
    assert_eq!(g["retained_thin_triangles"], 8);
    let detail = warnings::explain(&scene, "W301", Some("strip[2]")).unwrap();
    assert_eq!(detail["flagged"], true);
    let d = &detail["worst"];
    assert_eq!(d["part"], "strip[2]");
    assert!(d["max_ratio"].as_f64().unwrap() > 300.);
    let p = d["world_vertices_mm"][0][0].as_f64().unwrap();
    assert!(p < -340.);
    assert_eq!(
        warnings::explain(&scene, "W301", Some("knob")).unwrap()["flagged"],
        false
    );
    assert_eq!(
        warnings::explain(&scene, "W301", None).unwrap()["by_material"][0]["parts"],
        2
    );
    assert!(warnings::explain(&scene, "W301", Some("missing")).is_err());
    assert!(warnings::explain(&scene, "W123", None).is_err());
}

fn fit(source: &str, compact: bool) -> serde_json::Value {
    let a = parse(source).unwrap();
    let scene = compile(&a, 0).unwrap();
    meshwright::warnings::audit(&a, &scene, 0, compact)
}

const TRACKPAD: &str = r#"asset Deck:
    m = material()
    deck = plate([350mm,240mm,10mm],10mm,[[[0,60mm],[160mm,96mm,0],2mm,0]]).material(m).rotate(x=20deg)
    pad = box(159.5mm,1.9mm,95.5mm).material(m).attach(deck.top).offset(0,-1.9mm,60mm)
        .fit_in(deck,0,gap=0.25mm,clearance=0.1mm)
"#;

#[test]
fn fit_audit_measures_an_insert_in_its_rotated_host_frame() {
    let report = fit(TRACKPAD, false);
    assert_eq!(report["ok"], true, "{report}");
    let measurement = &report["fits"][0];
    assert!((measurement["gap_mm"].as_f64().unwrap() - 0.25).abs() < 0.0001);
    assert!((measurement["floor_clearance_mm"].as_f64().unwrap() - 0.1).abs() < 0.0001);
    assert_eq!(fit(TRACKPAD, true)["fits"].as_array().unwrap().len(), 0);
    let oversize = fit(&TRACKPAD.replace("159.5", "160.2"), true);
    assert_eq!(oversize["ok"], false, "{oversize}");
    let failure = &oversize["fits"][0];
    assert_eq!(failure["source"], "input:4");
    assert_eq!(failure["host_source"], "input:3");
    assert_eq!(failure["overhang"], true);
    let fix = &failure["fixes"][0];
    assert_eq!(fix["parameter"], "width");
    assert!((fix["current_mm"].as_f64().unwrap() - 160.2).abs() < 0.001);
    assert!((fix["limit_mm"].as_f64().unwrap() - 159.5).abs() < 0.001);
    let low = fit(&TRACKPAD.replace("-1.9mm", "-2.1mm"), false);
    assert_eq!(low["fits"][0]["fixes"][0]["parameter"], "pocket.depth");
    let offset = fit(&TRACKPAD.replace(".offset(0", ".offset(0.2mm"), false);
    assert_eq!(offset["fits"][0]["fixes"][0]["parameter"], "face_x");
    let bad = fit(&TRACKPAD.replace("deck,0", "deck,1"), true);
    assert_eq!(bad["ok"], false);
    assert!(bad["fits"][0]["error"].as_str().unwrap().contains("index"));
}

#[test]
fn fit_catches_corner_interference_even_when_spans_match() {
    let report = fit(&TRACKPAD.replace("96mm,0]", "96mm,8mm]"), false);
    assert_eq!(report["ok"], false);
    assert_eq!(report["fits"][0]["fixes"][0]["parameter"], "outline");
}

#[test]
fn audit_detects_bevel_leakage_and_checks_the_fix() {
    let base = r#"asset Test:
    m = material()
    land = loft([[0,356mm,248mm,14mm],[4mm,356mm,248mm,14mm],
        [4.1mm,355.8mm,247.8mm,13.9mm]]).taper(0.001).material(m)
"#;
    let report = fit(base, false);
    assert_eq!(report["shading"]["advisories"], 1, "{report}");
    assert_eq!(report["shading"]["samples"][0]["source"], "input:3");
    let fixed = fit(&format!("{base}        .shading(\"machined\")"), false);
    assert_eq!(fixed["shading"]["advisories"], 0, "{fixed}");
}

#[test]
fn named_side_pockets_measure_placed_inserts_at_each_lod() {
    let source = r#"asset Rail:
    m = material()
    rail = box(220mm,24mm,110mm).pocket("io",[7mm,12mm,1mm],5mm,at=[1mm,10mm],face="right").material(m)
    pin = box(5mm,4mm,9mm).material(m).attach(rail.right).offset(1mm,-4mm,10mm)
        .fit_in(rail,"io",gap=0.75mm,clearance=1mm)
"#;
    let a = parse(source).unwrap();
    for lod in 0..=2 {
        let scene = compile(&a, lod).unwrap();
        let report = warnings::audit(&a, &scene, lod, false);
        assert_eq!(report["ok"], true, "{report}");
        let measured = &report["fits"][0];
        assert!((measured["gap_mm"].as_f64().unwrap() - 1.).abs() < 1e-4);
        assert!((measured["floor_clearance_mm"].as_f64().unwrap() - 1.).abs() < 1e-4);
    }
}

#[test]
fn check_summary_only_blocks_failed_measurements_in_strict_mode() {
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    for strict in [false, true] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_meshwright"));
        cmd.args(["check", "-", "--summary"]);
        if strict {
            cmd.arg("--strict");
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(TRACKPAD.replace("159.5", "160.2").as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        let result: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(out.status.success(), !strict);
        assert_eq!(result["ok"], !strict);
        assert_eq!(result["audit"]["failed_fits"], 1);
    }
}

#[test]
fn edge_buckets_reject_open_inconsistent_and_nonmanifold_meshes() {
    let source =
        "asset Cap:\n  segments = 192\n  m = material()\n  cap = cylinder(5mm,2mm).material(m)";
    let shape = compile(&parse(source).unwrap(), 0).unwrap();
    let base = &shape.parts["cap"].mesh;
    let mut reversed = base.as_ref().clone();
    reversed.triangles[1].swap(1, 2);
    let mut open = base.as_ref().clone();
    open.triangles.pop();
    let mut duplicate = base.as_ref().clone();
    duplicate.triangles.extend_from_slice(&base.triangles);
    for mut mesh in [open, reversed, duplicate] {
        assert!(mesh.finish(55.).unwrap_err().starts_with("E302"));
    }
    // A wide cap fan should share the same sum and preserve the sharp rim.
    let mut tested = 0;
    for (&tri, ns) in base.triangles.iter().zip(&base.normals) {
        if tri.iter().all(|&id| base.points[id].y > 0.00199) {
            tested += 1;
            assert!(ns.iter().all(|n| n.distance(Vec3::Y) < 1e-5));
        }
    }
    assert_eq!(tested, 192);
}
