use meshwright::{CompileCache, compile, export, parse};
use std::{process::Command, sync::Arc};

#[test]
fn shared_meshes_preserve_picking_and_diverge_on_edits() {
    let source = r#"asset Keys:
    m = material()
    one = box(1,1,1).material(m)
    two = box(1,1,1).material(m).offset(x=2)
    three = box(1,1,1).material(m).offset(x=4).uv("top")
    four = box(1,1,1).material(m).offset(x=6).shading("flat")
"#;
    let mut cache = CompileCache::default();
    for width in [1, 2, 1] {
        let a = parse(&source.replace("two = box(1", &format!("two = box({width}"))).unwrap();
        let s = cache.compile(&a, 0).unwrap();
        let first = &s.parts["one"];
        assert_ne!(first.frame.p, s.parts["two"].frame.p);
        assert_eq!(Arc::ptr_eq(&first.mesh, &s.parts["two"].mesh), width == 1);
        for id in ["three", "four"] {
            assert!(!Arc::ptr_eq(&first.mesh, &s.parts[id].mesh));
        }
        let fresh = compile(&a, 0).unwrap();
        assert_eq!(
            export::glb(&a, &fresh).unwrap(),
            export::glb(&a, &s).unwrap()
        );
    }
}

#[test]
fn discovery_points_to_runnable_examples() {
    let cli = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_meshwright"))
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let guide = cli(&["guide", "--task", "laptop"]);
    assert!(guide.contains("macbook-compact.mesh"));
    let demo = guide
        .split("```python\n")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    assert_eq!(compile(&parse(demo).unwrap(), 0).unwrap().parts.len(), 17);
    assert!(cli(&["examples", "--feature", ".hinge"]).contains("macbook-compact.mesh"));
    assert!(cli(&["examples", "--feature", "engrave"]).contains(".engrave("));
    assert!(cli(&["describe", "plate"]).contains("plate("));
}

#[test]
fn build_strict_reports_a_coarse_only_corner_failure() {
    use std::{fs, io::Write, process::Stdio};
    let out = std::env::temp_dir().join(format!("mw-corner-fit-{}", std::process::id()));
    let src = r#"asset Deck:
    m = material()
    host = plate([200mm,110mm,8mm],1mm,[[[0,0],[160.7mm,99.2mm,6.35mm],0,0.21mm]]).material(m)
    pad = loft([[0,159.96mm,98.54mm,6.04mm],[0.24mm,159.96mm,98.54mm,6.04mm]])
        .material(m).fit_in(host,0,gap=0.25mm)
"#;
    let mut child = Command::new(env!("CARGO_BIN_EXE_meshwright"))
        .args(["build", "-", "--strict", "--summary", "--all-lods"])
        .arg(&out)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(src.as_bytes())
        .unwrap();
    let result = child.wait_with_output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    fs::remove_dir_all(out).unwrap();
    assert!(!result.status.success(), "{report}");
    assert_eq!(report["failed_fits"][0]["lod"], 2, "{report}");
}
