use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

const SOURCE: &str = r##"asset Trial:
    tall = 10mm
    black = material("#171616",.4)
    rail = box(55mm,tall,30mm).material(black)
    pin_a = cylinder(2mm,5mm).attach(rail.top).offset(x=-8mm).material(black)
    pin_b = cylinder(2mm,5mm).attach(rail.top).offset(x=8mm).material(black)
"##;

fn setup(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mw-observe-{test}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("trial.mesh"), SOURCE).unwrap();
    dir
}
fn exec(dir: &Path, args: &[&str], ok: bool) -> Value {
    let r = Command::new(env!("CARGO_BIN_EXE_meshwright"))
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert_eq!(r.status.success(), ok, "{r:?}");
    serde_json::from_slice(&r.stdout).unwrap()
}
fn read(dir: &Path, path: &Value) -> Value {
    serde_json::from_slice(&fs::read(dir.join(path.as_str().unwrap())).unwrap()).unwrap()
}
#[test]
fn view_samples_replay_and_changes_survive_failed_reload() {
    let dir = setup("revision");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_meshwright"))
        .current_dir(&dir)
        .args(["agent", "trial.mesh"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = cmd.stdin.take().unwrap();
    let mut lines = BufReader::new(cmd.stdout.take().unwrap()).lines();
    let mut ask = |v: Value| -> Value {
        writeln!(stdin, "{v}").unwrap();
        serde_json::from_str(&lines.next().unwrap().unwrap()).unwrap()
    };
    assert_eq!(ask(json!({"op":"reload"}))["revision"], 1);
    let r = ask(json!({"op":"observe","width":160,"closeups":false,"out":"first"}));
    assert_eq!(r["ok"], true, "{r}");
    let preview = ask(
        json!({"op":"propose","edits":{"tall":12},"observe":{"out":"hypothesis","width":160,"closeups":false}}),
    );
    assert_eq!(preview["proposal"]["committed"], false, "{preview}");
    assert_eq!(
        read(&dir, &preview["observation"])["proposal"],
        preview["proposal"]
    );
    assert_eq!(preview["survey"]["previous"], true);
    let argv: Vec<String> =
        serde_json::from_value(preview["proposal"]["prepare_args"].clone()).unwrap();
    let prepared = exec(
        &dir,
        &argv.iter().map(String::as_str).collect::<Vec<_>>(),
        true,
    );
    assert_eq!(prepared["from"], preview["proposal"]["source_revision"]);
    assert_eq!(prepared["after"]["ok"], true);
    assert_eq!(preview["revision"], 1);
    let rejected = ask(
        json!({"op":"propose","edits":{"tall":15},"protect":["rail"],"observe":{"out":"rejected"}}),
    );
    assert_eq!(rejected["ok"], false);
    assert_eq!(fs::read_to_string(dir.join("trial.mesh")).unwrap(), SOURCE);
    let vis = read(&dir, &r["survey"]["manifest"]);
    assert_eq!(vis["views"].as_array().unwrap().len(), 3);
    assert_eq!(vis["best_samples"].as_object().unwrap().len(), 3);
    for (id, m) in vis["best_samples"].as_object().unwrap() {
        let p = ask(
            json!({"op":"pick","handles":true,"view":m["view"],"x":m["pixel"][0],"y":m["pixel"][1]}),
        );
        assert_eq!(&p["id"], id, "{p}");
        assert_eq!(p["handles"]["triangle"], p["triangle"]);
        assert_eq!(p["handles"]["witness_m"], p["position"]);
        if id == "rail" {
            let probe = &p["handles"]["controls"][0];
            assert_eq!(probe["name"], "tall");
            assert!(probe["centroid_shift_mm"].is_array());
            assert!(probe["motion_mm"].as_f64().unwrap() > 0.9);
        }
    }
    let subset = ask(
        json!({"op":"find","group":"pin","material":"black","view":"top","near":"pin_b.center","visible":true,"within_mm":3,"limit":1}),
    );
    assert_eq!(subset["matched"], 1, "{subset}");
    assert_eq!(subset["parts"][0]["id"], "pin_b");
    fs::write(dir.join("trial.mesh"), SOURCE.replace("x=8mm", "x=18mm")).unwrap();
    assert_eq!(ask(json!({"op":"reload"}))["revision"], 2);
    fs::write(dir.join("trial.mesh"), "broken").unwrap();
    assert_eq!(ask(json!({"op":"reload"}))["ok"], false);
    let r = ask(
        json!({"op":"observe","revision":2,"width":160,"closeups":false,"changed":true,"out":"next"}),
    );
    assert_eq!(r["survey"]["focus"], "pin_b", "{r}");
    assert_eq!(r["survey"]["previous"], true);
    assert!(
        r["survey"]["views"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["changed_pixels"].as_u64().unwrap() > 0)
    );
    let bad = ask(json!({"op":"observe","revision":1,"out":"stale"}));
    assert_eq!(bad["ok"], false);
    assert!(!dir.join("stale").exists());
    drop(stdin);
    assert!(cmd.wait().unwrap().success());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn same_contract_drives_review_and_guarded_solve() {
    let dir = setup("contract");
    let goal = json!({"from":"rail.origin","to":"$.origin","measure":"y","relation":"at_least","target":14.,"tolerance":0.01});
    let contracts = json!([{"name":"headroom","each":"pin_*","goals":[goal]}]);
    let plan = json!({"contracts":contracts});
    fs::write(dir.join("trial.review.json"), plan.to_string()).unwrap();
    let obs = exec(
        &dir,
        &[
            "observe",
            "trial.mesh",
            "--width",
            "160",
            "--no-closeups",
            "--out",
            "inspect",
        ],
        false,
    );
    assert_eq!(obs["status"], "blocked");
    assert_eq!(obs["review_failures"], 2);
    let info = read(&dir, &obs["summary"]);
    assert_eq!(info["level"]["coverage"]["contracts"]["failed"], 2);
    let controls = json!([{"name":"tall","min":6,"max":20}]);
    fs::write(
        dir.join("solve.json"),
        json!({"contracts":contracts,"controls":controls}).to_string(),
    )
    .unwrap();
    let solution = exec(
        &dir,
        &["solve", "trial.mesh", "solve.json", "--out", "fixed.mesh"],
        true,
    );
    assert_eq!(solution["goals"][0]["met"], true);
    let review = exec(
        &dir,
        &[
            "doctor",
            "fixed.mesh",
            "--plan",
            "trial.review.json",
            "--require",
            "contracts",
            "--no-closeups",
        ],
        true,
    );
    assert_eq!(review["levels"][0]["coverage"]["contracts"]["tested"], 2);
    let cap = json!({"from":"rail.origin","to":"pin_a.origin","measure":"y","relation":"at_most","target":10.,"tolerance":0.01});
    fs::write(
        dir.join("conflict.json"),
        json!({"contracts":contracts,"goals":[cap],"controls":controls}).to_string(),
    )
    .unwrap();
    let result = exec(
        &dir,
        &["solve", "trial.mesh", "conflict.json", "--out", "fail.mesh"],
        false,
    );
    assert_eq!(result["conflict_count"], 1);
    assert_eq!(result["trials"], 0);
    assert!(!dir.join("fail.mesh").exists());
    assert_eq!(fs::read_to_string(dir.join("trial.mesh")).unwrap(), SOURCE);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn report_surface_distance_when_a_probe_remeshes_a_branch() {
    let dir = setup("branch");
    let source = r#"asset Fork:
    m = material()
    radius = 11mm
    nodes = [[0,0,0,radius],[0,40mm,0,radius],[-26mm,72mm,0,radius],[26mm,72mm,0,radius]]
    frame = envelope(nodes,[[0,1],[1,2],[1,3]],radius=5mm,resolution=32).material(m)
"#;
    fs::write(dir.join("trial.mesh"), source).unwrap();
    let result = exec(
        &dir,
        &["handles", "trial.mesh", "frame", "--triangle", "0"],
        true,
    );
    let probe = &result["controls"][0];
    assert_eq!(probe["name"], "radius");
    assert_eq!(probe["via"], json!(["nodes"]));
    assert_eq!(probe["topology_changed"], true);
    assert!(probe["surface_gap_mm"].as_f64().unwrap() > 0.3, "{probe}");
    assert!(probe["centroid_shift_mm"].is_null());
    let literal = source.replace(",radius]", ",11mm]");
    fs::write(dir.join("trial.mesh"), literal).unwrap();
    let unknown = exec(&dir, &["handles", "trial.mesh", "frame"], true);
    assert_eq!(unknown["controls"], json!([]));
    assert!(unknown["note"].is_string());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn json_trial_handoff_guards_plan_and_value() {
    let dir = setup("json");
    let model = json!({"name":"Trial","materials":{"m":{"color":"#999999","roughness":0.5}},
        "parts":[{"id":"base","material":"m","form":{"box":{"width":0.024,"height":0.01,"depth":0.003}}}]});
    fs::write(dir.join("panel.json"), model.to_string()).unwrap();
    let trial = exec(
        &dir,
        &[
            "trial",
            "panel.json",
            "base",
            "/parts/0/form/box/width=0.03",
            "--out",
            "preview",
        ],
        true,
    );
    assert_eq!(trial["blocked"], false);
    assert_eq!(trial["changed"]["parts"], json!(["base"]));
    let args: Vec<String> = serde_json::from_value(trial["prepare_args"].clone()).unwrap();
    let receipt = exec(
        &dir,
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
        true,
    );
    assert_eq!(receipt["from"], trial["source_revision"]);
    assert_eq!(receipt["edits"][0]["after"], 0.03);
    assert_eq!(
        fs::read_to_string(dir.join("panel.json")).unwrap(),
        model.to_string()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn survey_distinguishes_first_hit_from_adequate_resolution() {
    let dir = setup("surfaces");
    let obs = exec(
        &dir,
        &[
            "observe",
            "trial.mesh",
            "--width",
            "160",
            "--surface-pixels",
            "25600",
            "--part",
            "rail",
            "--no-closeups",
            "--out",
            "areas",
        ],
        true,
    );
    let summary = &obs["survey"]["surfaces"];
    let rows = read(&dir, &summary["manifest"]);
    assert_eq!(summary["regions"], 6);
    assert!(summary["undersampled"].as_u64().unwrap() > 0);
    for r in rows["regions"].as_array().unwrap() {
        assert_eq!(r["id"], "rail");
        assert_eq!(r["pixels"].as_array().unwrap().len(), 3);
        assert!(r["unseen_triangles"].as_u64() <= r["triangles"].as_u64());
        assert_ne!(r["status"], "sampled");
    }
    let suggested = summary["suggested_views"].as_array().unwrap();
    assert_eq!(suggested.len(), 3);
    for s in suggested {
        let view = read(&dir, &s["camera"]);
        assert_eq!(view["width"], 160);
        assert!(view["span"].as_f64().unwrap() > 0.);
        let pick = exec(
            &dir,
            &[
                "pick",
                "trial.mesh",
                "80",
                "80",
                "--view",
                s["camera"].as_str().unwrap(),
            ],
            true,
        );
        assert_eq!(
            s["verified_hit"],
            pick["id"] == s["id"] && pick["triangle"] == s["triangle"]
        );
    }
    fs::remove_dir_all(dir).unwrap();
}
