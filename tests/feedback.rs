use serde_json::Value;
use std::{fs, process::Command};

const M: &str = r##"asset Room:
    red = material("#ff2211",grain=0.1)
    back = box(2,2,0.2).material(red)
    screen = box(1,2,0.2).material(red).offset(0.5,0,1)
"##;

#[test]
fn feedback_tracks_content_and_keeps_last_passing_check() {
    let dir = std::env::temp_dir().join(format!("mw-feedback-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let run = |source: &str, args: &[&str], ok: bool| {
        fs::write(dir.join("model.mesh"), source).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_meshwright"))
            .current_dir(&dir)
            .args(["check", "model.mesh", "--agent", "--since-last"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.success(), ok, "{:?}", out);
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    assert_eq!(run(M, &[], true)["baseline"], true);
    let r = run(
        M,
        &[
            "--part",
            "back",
            "--out",
            "inspect",
            "--min-visible",
            "0.45",
        ],
        true,
    );
    assert_eq!(r["changed"], 0);
    let c = &r["closeups"][0];
    assert_eq!(c["visible"], 0.5);
    assert_eq!(c["blocker"]["id"], "screen");
    assert!((c["blocker"]["max_depth_m"].as_f64().unwrap() - 1.).abs() < 1e-5);
    for f in ["view.json", "assembly.png", "isolated.png"] {
        assert!(dir.join("inspect/crop-1").join(f).is_file());
    }
    let edited = M.replace("0.5,0,1", "0.3,0,1");
    assert_eq!(
        run(&edited, &["--part", "back", "--min-visible", "0.9"], false)["ok"],
        false
    );
    let v = run(&edited, &["--out", "changed"], true);
    assert_eq!(v["changed"], 1);
    assert_eq!(v["edits"][0]["id"], "screen");
    assert_eq!(v["edits"][0]["delta"], 0);
    assert_eq!(v["closeups"][0]["id"], "screen");
    let recolor = edited.replace("ff2211", "0fdcba");
    assert_eq!(run(&recolor, &[], true)["changed"], 2);
    assert_eq!(run(&recolor, &["--lod", "2"], true)["baseline"], true);
    let one = recolor.split("    screen").next().unwrap();
    assert_eq!(run(one, &[], true)["removed_ids"][0], "screen");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn repeated_uvs_are_a_hint_and_json_works() {
    let src = r##"{"name":"Wall","materials":{"wall":{"color":"#999999","roughness":0.5,"variation":0.2}},"parts":[
      {"id":"block","material":"wall","form":{"cylinder":{"radius":0.4,"height":1}},"radial":{"count":6,"radius":2}}]}"##;
    let asset = meshwright::parse(src).unwrap();
    let scene = meshwright::compile(&asset, 0).unwrap();
    let rev = meshwright::render::feedback::Revision::capture(&asset, &scene);
    let (a, _) = rev.compare(None, 0);
    assert_eq!(a["repeated_uv"][0]["instances"], 6, "{a}");
    assert!(rev.compare(Some(&rev), 0).0["repeated_uv"].is_null());
}

#[test]
fn compact_session_keeps_parametric_pick_provenance_after_cache_hit() {
    use std::{io::Write, process::Stdio};
    let dir = std::env::temp_dir().join(format!("mw-feedback-cache-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("sample.mesh");
    fs::write(
        &file,
        r#"asset Demo:
    metal=material()
    width=1
    fn body(u,v):
        radius=width+gauss(v,0.5,0.25)*0.1
        return [radius*sin(360*u),v,radius*cos(360*u)]
    shell=parametric(body,24,10).material(metal)
"#,
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_meshwright"))
        .arg("agent")
        .arg(&file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let reload = r#"{"op":"reload","compact":true}"#;
    let pick = r#"{"op":"pick","view":"front","x":72,"y":72,"width":144}"#;
    writeln!(child.stdin.take().unwrap(),"{reload}\n{pick}\n{reload}\n{pick}\n{{\"op\":\"feedback\",\"part\":\"shell\",\"min_visible\":1}}").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let lines = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(lines.len(), 5);
    assert!(lines.iter().all(|l| l["ok"] == true), "{lines:?}");
    assert!(lines[0]["changed"].is_null());
    assert_eq!(lines[2]["changed_count"], 0);
    assert!(lines[2]["cached_expressions"].as_u64().unwrap() > 0);
    assert_eq!(lines[1]["design"]["parametric"]["function"], "body");
    assert_eq!(lines[1]["design"], lines[3]["design"]);
    assert_eq!(lines[4]["changed"], 0);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn pin_detects_occlusion_and_matching_views_retain_before_image() {
    let dir = std::env::temp_dir().join(format!("mw-pins-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let run = |s: &str, args: &[&str], ok: bool| {
        fs::write(dir.join("model.mesh"), s).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_meshwright"))
            .current_dir(&dir)
            .args([
                "check",
                "model.mesh",
                "--agent",
                "--since-last",
                "--out",
                "edits",
            ])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.success(), ok, "{:?}", out);
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    let a = run(M, &["--part", "back", "--pin"], true);
    assert_eq!(a["pins"]["tested"], 1);
    let image = fs::read(dir.join("edits/crop-1/assembly.png")).unwrap();
    let b = run(&M.replace("ff2211", "0066ff"), &["--part", "back"], true);
    assert_eq!(
        fs::read(dir.join(b["closeups"][0]["before"].as_str().unwrap())).unwrap(),
        image
    );
    let covered = M.replace("0.5,0,1", "0,0,1").replace("box(1,2", "box(2,2");
    let r = run(&covered, &[], false);
    assert_eq!(r["pins"]["failed"][0]["part"], "back");
    run(&covered, &["--part", "back", "--unpin"], true);
    fs::remove_dir_all(dir).unwrap();
}
