use glam::Quat;
use meshwright::{camera::View, compile, parse, render, review};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command, sync::Arc};

fn output(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mw-qa-{}-{test}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

const JOIN: &str = r#"asset Deck:
    paint = material()
    top = patch([[[-1,0,1],[0,0,1]],[[-1,0,-1],[0,0,-1]]],[0,-1cm,0],resolution=[16,16]).material(paint)
    deck = patch([[[0,0,1],[1,0,1]],[[0,0,-1],[1,0,-1]]],[0,-1cm,0],resolution=[16,16]).material(paint)
"#;

#[test]
fn coincident_normal_defect_is_localized_and_promoted_by_explicit_intent() {
    let asset = parse(JOIN).unwrap();
    let out = output("seam");
    let file = out.join("audit.json");
    for lod in 0..=2 {
        let mut scene = compile(&asset, lod).unwrap();
        let mesh = Arc::make_mut(&mut scene.parts.get_mut("deck").unwrap().mesh);
        for (t, n) in mesh.triangles.iter().zip(&mut mesh.normals) {
            for k in 0..3 {
                let p = mesh.points[t[k]];
                if p.x.abs() < 1e-5 && p.z.abs() < 1e-5 && n[k].y > 0.9 {
                    n[k] = Quat::from_rotation_x(0.35) * n[k];
                }
            }
        }
        let auto = review::run(&asset, &scene, lod, None, &out).unwrap();
        assert_eq!(auto["ok"], true);
        assert_eq!(auto["edge_coverage"]["inferred_pairs"], 1);
        assert_eq!(auto["edge_coverage"]["unverified"], 8);
        let issue = &auto["issues"][0];
        assert_eq!(issue["kind"], "normal_jump");
        assert_eq!(issue["measurement"]["max_gap_mm"], 0.);
        assert_eq!(issue["measurement"]["t"], 0.5);
        assert!(issue["measurement"]["normal_deg"].as_f64().unwrap() > 19.);
        let view = View::read(issue["view"].as_str().unwrap()).unwrap();
        let pixel = serde_json::from_value(issue["crop_pixel"].clone()).unwrap();
        let pick = render::pick_view(&asset, &scene, pixel, &view).unwrap();
        assert_eq!(pick["id"], issue["part"]);
        fs::write(&file,json!({"smooth":[{"edges":["top.right","deck.left"],"max_angle":1.0}],"free_edges":["top.front"],"guides":{"top":"deck width"}}).to_string()).unwrap();
        let gated = review::run(&asset, &scene, lod, Some(&file), &out).unwrap();
        assert_eq!(gated["ok"], false);
        assert_eq!(gated["failures"], 1);
        assert_eq!(gated["issues"][0]["guide"], "deck width");
        assert_eq!(gated["edge_coverage"]["failed"], 2);
        assert_eq!(gated["edge_coverage"]["unverified"], 5);
        assert_eq!(gated["edge_coverage"]["intentional"], 1);
    }
    fs::remove_dir_all(out).unwrap();
}

#[test]
fn inflection_count_tracks_signed_turns_and_never_approves_incomplete_coverage() {
    let asset=parse(r#"asset Rail:
    m=material()
    glass=panel([[[0,0,0],[1,0.2,0],[2,0.2,0],[3,0.4,0]],[[0,0,1],[1,0.2,1],[2,0.2,1],[3,0.4,1]]],[0,-0.01,0]).material(m)"#).unwrap();
    let out = output("rail");
    let scene = compile(&asset, 0).unwrap();
    let automatic = review::run(&asset, &scene, 0, None, &out).unwrap();
    assert_eq!(automatic["issues"][0]["kind"], "possible_inflection");
    assert_eq!(automatic["ok"], true);
    let plan = out.join("plan.json");
    let check = |rail: Value| {
        fs::write(&plan, json!({"rails":[rail]}).to_string()).unwrap();
        review::run(&asset, &scene, 0, Some(&plan), &out)
    };
    let r = check(json!({"edge":"glass.front","axes":["x","y"]})).unwrap();
    assert_eq!(r["failures"], 1);
    assert_eq!(r["issues"][0]["measurement"]["inflections"], 1);
    let r = check(json!({"edge":"glass.front","axes":["x","y"],"max_inflections":1})).unwrap();
    assert_eq!(r["ok"], true);
    let r = check(json!({"edge":"glass.front","axes":["x","y"],"span":[0.,0.1]})).unwrap();
    assert_eq!(r["ok"], false);
    assert_eq!(r["issues"][0]["measurement"]["measured"], false);
    assert!(check(json!({"edge":"glass.front","axes":["z","z"]})).is_err());
    fs::remove_dir_all(out).unwrap();
}

#[test]
fn strict_build_rejects_bad_pair_across_a_connected_component() {
    let out = output("pairs");
    let source = out.join("three.mesh");
    fs::write(
        &source,
        r#"asset Three:
    m=material()
    a=box(1,1,1).material(m)
    b=box(1,1,1).offset(x=0.9).material(m)
    c=box(1,1,1).offset(x=1.8).material(m)
"#,
    )
    .unwrap();
    let plan = source.with_extension("review.json");
    let run = |p: Value| {
        fs::write(&plan, p.to_string()).unwrap();
        Command::new(env!("CARGO_BIN_EXE_meshwright"))
            .arg("build")
            .arg(&source)
            .arg(&out)
            .args(["--summary", "--strict", "--all-lods"])
            .output()
            .unwrap()
    };
    let bad = run(json!({"separate":[["a","b"]],"contact":[["a","c"]]}));
    assert!(!bad.status.success());
    let result: Value = serde_json::from_slice(&bad.stdout).unwrap();
    assert_eq!(result["failed_reviews"].as_array().unwrap().len(), 3);
    for lod in 0..=2 {
        let v: Value = serde_json::from_slice(
            &fs::read(out.join(format!("review-lod{lod}/review.json"))).unwrap(),
        )
        .unwrap();
        assert_eq!(v["failures"], 2);
        assert_eq!(
            v["geometry_checks"][1]["witness_triangles"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
    }
    let good =
        run(json!({"separate":[["a","c"]],"contact":[["a","b"]],"no_self_intersections":["b"]}));
    assert!(
        good.status.success(),
        "{}",
        String::from_utf8_lossy(&good.stdout)
    );
    fs::remove_dir_all(out).unwrap();
}

#[test]
fn mirrored_assembly_pick_traces_the_instance_and_included_function_controls() {
    let out = output("trace");
    fs::write(
        out.join("parts.mesh"),
        r#"fn depth(t) = scale_factor*t
fn profile(h) = depth(h) + 1mm
component set_of(h):
    for i in range(count):
        blade = box(8mm,profile(h),4mm).offset(x=i*12mm+16mm).material(m)
"#,
    )
    .unwrap();
    let src = r#"asset Mirrors:
    m=material()
    scale_factor=2
    count=4
    h=123
    thickness=3mm
    include "parts.mesh"
    mirror(x):
        stack=set_of(thickness)
"#;
    let (a, t) = meshwright::parse_for_pick(src, Some(&out.join("root.mesh"))).unwrap();
    for lod in 0..=2 {
        let scene = compile(&a, lod).unwrap();
        let mut pick = json!({"id":"stack_1_blade_3","design":{}});
        t.annotate(&scene, &mut pick);
        let trace = &pick["design"]["authored"];
        assert!(
            trace["path"][3]["source"]
                .as_str()
                .unwrap()
                .ends_with("parts.mesh:5")
        );
        assert_eq!(trace["path"][1]["name"], "stack");
        let labels = trace["controls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v["name"].as_str().unwrap())
            .collect::<Vec<_>>();
        assert_eq!(labels, ["thickness", "count", "scale_factor"]);
        assert!(
            trace["controls"][2]["source"]
                .as_str()
                .unwrap()
                .ends_with("root.mesh:3")
        );
        assert_eq!(trace["functions"][2]["name"], "depth");
    }
    fs::remove_dir_all(out).unwrap();
}

#[test]
fn reference_review_checks_holdouts_without_refitting() {
    let out = output("refs");
    let asset = parse(
        r#"asset Stand:
    m=material()
    post=cylinder(0.1,0.5).material(m)"#,
    )
    .unwrap();
    let scene = compile(&asset, 0).unwrap();
    let view = |px| {
        json!({"position":[0.,0.5,2.],"target":[0.,0.5,0.],"width":128,"projection":"orthographic","span":2.,
        "landmarks":[{"anchor":"post.top","name":"cap","pixel":[64,px]}]})
    };
    let inputs = json!({"target_px":1.0,"views":[{"name":"base","camera":view(64)},{"name":"held","camera":view(80),"holdout":true}]});
    fs::write(out.join("fixed.json"), inputs.to_string()).unwrap();
    let plan = out.join("review.json");
    fs::write(&plan, json!({"reference_plan":"fixed.json"}).to_string()).unwrap();
    let result = review::run(&asset, &scene, 0, Some(&plan), &out).unwrap();
    assert_eq!(result["failures"], 1);
    let miss = &result["failed_references"][0];
    assert_eq!(miss["view"], "held");
    assert_eq!(miss["rms_px"], 16.);
    assert!(std::path::Path::new(miss["overlay"].as_str().unwrap()).is_file());
    fs::remove_dir_all(out).unwrap();
}

#[test]
fn clearance_groups_report_true_crossings_and_keep_tangent_contact() {
    let out = output("group");
    let asset = parse(
        r#"asset Wings:
    m=material()
    chassis=box(2,1,1).material(m)
    left_aero0=box(0.5,0.8,0.4).offset(x=-0.4,y=0.5).material(m)
    left_aero1=box(0.5,0.8,0.4).offset(x=0.4,y=1).material(m)
    extra=box(1,1,1).offset(x=8).material(m)"#,
    )
    .unwrap();
    let scene = compile(&asset, 0).unwrap();
    let file = out.join("plan.json");
    let run = |exclude: Value| {
        let config = json!({"clearance_groups":[{"name":"aero","parts":["*_aero*","left_aero0"],"against":["chassis","extra"],"exclude":exclude}]});
        fs::write(&file, config.to_string()).unwrap();
        review::run(&asset, &scene, 0, Some(&file), &out)
    };
    let r = run(json!([])).unwrap();
    assert_eq!(r["failures"], 1);
    let issue = &r["issues"][0];
    assert_eq!(issue["kind"], "surface_crossing");
    assert_eq!(issue["part"], "left_aero0");
    assert_eq!(issue["position"][1], 1.);
    assert_eq!(issue["related"][0]["part"], "chassis");
    let allowed = run(json!([["chassis", "left_aero0"]])).unwrap();
    assert_eq!(allowed["failures"], 0);
    let report: Value =
        serde_json::from_slice(&fs::read(out.join("review.json")).unwrap()).unwrap();
    assert_eq!(report["geometry_checks"][0]["tested"], 3);
    assert_eq!(report["geometry_checks"][0]["overlapping_bounds"], 1);
    assert!(run(json!([["chassis", "left*"]])).is_err());
    fs::remove_dir_all(out).unwrap();
}

#[test]
fn smooth_coarse_barrel_is_reported_but_crisp_box_is_not() {
    let out = output("facets");
    let asset = parse(
        r#"asset Test:
    segments=12
    m=material()
    barrel=cylinder(0.5,1).material(m)
    base=box(2,0.2,2).offset(y=-0.2).material(m)"#,
    )
    .unwrap();
    let scene = compile(&asset, 0).unwrap();
    let r = review::run(&asset, &scene, 0, None, &out).unwrap();
    assert_eq!(r["ok"], true);
    let details: Value =
        serde_json::from_slice(&fs::read(out.join("review.json")).unwrap()).unwrap();
    let findings: Vec<_> = details["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["kind"] == "possible_faceting")
        .collect();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0]["part"], "barrel");
    fs::remove_dir_all(out).unwrap();
}
