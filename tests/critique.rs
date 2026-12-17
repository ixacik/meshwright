use meshwright::{compile, parse, render::feedback::surface_risk};
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};

const SOURCE: &str = r#"asset Pane:
    rise=0.2
    glass=material(transmission=0.92,ior=1.5,thickness=10mm)
    LWindow0=panel([[[0,0,0],[1,rise,0],[2,rise,0],[3,0.4,0]],[[0,0,1],[1,rise,1],[2,rise,1],[3,0.4,1]]],[0,-0.01,0]).material(glass)
    RWindow1=panel([[[0,0,0],[1,rise,0],[2,rise,0],[3,0.4,0]],[[0,0,1],[1,rise,1],[2,rise,1],[3,0.4,1]]],[0,-0.01,0]).material(glass).offset(x=4)
"#;

fn run(dir: &Path, flags: &[&str], ok: bool) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_meshwright"))
        .current_dir(dir)
        .args(flags)
        .output()
        .unwrap();
    assert_eq!(output.status.success(), ok, "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn critique_separates_discovery_from_failures_and_saves_replayable_evidence() {
    let dir = std::env::temp_dir().join(format!("mw-critique-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("pane.mesh"), SOURCE).unwrap();
    let brief = run(&dir, &["check", "pane.mesh", "--agent", "--brief"], true);
    assert_eq!(brief["review_scope"]["source_only"]["unverified"], 8);
    assert_eq!(brief["review_run"], false);
    assert_eq!(brief["surface_candidates"].as_array().unwrap().len(), 1);
    let r = run(
        &dir,
        &["critique", "pane.mesh", "--out", "inspect", "--limit", "1"],
        true,
    );
    assert_eq!(r["edge_coverage"]["unverified"], 8);
    assert_eq!(r["status"], "discovery_only");
    let v = &r["priorities"][0];
    assert_eq!(v["kind"], "possible_inflection");
    assert_eq!(v["untested"], "rails");
    assert_eq!(v["variants"], 2);
    assert!(v["source"].as_str().unwrap().ends_with("pane.mesh:4"));
    assert_eq!(v["dependency"]["name"], "rise");
    let crop = dir.join(v["crop"].as_str().unwrap());
    for name in [
        "assembly",
        "isolated",
        "depth",
        "zebra",
        "curvature",
        "silhouette",
        "transmission",
    ] {
        assert!(
            fs::read(crop.join(format!("{name}.png")))
                .unwrap()
                .starts_with(b"\x89PNG")
        );
    }
    assert!(
        fs::read_to_string(crop.join("sheet.svg"))
            .unwrap()
            .contains("Normal departure")
    );
    let data: Value =
        serde_json::from_slice(&fs::read(dir.join(r["summary"].as_str().unwrap())).unwrap())
            .unwrap();
    let grid = &data["findings"][0]["evidence"]["grid"];
    assert!(grid["traced"].as_u64().unwrap() > 500);
    assert!(grid["p95_shift_px"].as_f64().unwrap() > 0.);
    let plan = json!({"rails":[{"edge":"RWindow1.front","axes":["x","y"]}]});
    fs::write(dir.join("required.json"), plan.to_string()).unwrap();
    let r = run(
        &dir,
        &[
            "critique",
            "pane.mesh",
            "--plan",
            "required.json",
            "--limit",
            "1",
            "--no-closeups",
        ],
        false,
    );
    assert_eq!(r["review_failures"], 1);
    assert_eq!(r["status"], "blocked");
    assert_eq!(r["priorities"][0]["part"], "RWindow1");
    assert_eq!(r["priorities"][0]["state"], "failed");
    assert!(r["priorities"][0]["sheet"].is_null());
    let r = run(
        &dir,
        &[
            "critique",
            "pane.mesh",
            "--part",
            "RWindow1",
            "--no-closeups",
        ],
        true,
    );
    assert_eq!(r["priorities"][0]["part"], "RWindow1");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn section_screen_ignores_a_straight_profile() {
    let asset = parse(SOURCE).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let r = surface_risk(&asset, &scene, "LWindow0").unwrap();
    assert_eq!(r.reason, "section_reversal");
    assert_eq!(r.measurement["with_reversals"], 5);
    assert_eq!(r.measurement["complete_sections"], 10);
    let flat = parse(&SOURCE.replace("rise=0.2", "rise=0").replace("0.4,", "0,")).unwrap();
    let scene = compile(&flat, 0).unwrap();
    let r = surface_risk(&flat, &scene, "LWindow0").unwrap();
    assert_eq!(r.reason, "inspect_transmission");
    assert_eq!(r.measurement["with_reversals"], 0);
}
