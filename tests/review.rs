use meshwright::{camera::View, compile, parse, parse_file, render, review};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn temp(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mw-review-{}-{label}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn baseline_f40_arch_exposes_radiator_and_replays_its_crop() {
    let asset = parse_file("examples/f40/F40.mesh").unwrap();
    let scene = compile(&asset, 0).unwrap();
    let output = temp("f40");
    let r = review::run(
        &asset,
        &scene,
        0,
        Some(Path::new("examples/f40/F40.review.json")),
        &output,
    )
    .unwrap();
    assert_eq!(r["ok"], false);
    assert!((r["sections"][0]["gap_mm"].as_f64().unwrap() - 33.9).abs() < 0.02);
    for seam in r["failed_seams"].as_array().unwrap() {
        assert_eq!(seam["status"], "detached");
        assert!((seam["max_gap_mm"].as_f64().unwrap() - 7.).abs() < 0.02);
    }
    assert_eq!(r["failed_seams"].as_array().unwrap().len(), 2);
    let issue = &r["issues"][0];
    assert_eq!(issue["part"], "LRadiator_wall");
    assert_eq!(issue["related"][0]["part"], "LForeBrow");
    assert_eq!(issue["related"][1]["part"], "LFrontLiner");
    assert!((issue["position"][0].as_f64().unwrap() - 0.42446).abs() < 0.00001);
    let camera = View::read(issue["view"].as_str().unwrap()).unwrap();
    let pixel = serde_json::from_value(issue["crop_pixel"].clone()).unwrap();
    let picked = render::pick_view(&asset, &scene, pixel, &camera).unwrap();
    assert_eq!(picked["id"], issue["part"]);
    assert!(
        fs::read(issue["crop"].as_str().unwrap())
            .unwrap()
            .starts_with(b"\x89PNG")
    );
    fs::remove_dir_all(output).unwrap()
}

const SLOT: &str = r##"asset Slot:
    m = material("#555555",0.5)
    left = box(490mm,1,0.1).offset(x=-255mm).material(m)
    right = box(490mm,1,0.1).offset(x=255mm).material(m)
    core = box(1,1,0.1).offset(z=-0.2).material(m)
"##;

#[test]
fn distinguish_opening_from_unintended_exposure() {
    let asset = parse(SLOT).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let output = temp("slot");
    let auto = review::run(&asset, &scene, 0, None, &output).unwrap();
    assert_eq!(auto["ok"], true);
    assert!(auto["candidates"].as_u64().unwrap() > 0);
    assert!(
        auto["issues"]
            .as_array()
            .unwrap()
            .iter()
            .any(|i| i["part"] == "core")
    );
    let file = output.join("audit.json");
    let review = |allow: Value| {
        let plan = json!({"zones":[{"name":"slot","view":{"position":[0.,0.5,2.],"target":[0.,0.5,0.],"width":101,"span":0.101,
            "projection":"orthographic"},"allow":allow}]});
        fs::write(&file, plan.to_string()).unwrap();
        review::run(&asset, &scene, 0, Some(&file), &output)
    };
    let failed = review(json!(["left", "right"])).unwrap();
    assert_eq!(failed["failures"], 1);
    assert_eq!(failed["issues"][0]["part"], "core");
    assert_eq!(failed["issues"][0]["pixels"], 19 * 101);
    assert!(review(json!(["left", "right", "c*"])).unwrap()["ok"] == true);
    assert!(review(json!(["typo"])).is_err());
    fs::remove_dir_all(output).unwrap();
}

#[test]
fn quality_warns_only_for_visible_provisional_geometry() {
    let asset = parse(&format!(
        "{}    test = box(0.2,0.2,0.02).offset(0.2,0.2,0).material(m).quality(\"hidden\")\n",
        SLOT.replace(
            "    core = box(1,1,0.1).offset(z=-0.2).material(m)",
            "    core = box(1,1,0.1).offset(z=-0.2).material(m).quality(\"blockout\")"
        )
    ))
    .unwrap();
    let scene = compile(&asset, 0).unwrap();
    let warnings = review::quality_warnings(&asset, &scene).unwrap();
    assert_eq!(warnings.len(), 1);
    assert!(warnings[0].contains("core"));
    assert_eq!(scene.report()["parts"][0]["quality"], "blockout");
    let doc = json!({"name":"Q","materials":{"m":{"color":"#000000","roughness":0.3}},
        "parts":[{"id":"a","material":"m","quality":"bake","form":{"box":{"width":1,"height":1,"depth":1}}}]});
    let asset = parse(&doc.to_string()).unwrap();
    let scene = compile(&asset, 0).unwrap();
    assert!(review::quality_warnings(&asset, &scene).unwrap().is_empty());
    assert_eq!(scene.report()["parts"][0]["quality"], "bake");
}

#[test]
fn allocation_preserves_visible_and_referenced_details() {
    let src = r##"asset Samples:
    m = material("#111111",0.5)
    segments = 96
    shell = box(1,1,1).material(m)
    hidden = cylinder(0.4,0.8).material(m).offset(y=0.1)
    visible = cylinder(0.4,0.8).material(m).offset(1,0.1,0)
    post = cylinder(0.01,0.2).material(m)
    top = box(0.04,0.02,0.04).material(m).attach(post.top)
"##;
    let base = parse(src).unwrap();
    let tuned = parse(&format!("{src}    visibility_lod = 1024\n")).unwrap();
    assert_eq!(
        compile(&base, 0).unwrap().triangles,
        compile(&tuned, 0).unwrap().triangles
    );
    let original = compile(&base, 1).unwrap();
    let adjusted = compile(&tuned, 1).unwrap();
    assert!(adjusted.triangles < original.triangles);
    assert_eq!(
        adjusted.parts["post"].mesh.points,
        original.parts["post"].mesh.points
    );
    assert!(
        adjusted.parts["visible"].mesh.points.len() > adjusted.parts["hidden"].mesh.points.len()
    );
    assert!(
        adjusted.checks.last().unwrap()["visibility_lod"]["resampled"]
            .as_u64()
            .unwrap()
            >= 1
    );
}

#[test]
fn build_runs_sidecar_on_glazed_assembly_at_every_level() {
    let output = temp("build");
    let file = output.join("pane.mesh");
    fs::write(
        &file,
        r##"asset Glazed:
    glass = material("#FAFAFF",0.12,transmission=0.9)
    steel = material("#222222",0.5)
    pane = box(1,1,1).material(glass)
    core = box(0.1,0.1,0.1).material(steel).offset(y=0.45).quality("blockout")
"##,
    )
    .unwrap();
    let plan = json!({"zones":[
        {"name":"lens","allow":["pane"],"view":{"position":[0.,0.5,2.],"target":[0.,0.5,0.],"width":65,"crop":[32,32,1,1]}},
        {"name":"behind lens","through_glass":true,"deny":["core"],"view":{"position":[0.,0.5,2.],"target":[0.,0.5,0.],"width":65,"crop":[32,32,1,1]}}
    ]});
    fs::write(file.with_extension("review.json"), plan.to_string()).unwrap();
    let result = std::process::Command::new(env!("CARGO_BIN_EXE_meshwright"))
        .arg("build")
        .arg(file)
        .arg(&output)
        .arg("--all-lods")
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let summary: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert!(
        summary["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap().starts_with("W405 core"))
    );
    for lod in 0..=2 {
        let r: Value = serde_json::from_slice(
            &fs::read(output.join(format!("review-lod{lod}/review.json"))).unwrap(),
        )
        .unwrap();
        assert_eq!(r["failures"], 1);
        assert_eq!(r["issues"][0]["part"], "core");
        assert_eq!(r["issues"][0]["through_glass"], true);
    }
    fs::remove_dir_all(output).unwrap()
}
