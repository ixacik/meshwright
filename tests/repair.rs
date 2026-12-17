use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command};

const SOURCE: &str = r##"asset Test:
    m = material("#ffeeed",.4)
    slide = 18mm
    width = 40mm
    land = 2.9mm
    guard = box(width,2mm,25mm,.1mm).material(m)
    head = cylinder(3mm,1.3mm,.08mm).material(m).seat(guard.top,radius=land).offset(x=slide)
"##;

struct Fixture(PathBuf);
impl Fixture {
    fn new(name: &str, source: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("mw-repair-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("test.mesh"), source).unwrap();
        Self(dir)
    }
    fn cli(&self, args: &[&str], ok: bool) -> Value {
        let o = Command::new(env!("CARGO_BIN_EXE_meshwright"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(o.status.success(), ok, "{args:?}: {o:?}");
        serde_json::from_slice(&o.stdout).unwrap()
    }
    fn repair(&self, arguments: &[&str], ok: bool) -> Value {
        let mut args = vec!["repair", "test.mesh", "head", "--width", "128"];
        args.extend_from_slice(arguments);
        let r = self.cli(&args, ok);
        assert_eq!(r["ok"], ok, "{r}");
        let manifest = self.0.join(r["manifest"].as_str().unwrap());
        let recorded: Value = serde_json::from_slice(&fs::read(manifest).unwrap()).unwrap();
        assert_eq!(recorded, r);
        r
    }
    fn plan(&self, minimum: i32) {
        let plan = json!({"contracts":[{"name":"stop","goals":[{"from":"guard.origin","to":"head.origin","measure":"x","relation":"at_least","target":minimum,"tolerance":0.001}]}]});
        fs::write(self.0.join("test.review.json"), plan.to_string()).unwrap();
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn seat_proposals_have_evidence_and_replay_through_guarded_history() {
    let f = Fixture::new("basic", SOURCE);
    f.plan(13);
    let r = f.repair(
        &["slide=0,18", "--out", "repair", "--protect", "guard"],
        true,
    );
    assert_eq!(r["committed"], false);
    assert_eq!(r["before"]["failed_fits"], 1);
    let results = r["alternatives"].as_array().unwrap();
    assert_eq!(results.len(), 2, "{r}");
    assert_ne!(results[0]["fingerprint"], results[1]["fingerprint"]);
    for a in results {
        let x = a["edits"]["slide"].as_f64().unwrap();
        assert!((13.0..=17.1).contains(&x));
        assert_eq!(a["review"]["ok"], true);
        assert_eq!(a["fits"][0]["missing"], 0);
        assert_eq!(a["failed_fits"], 0);
        assert_eq!(a["survey"]["previous"], true);
        assert_eq!(a["changed"]["parts"], json!(["head"]));
        assert!(f.0.join(a["survey"]["sheet"].as_str().unwrap()).is_file());
    }
    let prepare = results[0]["prepare_args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect::<Vec<_>>();
    f.cli(&prepare, true);
    assert_eq!(fs::read_to_string(f.0.join("test.mesh")).unwrap(), SOURCE);
    f.cli(&["history", "test.mesh", "apply", prepare[3]], true);
    assert_eq!(
        f.cli(&["inspect", "test.mesh", "--audit"], true)["failed_fits"],
        0
    );
    f.cli(&["history", "test.mesh", "undo", prepare[3]], true);
    assert_eq!(fs::read_to_string(f.0.join("test.mesh")).unwrap(), SOURCE);
}
#[test]
fn rejects_broken_plans_protected_geometry_and_relaxed_checks() {
    let f = Fixture::new("fail", SOURCE);
    f.plan(18);
    for (control, why) in [
        ("width=40,60", "protected"),
        ("slide=0,18", "review"),
        ("land=0.1,2.9", "authored relationships"),
    ] {
        let r = f.repair(&[control, "--protect", "guard"], false);
        assert_eq!(r["alternatives"], json!([]));
        assert!(r["reason"].is_string());
        assert!(r["rejections"].to_string().contains(why), "{r}");
    }
    assert_eq!(fs::read_to_string(f.0.join("test.mesh")).unwrap(), SOURCE);
}
#[test]
fn automatically_discovers_controls_and_proves_actual_inferred_contact() {
    let model = SOURCE.replace(".seat(guard.top,radius=land)", ".attach(guard.top)");
    let f = Fixture::new("inferred", &model);
    let r = f.repair(&["--protect", "guard"], true);
    assert_eq!(r["automatic"], true);
    assert_eq!(r["before"]["bearing"]["kind"], "partial_bearing");
    for a in r["alternatives"].as_array().unwrap() {
        assert_eq!(a["bearing"]["unsupported"], 0);
        assert_eq!(a["remember_after_apply"]["note"]["part"], "head");
        assert_eq!(a["remember_after_apply"]["note"]["require_bearing"], true);
        assert!(a["edits"]["slide"].is_number());
        assert!(!a["edits"]["width"].is_number());
    }
    let absent = f.repair(&["slide=26,30"], false);
    assert!(
        absent["rejections"]
            .to_string()
            .contains("incomplete sampled bearing"),
        "{absent}"
    );
}
#[test]
fn json_pointer_repairs_require_no_native_syntax() {
    let model = json!({"name":"A","materials":{"m":{"color":"#ffffff","roughness":0.4}},"parts":[
        {"id":"guard","material":"m","form":{"box":{"width":0.04,"height":0.002,"depth":0.025}}},
        {"id":"head","material":"m","form":{"box":{"width":0.006,"height":0.002,"depth":0.006}},"on":"guard.top","seat":{"radius":0.0029},"offset":[0.018,0,0]}
    ]});
    let f = Fixture::new("json", &model.to_string());
    let r = f.repair(&["/parts/1/offset/0=0.01,0.018"], true);
    assert_eq!(r["alternatives"].as_array().unwrap().len(), 2);
    assert!(r["alternatives"][0]["edits"]["/parts/1/offset/0"].is_number());
}

#[test]
fn coupled_miss_needs_both_controls_and_sibling_changes_invalidate_preview() {
    let source = SOURCE
        .replace("    width =", "    back = 11mm\n    width =")
        .replace("offset(x=slide)", "offset(x=slide,z=back)");
    let f = Fixture::new("corner", &source);
    let r = f.repair(&["slide=12,18", "back=6,11", "--protect", "guard"], true);
    let first = &r["alternatives"][0];
    assert_eq!(first["edits"].as_object().unwrap().len(), 2);
    let args = first["prepare_args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect::<Vec<_>>();
    f.plan(17);
    let output = Command::new(env!("CARGO_BIN_EXE_meshwright"))
        .current_dir(&f.0)
        .args(&args)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(!f.0.join(args[3]).exists());
    assert_eq!(fs::read_to_string(f.0.join("test.mesh")).unwrap(), source);
}
#[test]
fn a_sibling_contract_can_be_the_only_failing_check() {
    let source = SOURCE.replace("slide = 18mm", "slide = 12mm");
    let f = Fixture::new("contract", &source);
    let quiet = f.repair(&["slide=12,16"], false);
    assert_eq!(quiet["trials"], 0);
    f.plan(15);
    let r = f.repair(&["slide=12,16"], true);
    assert_eq!(r["before"]["failed_fits"], 0);
    assert_eq!(r["before"]["review"]["ok"], false);
    assert_eq!(r["alternatives"][0]["review"]["ok"], true);
}

#[test]
fn agent_preserves_session_and_source_revisions_across_negative_or_zero_edits() {
    use std::{io::Write, process::Stdio};
    let model = SOURCE.replace("slide = 18mm", "slide = -18mm");
    let f = Fixture::new("agent", &model);
    let mut child = Command::new(env!("CARGO_BIN_EXE_meshwright"))
        .current_dir(&f.0)
        .args(["agent", "test.mesh"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    writeln!(input, "{}", json!({"op":"reload"})).unwrap();
    for (out, range) in [("negative", [-17, -14]), ("zero", [0, 16])] {
        writeln!(input,"{}",json!({"op":"repair","revision":1,"part":"head","ranges":{"slide":range},"out":out,"width":128,"protect":["guard"]})).unwrap();
    }
    drop(input);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    let rows = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|s| serde_json::from_str::<Value>(s).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(rows.len(), 3);
    for row in &rows[1..] {
        assert_eq!(row["ok"], true, "{row}");
        assert_eq!(row["revision"], 1);
        assert!(row["source_revision"].is_string());
        assert_eq!(row["committed"], false);
    }
    assert_eq!(rows[1]["source_revision"], rows[2]["source_revision"]);
    assert!(
        rows[1]["alternatives"][0]["edits"]["slide"]
            .as_f64()
            .unwrap()
            < 0.
    );
    assert_eq!(rows[2]["alternatives"][0]["edits"]["slide"], 0.);
    assert_eq!(fs::read_to_string(f.0.join("test.mesh")).unwrap(), model);
}
