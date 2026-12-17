use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command};

struct Fixture(PathBuf);
const ROOT: &str = "asset Tool:\n    include \"module.mesh\"\n    include \"guard.mesh\"\n";
const MODULE: &str = "paint = material() # 1mm\r\ncomponent support():\r\n    rail = box(30mm,\r\n        8mm,30mm).offset(x=-4mm).material(paint) # Ø 30mm\r\nfor i in range(2):\r\n    mount = support().offset(0,i*20mm,0)\r\n";

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("mw-includes-{}-{name}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("tool.mesh"), ROOT).unwrap();
        fs::write(dir.join("module.mesh"), MODULE).unwrap();
        fs::write(
            dir.join("guard.mesh"),
            "guard = box(1mm,1mm,1mm).material(paint)\n",
        )
        .unwrap();
        Self(dir)
    }
    fn cli(&self, args: &[&str], ok: bool) -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_meshwright"))
            .current_dir(&self.0)
            .args(args)
            .output()
            .unwrap();
        assert_eq!(
            out.status.success(),
            ok,
            "{args:?}: {} {}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(if out.stdout.is_empty() {
            &out.stderr
        } else {
            &out.stdout
        })
        .unwrap()
    }
    fn discover(&self) -> Value {
        self.cli(&["handles", "tool.mesh", "mount_0_rail"], true)
    }
    fn module(&self) -> String {
        fs::read_to_string(self.0.join("module.mesh")).unwrap()
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn included_token_trial_and_history() {
    let f = Fixture::new("roundtrip");
    let result = f.discover();
    let controls = result["controls"].as_array().unwrap();
    let width = controls
        .iter()
        .find(|r| r["label"] == "rail.width")
        .unwrap();
    assert_eq!(width["value"], 30.0);
    assert_eq!(width["changed"], 2);
    assert_eq!(width["affected"], json!(["mount_0_rail", "mount_1_rail"]));
    let offset = controls
        .iter()
        .find(|r| r["label"] == "rail.offset.x")
        .unwrap();
    assert_eq!(offset["value"], -4.0);
    assert!(
        offset["source"]
            .as_str()
            .unwrap()
            .ends_with("module.mesh:4")
    );
    let edit = format!("{}=32", width["name"].as_str().unwrap());
    f.cli(
        &[
            "trial",
            "tool.mesh",
            "mount_0_rail",
            &edit,
            "--protect",
            "mount_1_rail",
            "--out",
            "blocked",
        ],
        false,
    );
    let trial = f.cli(
        &[
            "trial",
            "tool.mesh",
            "mount_0_rail",
            &edit,
            "--protect",
            "guard",
            "--out",
            "view",
        ],
        true,
    );
    assert_eq!(trial["blocked"], false);
    assert_eq!(trial["changed"]["count"], 2);
    let argv: Vec<_> = trial["prepare_args"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect();
    let proposal = f.cli(&argv, true);
    let receipt = argv[3];
    assert_eq!(f.module(), MODULE);
    f.cli(&["history", "tool.mesh", "apply", receipt], true);
    assert_eq!(f.module(), MODULE.replacen("30mm", "32mm", 1));
    assert_eq!(
        f.cli(&["history", "tool.mesh", "revision"], true)["revision"],
        proposal["to"]
    );
    f.cli(&["history", "tool.mesh", "undo", receipt], true);
    assert_eq!(f.module(), MODULE);
    f.cli(&["history", "tool.mesh", "redo", receipt], true);
    assert_eq!(fs::read_to_string(f.0.join("tool.mesh")).unwrap(), ROOT);
}

#[test]
fn included_token_guarded_against_stale_and_forged_target() {
    let f = Fixture::new("guard");
    let r = f.discover();
    let token = r["controls"][0]["name"].as_str().unwrap();
    let e = format!("{token}=12");
    f.cli(&["history", "tool.mesh", "prepare", "receipt", &e], true);
    let mut forged: Value =
        serde_json::from_slice(&fs::read(f.0.join("receipt")).unwrap()).unwrap();
    forged["include"] = json!(f.0.join("guard.mesh"));
    fs::write(f.0.join("false"), forged.to_string()).unwrap();
    f.cli(&["history", "tool.mesh", "apply", "false"], false);
    let drift = format!("# new heading\n{MODULE}");
    fs::write(f.0.join("module.mesh"), &drift).unwrap();
    f.cli(&["history", "tool.mesh", "apply", "receipt"], false);
    f.cli(&["history", "tool.mesh", "prepare", "later", &e], false);
    assert_eq!(f.module(), drift);
    fs::write(f.0.join("module.mesh"), MODULE).unwrap();
    fs::write(f.0.join("guard.mesh"), "# unrelated edit\n").unwrap();
    f.cli(&["history", "tool.mesh", "apply", "receipt"], false);
    assert_eq!(f.module(), MODULE);
}
