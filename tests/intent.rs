use serde_json::{Value, json};
use std::io::Write;
use std::process::{Command, Stdio};
use std::{fs, path::Path};

fn session(file: &Path, requests: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_meshwright"))
        .arg("agent")
        .arg(file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    writeln!(input, "{}", json!({"op":"reload","compact":true})).unwrap();
    for request in requests {
        writeln!(input, "{request}").unwrap();
    }
    drop(input);
    let response = child.wait_with_output().unwrap();
    assert!(response.status.success());
    let text = String::from_utf8(response.stdout).unwrap();
    let result: Vec<Value> = text
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(result[0]["ok"], true, "{text}");
    result[1..].to_vec()
}

#[test]
fn remember_a_repaired_bearing_across_sessions_and_detect_recurrence() {
    let dir = std::env::temp_dir().join(format!("mw-intent-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("mount.mesh");
    let source = r#"asset Test:
    m=material()
    slide=18mm
    support=box(40mm,2mm,25mm,.1mm).material(m)
    pad=cylinder(3mm,1.3mm,.08mm).material(m).attach(support.top).offset(x=slide)
    flag=box(5mm,3mm,4mm).material(m).offset(x=80mm)
"#;
    let recall = json!({"op":"recall","part":"support"});
    let note = json!({"op":"remember","note":{"id":"mount","part":"pad","why":"Prevent edge overhang",
        "evidence":["Top and section reviewed"],"unresolved":["underside"],"require_bearing":true}});
    fs::write(&file, source).unwrap();
    assert_eq!(session(&file, std::slice::from_ref(&note))[0]["ok"], false);
    let repaired = source.replace("18mm", "12mm");
    fs::write(&file, &repaired).unwrap();
    let result = session(
        &file,
        &[
            json!({"op":"batch","requests":[note]}),
            json!({"op":"remember","note":{"id":"../x","part":"pad","why":"bad"}}),
            note.clone(),
            note.clone(),
            recall.clone(),
        ],
    );
    assert_eq!(result[0]["ok"], false);
    assert_eq!(result[1]["ok"], false);
    assert_eq!(result[2]["ok"], true, "{result:?}");
    assert_eq!(result[3]["ok"], false);
    assert_eq!(
        result[4]["records"][0]["note"]["why"],
        "Prevent edge overhang"
    );
    fs::write(&file, repaired.replace("80mm", "83mm")).unwrap();
    let r = session(&file, std::slice::from_ref(&recall));
    assert_eq!(r[0]["records"][0]["scope_unchanged"], true);
    assert_eq!(r[0]["records"][0]["check"]["ok"], true);
    fs::write(&file, source).unwrap();
    let r = session(&file, std::slice::from_ref(&recall));
    assert_eq!(r[0]["ok"], false);
    assert_eq!(r[0]["failed_checks"], 1);
    assert_eq!(r[0]["records"][0]["changed"], json!(["pad"]));
    assert!(r[0]["records"][0]["check"]["unsupported"].as_u64().unwrap() > 0);
    fs::write(&file, repaired.replace("pad=", "renamed=")).unwrap();
    let r = session(&file, &[recall]);
    assert_eq!(r[0]["ok"], false);
    assert_eq!(r[0]["records"][0]["removed"], json!(["pad"]));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn keep_the_exact_check_suggested_by_an_inferred_repair() {
    let dir = std::env::temp_dir().join(format!("mw-intent-apply-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("mount.mesh");
    let source = r#"asset Test:
    m=material()
    slide=18mm
    support=box(40mm,2mm,25mm,.1mm).material(m)
    pad=cylinder(3mm,1.3mm,.08mm).material(m).attach(support.top).offset(x=slide)
    flag=box(5mm,3mm,4mm).material(m).offset(x=80mm)
"#;
    fs::write(&file, source).unwrap();
    let run = |args: &[&str]| {
        let o = Command::new(env!("CARGO_BIN_EXE_meshwright"))
            .current_dir(&dir)
            .args(args)
            .output()
            .unwrap();
        assert!(o.status.success(), "{args:?} {o:?}");
        serde_json::from_slice::<Value>(&o.stdout).unwrap()
    };
    let result = run(&[
        "repair",
        "mount.mesh",
        "pad",
        "--protect",
        "support",
        "--width",
        "128",
        "--out",
        "repair",
    ]);
    let fix = &result["alternatives"][0];
    let request = &fix["remember_after_apply"];
    assert_eq!(request["note"]["require_bearing"], true);
    assert_eq!(
        session(&file, std::slice::from_ref(request))[0]["ok"],
        false
    );
    let args: Vec<_> = fix["prepare_args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect();
    run(&args);
    run(&["history", "mount.mesh", "apply", args[3]]);
    assert_eq!(session(&file, std::slice::from_ref(request))[0]["ok"], true);
    let recall = || session(&file, &[json!({"op":"recall"})])[0].clone();
    assert_eq!(recall()["failed_checks"], 0);
    run(&["history", "mount.mesh", "undo", args[3]]);
    assert_eq!(recall()["failed_checks"], 1);
    run(&["history", "mount.mesh", "redo", args[3]]);
    let fixed = fs::read_to_string(&file).unwrap();
    fs::write(&file, fixed.replace("80mm", "83mm")).unwrap();
    assert_eq!(recall()["failed_checks"], 0);
    assert_eq!(recall()["records"][0]["scope_unchanged"], true);
    fs::remove_dir_all(dir).unwrap();
}
