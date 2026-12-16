use meshwright::{compile, parse, parse_for_pick, review};
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Command, Stdio},
};

const BIN: &str = env!("CARGO_BIN_EXE_meshwright");
fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mw-agent-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}
const BADGE: &str = r##"asset Label:
    ink=material("#101010")
    paper=material("#ffffff",size=[60mm,20mm],density=12000)
        .mask("word",text="Type",font_size=5mm,at=[0.6,0.65],color="#000000")
    face=box(60mm,3mm,20mm).material(paper).uv("top").rotate(z=10)
    mark=box(3mm,1mm,4mm).material(ink).attach(face.ink(0.25,0,1,1,0.5)).offset(x=-18mm)
    dot=box(1mm,1mm,1mm).material(ink).attach(mark.top).offset(z=-4mm)
"##;

#[test]
fn ink_top_anchor_tracks_font_size_with_explicit_optical_offset() {
    let dir = temp("optical");
    for (size, shift, desired, pass) in [(5, 0, 0, true), (8, 1, 0, false), (8, 1, -1, true)] {
        let text = BADGE
            .replace("size=5mm", &format!("size={size}mm"))
            .replace("x=-18mm", &format!("x=-18mm,z={shift}mm"));
        let asset = parse(&text).unwrap();
        let metrics = meshwright::masks::text_metrics(&asset.materials["paper"]).unwrap();
        assert!(metrics[0]["labels"][0]["cap_height_mm"].as_f64().unwrap() > 3.);
        let scene = compile(&asset, 0).unwrap();
        let plan = dir.join("optics.json");
        fs::write(
            &plan,
            json!({"alignments":[{
            "name":"alignment","host":"face","body":["mark"],"decoration":["dot"],
            "ink":[[0.25,0],[1,1]],"offset":desired as f32*0.001,"tolerance":0.00005
        }],"zones":[{"name":"front","view":{"position":[0,0.1,0.05],"target":[0,0,0],"width":80}}]})
            .to_string(),
        )
        .unwrap();
        let result = review::run(&asset, &scene, 0, Some(&plan), &dir).unwrap();
        assert_eq!(result["ok"], pass, "{result}");
        let report: Value =
            serde_json::from_slice(&fs::read(dir.join("review.json")).unwrap()).unwrap();
        let check = report["geometry_checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["kind"] == "alignment")
            .unwrap();
        assert_ne!(check["whole_mm"], check["body_mm"]);
        assert_eq!(check["ok"], pass);
        assert!(scene.anchor("face.ink(0,0,0.1,0.1,0.5)").is_err());
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn components_follow_named_legends_and_pocket_landmarks() {
    let src = r##"asset Controls:
    include "examples/components/controls.mesh"
    layout=[["left","L",-10mm],["right","R",10mm],["home","Home",30mm]]
    atlas=material("#ffffff",size=[36mm,36mm],density=8000)
        .mask("letters",text=legend_grid(layout,2),font_size=3mm,color="#000000")
    steel=material()
    curve=[[0,1mm,-20mm],[0,0,0],[0,1mm,20mm]]
    for id,legend,x in layout:
        key=sculpted_key(18mm,18mm,9mm,0.4mm,atlas,legend_uv(layout,2,id),steel)
            .follow(curve,z=0).offset(x=x)
    panel=box(60mm,20mm,40mm).material(steel).offset(z=80mm)
        .pocket("bay",[20mm,14mm,1mm],6mm,at=[3mm,0],face="front")
    port=panel_socket(16mm,10mm,4mm,0.2mm,steel,steel).attach(panel.floor("bay"))
    badge=panel_mark(1mm,steel).attach(panel.top)
"##;
    let (a, t) = parse_for_pick(src, Some("agent-test.mesh".as_ref())).unwrap();
    for lod in 0..=2 {
        let scene = compile(&a, lod).unwrap();
        let mouth = scene.anchor("panel.mouth(bay)").unwrap();
        let floor = scene.anchor("panel.floor(bay)").unwrap();
        assert!((mouth.p - floor.p - mouth.normal() * 0.006).length() < 1e-7);
        assert!(scene.parts["port_flange"].frame.p.distance(floor.p) < 1e-7);
        assert!(
            scene
                .anchor("panel.inset(bay,0)")
                .unwrap()
                .p
                .distance(mouth.p)
                > 0.005
        );
        assert!(scene.anchor("panel.inset(bay,12345)").is_err());
        let mut pick = json!({"id":"key_1_crown"});
        t.annotate(&scene, &mut pick);
        assert_eq!(pick["design"]["bindings"][0]["id"], "right", "{pick}");
        let deformation = &scene.parts["key_1_crown"].mesh.deformation;
        assert!((deformation[0]["max_displacement_mm"].as_f64().unwrap() - 0.4).abs() < 0.001);
        let uv = &scene.parts["key_1_crown"].mesh.uv;
        // Top mapping parks sides and underside on the padded blank corner.
        let top = uv
            .iter()
            .flatten()
            .filter(|p| p.max_element() > 0.01)
            .collect::<Vec<_>>();
        assert!(!top.is_empty() && top.iter().all(|p| p.x >= 0.4999 && p.y <= 0.5001));
    }
    assert!(
        parse_for_pick(
            &src.replace("\"home\"", "\"left\""),
            Some("agent-test.mesh".as_ref())
        )
        .is_err()
    );
}

#[test]
fn server_pins_revisions_and_rechecks_after_occluder_moves() {
    let dir = temp("revision");
    let file = dir.join("engine.mesh");
    let src = "asset Demo:\n    m=material()\n    a=box(1,1,1).material(m)\n    b=box(1,1,1).material(m).offset(x=2,z=2)\n";
    fs::write(&file, src).unwrap();
    let plan = dir.join("plan.json");
    fs::write(&plan,json!({"zones":[{"name":"a","view":{"position":[0,0.5,6],"target":[0,0.5,0],"width":96,"span":1.5,"projection":"orthographic","crop":[46,46,4,4]},"allow":["a"]}]}).to_string()).unwrap();
    let mut child = Command::new(BIN)
        .arg("agent")
        .arg(&file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut send = |req: Value| -> Value {
        writeln!(child.stdin.as_mut().unwrap(), "{req}").unwrap();
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    };
    let reload = json!({"op":"reload"});
    let review = json!({"op":"review","plan":plan,"out":dir,"require":["visibility"]});
    assert_eq!(send(reload.clone())["revision"], 1);
    assert_eq!(send(review.clone())["ok"], true);
    fs::write(&file, src.replace("x=2", "x=0")).unwrap();
    let r = send(reload.clone());
    assert_eq!(r["changed"], json!(["b"]), "{r}");
    assert_eq!(r["reused"], 1);
    let r = send(
        json!({"op":"batch","revision":2,"requests":[{"op":"inspect","changed":true},{"op":"pick","view":"front","x":48,"y":48,"width":96,"stack":true},review]}),
    );
    assert_eq!(r["results"][0]["instances"], 1, "{r}");
    assert_eq!(r["results"][1]["id"], "b");
    assert_eq!(r["results"][1]["behind"][0]["id"], "a");
    assert_eq!(r["results"][2]["coverage"]["visibility"]["failed"], 1);
    assert_eq!(r["ok"], false);
    assert_eq!(send(json!({"op":"inspect","revision":1}))["ok"], false);
    fs::write(&file, "broken").unwrap();
    assert_eq!(send(reload)["revision"], 2);
    assert_eq!(
        send(json!({"op":"inspect","revision":2,"part":"a"}))["ok"],
        true
    );
    child.stdin.take();
    assert!(child.wait().unwrap().success());
    fs::write(&file, src.replace("x=2", "x=0")).unwrap();
    let checked = Command::new(BIN)
        .arg("doctor")
        .arg(&file)
        .arg("--plan")
        .arg(&plan)
        .arg("--out")
        .arg(&dir)
        .args(["--require", "visibility,fits", "--no-closeups"])
        .output()
        .unwrap();
    assert!(!checked.status.success());
    let clean: Value = serde_json::from_slice(&checked.stdout).unwrap();
    assert_eq!(clean["levels"][0]["coverage"], r["results"][2]["coverage"]);
    assert_eq!(clean["levels"][0]["missing"], json!(["fits"]));
    let report = dir.join("lod0/review.json");
    assert!(
        Command::new(BIN)
            .arg("explain")
            .arg(report)
            .args(["--issue", "1"])
            .output()
            .unwrap()
            .status
            .success()
    );
    for strict in [false, true] {
        let mut cmd = Command::new(BIN);
        cmd.arg("review").arg(&file).arg(&plan).arg(&dir);
        if strict {
            cmd.arg("--strict");
        }
        assert_eq!(cmd.output().unwrap().status.success(), !strict);
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn crossing_cache_invalidates_on_tolerance_and_movement() {
    let dir = temp("crossings");
    let file = dir.join("rules.json");
    let mut cache = review::ClearanceCache::default();
    let mut compiler = meshwright::CompileCache::default();
    let mut run = |x: f32, tolerance: f64| {
        let src = format!(
            "asset Pair:\n    m=material()\n    a=box(1,1,1).material(m)\n    b=box(1,1,1).material(m).offset({x},0.3,0.2)"
        );
        let asset = parse(&src).unwrap();
        let scene = compiler.compile(&asset, 0).unwrap();
        let plan = json!({"zones":[{"name":"View","view":{"position":[0,1,4],"target":[0,0,0],"width":64}}],
            "clearance_groups":[{"name":"Conflict","parts":["a"],"against":["b"],"tolerance":tolerance}]});
        fs::write(&file, plan.to_string()).unwrap();
        let report =
            review::run_cached(&asset, &scene, 0, Some(&file), &dir, None, Some(&mut cache))
                .unwrap();
        (
            report["coverage"]["clearance"]["failed"].as_u64().unwrap(),
            cache.reused,
        )
    };
    assert_eq!(run(0.3, 0.00001), (1, 0));
    assert_eq!(run(0.3, 0.00001), (1, 1));
    assert_eq!(run(0.3, 1.1), (0, 0));
    assert_eq!(run(0.35, 0.00001), (1, 0));
    assert_eq!(run(2., 0.00001), (0, 0));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn same_landmarks_for_json_and_mesh_and_no_floor_in_a_through_cut() {
    let a = parse(
        r#"asset Test:
    m=material()
    panel=box(1,0.1,1).material(m).pocket("bay",[0.6,0.4,0.01],0.05)
    support=box(0.1,0.01,0.1).material(m).attach(panel.floor("bay"))
"#,
    )
    .unwrap();
    let input = json!({"name":"Test","materials":{"m":{"color":"#999999","roughness":0.5}},"parts":[
        {"id":"panel","material":"m","form":{"box":{"width":1,"height":0.1,"depth":1}},"pockets":[{"name":"bay","outline":[0.6,0.4,0.01],"depth":0.05}]},
        {"id":"support","material":"m","form":{"box":{"width":0.1,"height":0.01,"depth":0.1}},"on":"panel.floor(bay)"}
    ]});
    let b = parse(&input.to_string()).unwrap();
    let left = compile(&a, 0).unwrap();
    let right = compile(&b, 0).unwrap();
    assert_eq!(
        left.parts["support"].frame.p,
        right.parts["support"].frame.p
    );
    let mut through = input;
    through["parts"].as_array_mut().unwrap().pop();
    through["parts"][0]["pockets"][0]["depth"] = json!(0);
    let scene = compile(&parse(&through.to_string()).unwrap(), 0).unwrap();
    assert!(scene.anchor("panel.mouth(bay)").is_ok());
    assert!(scene.anchor("panel.floor(bay)").is_err());
}

#[test]
fn discovery_distinguishes_untested_and_files_match_rank() {
    let dir = temp("discovery");
    let file = dir.join("fixture.mesh");
    fs::write(&file,"asset Discovery:\n    m=material()\n    cap=box(18mm,9mm,16mm).refine(2).bend(14,axis=\"x\").material(m).array(4,step=[0,0,25mm])\n").unwrap();
    let command = Command::new(BIN)
        .arg("doctor")
        .arg(&file)
        .arg("--out")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(command.status.success());
    let result: Value = serde_json::from_slice(&command.stdout).unwrap();
    assert_eq!(result["status"], "discovery_only");
    let level = &result["levels"][0];
    assert_eq!(level["causes"][0]["kind"], "possible_roll");
    assert_eq!(level["causes"][0]["count"], 4);
    assert_eq!(level["coverage"]["profiles"]["state"], "untested");
    assert!(dir.join("lod0/overview.png").exists());
    let report: Value =
        serde_json::from_slice(&fs::read(dir.join("lod0/review.json")).unwrap()).unwrap();
    for (i, issue) in report["issues"].as_array().unwrap().iter().enumerate() {
        assert_eq!(issue["number"], i + 1);
        if let Some(path) = issue["crop"].as_str() {
            assert!(path.ends_with(&format!("issue-{:03}.png", i + 1)));
            assert!(std::path::Path::new(path).exists());
        }
    }
    let render = Command::new(BIN)
        .arg("render")
        .arg(&file)
        .args(["--views", "top,low", "--out"])
        .arg(&dir)
        .arg("96")
        .output()
        .unwrap();
    assert!(render.status.success());
    assert!(dir.join("view-02.json").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn original_product_fixture_catches_all_four_misses_at_every_lod() {
    // The rejection is intentional. Keep the fixture independent of automatic
    // sidecar discovery so a normal build of the example remains possible.
    let dir = temp("classic");
    let run = Command::new(BIN)
        .args([
            "doctor",
            "examples/MacintoshClassic.mesh",
            "--all-lods",
            "--no-closeups",
            "--plan",
            "docs/classic-review/engine.json",
            "--require",
            "profiles,row_profiles,access,visibility,alignments,clearance",
            "--out",
        ])
        .arg(&dir)
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(1));
    let report: Value = serde_json::from_slice(&run.stdout)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&run.stderr)));
    assert_eq!(report["status"], "blocked");
    let levels = report["levels"].as_array().unwrap();
    assert_eq!(levels.len(), 3);
    for level in levels {
        assert_eq!(level["missing"], json!([]));
        for (category, count) in [
            ("profiles", 80),
            ("row_profiles", 1),
            ("access", 1),
            ("visibility", 1),
            ("alignments", 1),
            ("clearance", 17),
        ] {
            assert_eq!(
                level["coverage"][category]["failed"], count,
                "LOD {} {category}",
                level["lod"]
            );
        }
        let causes = level["causes"].as_array().unwrap();
        assert!(causes.iter().any(|c| c["blocker"] == "computer_housing"));
        assert!(
            causes
                .iter()
                .any(|c| c["kind"] == "alignment" && c["error_mm"].as_f64().unwrap().abs() > 1.5)
        );
        assert_eq!(level["coverage"]["fits"]["state"], "untested");
    }
    fs::remove_dir_all(dir).unwrap();
}
