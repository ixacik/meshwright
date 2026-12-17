use meshwright::matching::history;
use serde_json::Value;
use std::{fs, path::PathBuf, process::Command};

struct Fixture(PathBuf);

const ROOT: &str = r#"asset Fit:
    include "support.mesh"
    heel = 40mm # editable
    inset = 14mm
    guard = box(heel,2mm,25mm,.1mm).material(m)
    pin = cylinder(3mm,1.3mm,.08mm).material(m).seat(guard.top,radius=2.9mm).offset(x=inset)
"#;

impl Fixture {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("mw-history-{}-{name}", std::process::id()));
        fs::create_dir(&path).unwrap();
        fs::write(path.join("fit.mesh"), ROOT).unwrap();
        fs::write(path.join("support.mesh"), "m = material()\n").unwrap();
        Fixture(path)
    }
    fn text(&self) -> String {
        fs::read_to_string(self.0.join("fit.mesh")).unwrap()
    }
    fn cli(&self, args: &[&str]) -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_meshwright"))
            .current_dir(&self.0)
            .args(["history", "fit.mesh"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    }
    fn reject(&self, args: &[&str], message: &str) {
        let before = self.text();
        let err = history::run(
            &self.0.join("fit.mesh"),
            &args
                .iter()
                .map(|arg| arg.replace("receipt", self.0.join("receipt").to_str().unwrap()))
                .collect::<Vec<_>>(),
        )
        .unwrap_err();
        assert!(err.contains(message), "{err}");
        assert_eq!(self.text(), before);
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn guarded_roundtrip_recompiles_both_sides_and_preserves_comments() {
    let f = Fixture::new("roundtrip");
    let rev = f.cli(&["revision"]);
    let p = f.cli(&[
        "prepare",
        "receipt",
        "heel=43",
        "--expect",
        rev["revision"].as_str().unwrap(),
    ]);
    assert_eq!(p["from"], rev["revision"]);
    assert_eq!(p["edits"][0]["unit"], "mm");
    assert_ne!(p["before"]["shape"], p["after"]["shape"]);
    assert_eq!(f.text(), ROOT);
    let r = f.cli(&["apply", "receipt"]);
    assert_eq!(r["revision"], p["to"]);
    assert_eq!(f.text(), ROOT.replace("heel = 40", "heel = 43"));
    f.reject(&["apply", "receipt"], "stale");
    let u = f.cli(&["undo", "receipt"]);
    assert_eq!(u["revision"], p["from"]);
    assert_eq!(f.text(), ROOT);
    let redo = f.cli(&["redo", "receipt"]);
    assert_eq!(redo["after"], p["after"]);
    fs::write(
        f.0.join("fit.mesh"),
        format!("{}# unrelated edit\n", f.text()),
    )
    .unwrap();
    f.reject(&["undo", "receipt"], "stale");
}

#[test]
fn changed_dependencies_and_receipt_reuse_abort_without_writing() {
    let f = Fixture::new("dependencies");
    let before = f.cli(&["prepare", "receipt", "heel=43"]);
    f.reject(&["prepare", "receipt", "heel=44"], "publish");
    fs::write(f.0.join("support.mesh"), "m = material() # changed\n").unwrap();
    f.reject(&["apply", "receipt"], "stale");
    f.reject(
        &[
            "prepare",
            "receipt",
            "heel=42",
            "--expect",
            before["from"].as_str().unwrap(),
        ],
        "stale",
    );
    fs::write(f.0.join("support.mesh"), "m = material()\n").unwrap();
    fs::write(f.0.join("fit.review.json"), "{}").unwrap();
    f.reject(&["apply", "receipt"], "stale");
    assert_eq!(f.text(), ROOT);
}

#[test]
fn fits_protection_and_neighbor_contract_are_gates() {
    let f = Fixture::new("blockers");
    f.reject(&["prepare", "receipt", "inset=18"], "failed fits");
    f.reject(
        &["prepare", "receipt", "heel=41", "--protect", "guard"],
        "protected part",
    );
    let plan = r#"{"contracts":[{"name":"inset","goals":[{"from":"guard.origin","to":"pin.origin","measure":"x","relation":"at_most","target":14.1,"tolerance":0.01}]}]}"#;
    fs::write(f.0.join("fit.review.json"), plan).unwrap();
    f.reject(&["prepare", "receipt", "inset=15"], "sibling review");
    assert!(!f.0.join("receipt").exists());
    let p = f.cli(&["prepare", "receipt", "inset=12", "--protect", "guard"]);
    assert_eq!(p["after"]["review"]["coverage"]["contracts"]["tested"], 1);
    fs::write(f.0.join("fit.review.json"), "{}").unwrap();
    f.reject(&["apply", "receipt"], "stale");
}

#[test]
fn json_pointer_edit_undo_restores_exact_original_whitespace() {
    let f = Fixture::new("json");
    let text = r##" {"name":"Case","materials":{"m":{"color":"#fffabb","roughness":0.5}},"parts":[{"id":"head","material":"m","form":{"cylinder":{"radius":0.5,"height":2.0}}}]} "##;
    fs::write(f.0.join("fit.mesh"), text).unwrap();
    f.cli(&["prepare", "receipt", "/parts/0/form/cylinder/radius=0.4"]);
    f.cli(&["apply", "receipt"]);
    assert_eq!(
        serde_json::from_str::<Value>(&f.text()).unwrap()["parts"][0]["form"]["cylinder"]["radius"],
        0.4
    );
    f.cli(&["undo", "receipt"]);
    assert_eq!(f.text(), text);
}

#[test]
fn stratocaster_heel_change_survives_review_undo_and_redo() {
    // All writes go to a private fixture, including the concurrent neck edit.
    let f = Fixture::new("heel");
    for (source, dest) in [
        ("stratocaster.mesh", "fit.mesh"),
        ("stratocaster.review.json", "fit.review.json"),
    ] {
        fs::copy(PathBuf::from("examples").join(source), f.0.join(dest)).unwrap();
    }
    fs::create_dir(f.0.join("materials")).unwrap();
    fs::copy(
        "examples/materials/electronics.mesh",
        f.0.join("materials/electronics.mesh"),
    )
    .unwrap();
    let parts = f.0.join("stratocaster");
    fs::create_dir(&parts).unwrap();
    for file in fs::read_dir("examples/stratocaster").unwrap() {
        let file = file.unwrap();
        if file.path().extension().is_some_and(|x| x == "mesh") {
            fs::copy(file.path(), parts.join(file.file_name())).unwrap();
        }
    }
    let original = f.text();
    let p = f.cli(&["prepare", "receipt", "heel_half=28.35"]);
    assert_eq!(p["before"]["ok"], true);
    assert_eq!(p["after"]["ok"], true);
    assert_ne!(p["before"]["shape"], p["after"]["shape"]);
    assert_eq!(p["after"]["review"]["coverage"]["clearance"]["failed"], 0);
    let a = f.cli(&["apply", "receipt"]);
    assert_eq!(a["after"], p["after"]);
    let applied = f.text();
    assert!(applied.contains("heel_half = 28.35mm"));
    let u = f.cli(&["undo", "receipt"]);
    assert_eq!(u["before"], p["before"]);
    assert_eq!(f.text(), original);
    let r = f.cli(&["redo", "receipt"]);
    assert_eq!(r["after"], p["after"]);
    assert_eq!(f.text(), applied);
    let neck = parts.join("neck.mesh");
    let edit = fs::read_to_string(&neck).unwrap() + "\n# external edit\n";
    fs::write(&neck, &edit).unwrap();
    f.reject(&["undo", "receipt"], "stale");
    assert_eq!(fs::read_to_string(neck).unwrap(), edit);
}

#[test]
fn revision_follows_match_plan_dependencies() {
    let f = Fixture::new("references");
    let model = f.0.join("fit.mesh");
    fs::write(
        f.0.join("fit.review.json"),
        r#"{"reference_plan":"refs/study.json"}"#,
    )
    .unwrap();
    let refs = f.0.join("refs");
    fs::create_dir(&refs).unwrap();
    fs::write(refs.join("study.json"),r#"{"views":[{"name":"front","camera":"front.json","photo":"reference.png","mask":"mask.png"}]}"#).unwrap();
    let mut revision = history::revision(&model).unwrap();
    for input in ["front.json", "reference.png", "mask.png"] {
        fs::write(refs.join(input), "sample").unwrap();
        let next = history::revision(&model).unwrap();
        assert_ne!(revision, next);
        revision = next;
    }
}
