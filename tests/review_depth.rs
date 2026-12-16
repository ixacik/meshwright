use meshwright::{camera::View, compile, parse, render, review};
use serde_json::{Value, json};
use std::fs;

const DESK: &str = r##"asset Desk:
    shell = material("#BBBBBB")
    paint = material("#121212",size=[32mm,32mm],resolution=64,alpha_cutoff=0.5)
        .mask("dot",circle=[0.5,0.5],radius=7mm,color="#000000",alpha=1)
    decal = box(32mm,10mm,32mm).material(paint).offset(x=-50mm).uv("fit")
    socket = ring(8mm,16mm,10mm).material(shell)
    base = cylinder(8mm,3mm).material(paint)
    grommet = ring(8mm,16mm,10mm).material(shell).offset(x=50mm)
"##;

fn probe(name: &str, x: f32, expect: &str) -> Value {
    json!({"name":name,"center":[x,0.01,0],"direction":[0,-1,0],"rim_radius":0.012,
        "radius":0.005,"expect":expect})
}

fn run(name: &str, src: &str, lod: u8, depths: Vec<Value>) -> Result<Value, String> {
    let output = std::env::temp_dir().join(format!("mw-depth-{}-{name}-{lod}", std::process::id()));
    fs::create_dir_all(&output).unwrap();
    let plan = output.join("check.json");
    let asset = parse(src).unwrap();
    let scene = compile(&asset, lod).unwrap();
    fs::write(
        &plan,
        json!({"depths":depths,"scan_geometry":false,
       "zones":[{"name":"desk","view":{"position":[0,1,1],"target":[0,0,0],"width":65}}]})
        .to_string(),
    )
    .unwrap();
    let result = review::run(&asset, &scene, lod, Some(&plan), &output).map(|short| {
        let report: Value =
            serde_json::from_slice(&fs::read(output.join("review.json")).unwrap()).unwrap();
        assert_eq!(report["ok"], short["ok"]);
        for entry in report["depths"].as_array().unwrap() {
            for field in ["crop", "section", "oblique"] {
                assert!(
                    fs::read(entry[field].as_str().unwrap())
                        .unwrap()
                        .starts_with(b"\x89PNG")
                );
            }
            View::read(entry["oblique_view"].as_str().unwrap()).unwrap();
            let cam = View::read(entry["view"].as_str().unwrap()).unwrap();
            let pick = render::pick_view(&asset, &scene, [128, 128], &cam).unwrap();
            assert_eq!(
                pick["id"].as_str().unwrap_or("background"),
                entry["visible_hit"]
            );
        }
        report
    });
    fs::remove_dir_all(&output).unwrap();
    result
}

#[test]
fn distinguishes_decal_socket_and_open_grommet_at_every_lod() {
    let mut socket = probe("socket", 0., "recess");
    socket["part"] = json!("base");
    socket["min_depth"] = json!(0.0069);
    socket["max_depth"] = json!(0.0071);
    let plans = vec![
        probe("decal", -0.05, "flush"),
        socket,
        probe("cable", 0.05, "open"),
    ];
    for lod in 0..=2 {
        let r = run("desk", DESK, lod, plans.clone()).unwrap();
        assert_eq!(r["ok"], true, "{r}");
        let d = &r["depths"];
        assert_eq!(d[0]["first_hit"], "decal");
        assert_eq!(d[1]["first_hit"], "base");
        assert!((d[1]["depth_mm"].as_f64().unwrap() - 7.).abs() < 0.001);
        assert_eq!(d[2]["first_hit"], "background");
        assert_eq!(d[2]["depth_mm"], Value::Null);
        assert_eq!(d[2]["clear_samples"], d[2]["samples"]);
        assert!(d[2]["samples"].as_u64().unwrap() > 1000);
    }
    let mut exact = plans.clone();
    exact[1]["min_depth"] = json!(0.007);
    exact[1]["max_depth"] = json!(0.007);
    assert_eq!(run("exact", DESK, 0, exact).unwrap()["ok"], true);
    let recolored = run("lighter", &DESK.replace("#000000", "#EEEEEE"), 0, plans).unwrap();
    assert_eq!(recolored["ok"], true);
}

#[test]
fn visible_cutout_does_not_make_solid_geometry_open() {
    let desk = DESK.replace("alpha=1", "alpha=0");
    let r = run("cutout", &desk, 0, vec![probe("decal", -0.05, "open")]).unwrap();
    let d = &r["depths"][0];
    assert_eq!(d["first_hit"], "decal");
    assert_eq!(d["visible_hit"], "background");
    assert_eq!(d["state"], "failed");
    assert_eq!(r["failures"], 1);
    assert_eq!(r["ok"], false);
}

#[test]
fn depth_limits_and_off_axis_obstructions_fail_with_a_witness() {
    let mut deep = probe("deep", 0., "recess");
    deep["min_depth"] = json!(0.009);
    let mut wide = probe("wide", 0.05, "open");
    wide["radius"] = json!(0.01);
    let mut wrong = probe("wrong", 0., "recess");
    wrong["part"] = json!("decal");
    let r = run("limits", DESK, 0, vec![deep, wide, wrong]).unwrap();
    assert_eq!(r["failures"], 3);
    let d = &r["depths"][1];
    assert_eq!(d["first_hit"], "background");
    assert_eq!(d["witness"]["first_hit"], "grommet");
}

#[test]
fn missing_rim_is_unchecked_and_invalid_inputs_are_rejected() {
    let mut req = probe("empty", 0.5, "open");
    let r = run("empty", DESK, 0, vec![req.clone()]).unwrap();
    assert_eq!(r["depths"][0]["state"], "unchecked");
    assert_eq!(r["depths"][0]["ok"], Value::Null);
    assert_eq!(r["ok"], false);
    assert_eq!(r["coverage"]["depths"]["unchecked"], 1);
    assert_eq!(r["blockers"], 1);
    req["min_depth"] = json!(0.008);
    assert!(
        run("invalid", DESK, 0, vec![req])
            .unwrap_err()
            .contains("bounds")
    );
    let mut invalid = probe("bad", 0., "recess");
    invalid["direction"] = json!([0, 0, 0]);
    assert!(
        run("bad", DESK, 0, vec![invalid])
            .unwrap_err()
            .contains("direction")
    );
}
