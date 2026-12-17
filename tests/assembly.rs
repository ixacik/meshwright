use glam::Vec3;
use meshwright::{compile, parse, review, warnings};
use serde_json::{Value, json};
fn model(body: &str) -> String {
    format!("asset Assembly:\n    m = material()\n    {body}\n")
}
fn audit(src: &str) -> Value {
    let a = parse(src).unwrap();
    let scene = compile(&a, 0).unwrap();
    warnings::audit(&a, &scene, 0, false)
}
#[test]
fn tilted_array_survives_host_edits_and_rejects_overflow() {
    for width in [37, 52] {
        let s = model(&format!(
            r#"sink = box(14mm,4mm,{width}mm).material(m).rotate(z=90)
    slat = box(13mm,3mm,1.58mm).rotate(y=14).material(m)
        .distribute(11,sink.top,"z",.4mm,-.24mm,true).joint(sink,.3mm,"y")"#
        ));
        let a = parse(&s).unwrap();
        let scene = compile(&a, 0).unwrap();
        let z = width as f32 / 2000. - 0.0004;
        assert!((scene.parts["slat_0"].bounds()[0].z + z).abs() < 1e-6);
        assert!((scene.parts["slat_10"].bounds()[1].z - z).abs() < 1e-6);
        assert_eq!(
            review::assembly_checks(&a, &scene)
                .iter()
                .filter(|v| v["ok"] == true)
                .count(),
            11
        );
        assert_eq!(review::physical::discover(&a, &scene, &[])["crossings"], 0);
        let impossible = parse(&s.replace("(11,sink", "(60,sink")).unwrap();
        assert!(compile(&impossible, 0).err().unwrap().contains("mm more"));
        assert_eq!(audit(&s.replace(".3mm,", ".1mm,"))["failed_fits"], 11);
    }
}
#[test]
fn paired_outlier_grouped_by_source_even_with_no_declared_checks() {
    let src = model(
        r#"for x in [-2,2]:
        for j in range(11):
            blade = box(.4,1,.1).offset(x,0,j*.2).rotate(x=14).material(m)
        stop = box(.6,1,.2).offset(x,.3,2.38).material(m)"#,
    );
    for (s, n) in [(&src, 2), (&src.replace("2.38", "2.44"), 0)] {
        let a = parse(s).unwrap();
        let scene = compile(&a, 0).unwrap();
        let r = review::physical::discover(&a, &scene, &[]);
        assert_eq!(r["crossings"], n, "{r}");
        if n > 0 {
            assert_eq!(r["findings"][0]["affected"], 2);
            assert_eq!(r["findings"][0]["instances"], 22);
            assert!(r["findings"][0]["typical"].is_string());
        }
    }
}
#[test]
fn continuous_slide_reports_a_child_blocked_only_midway() {
    let s = model(
        r#"drawer = box(.1,.1,.1).material(m).slide("x",1,against=["stop"])
    grip = box(.1,.1,.1).attach(drawer.top).material(m)
    stop = box(.1,.04,.05).offset(.5,.12,0).material(m)"#,
    );
    let r = audit(&s);
    assert_eq!(r["failed_fits"], 1, "{r}");
    assert_eq!(r["fits"][0]["moving"], "grip");
    assert!((r["fits"][0]["fraction"].as_f64().unwrap() - 0.4_f64).abs() < 1e-5);
    assert_eq!(audit(&s.replace(".12,0", ".22,0"))["failed_fits"], 0);
    assert_eq!(
        audit(
            &s.replace(".12,0", ".22,0")
                .replace("1,against", "1,clearance=.03,against")
        )["failed_fits"],
        1
    );
}
#[test]
fn ladder_landing_reach_and_resize() {
    let s = model(
        r#"ground = box(4,.2,4).material(m)
    deck = box(2,.1,2).offset(y=3).material(m)
    ladder = box(.6,1,.07).material(m).between(ground.top,deck.top,start_offset=[0,0,1.035],end_offset=[0,0,1.035])
        .access([.6,.4],1.9,offset=[0,-.2,.235],against=["deck"])
    rail = cylinder(.03,.94).attach(deck.top).material(m).reach(deck.top,.9,1.1)"#,
    );
    for y in [3., 4.] {
        let src = s.replace("y=3", &format!("y={y}"));
        let a = parse(&src).unwrap();
        let scene = compile(&a, 0).unwrap();
        assert!(
            scene
                .anchor("ladder.top")
                .unwrap()
                .p
                .abs_diff_eq(Vec3::new(0., y + 0.1, 1.035), 1e-6)
        );
        assert_eq!(audit(&src)["failed_fits"], 0);
        assert_eq!(audit(&src.replace("1.035", ".931"))["failed_fits"], 1);
        assert_eq!(audit(&src.replace(".94", ".76"))["failed_fits"], 1);
    }
    let a = parse(&s.replace("ground.top", "ladder.bottom")).unwrap();
    assert!(compile(&a, 0).is_err());
}
#[test]
fn band_tracks_radius_and_silhouette_scales_with_size() {
    for r in [1, 3] {
        let s = model(&format!(
            r#"silhouette = [.5,1200]
    tank = cylinder({r},4).material(m)
    belt = ring(.1,.2,.3).band(tank,4cm).material(m)
    pin = cylinder(.003,.03).material(m).mount(tank.top)"#
        ));
        let a = parse(&s).unwrap();
        let scene = compile(&a, 0).unwrap();
        assert!((scene.parts["belt"].bounds()[1].x - r as f32 - 0.14).abs() < 1e-5);
        assert!(
            scene.parts["tank"].mesh.triangles.len() > scene.parts["pin"].mesh.triangles.len() * 3
        );
        let a =
            parse(&s.replace("silhouette =", "triangle_budget = 160\n    silhouette =")).unwrap();
        assert!(
            compile(&a, 0)
                .unwrap()
                .warnings
                .iter()
                .any(|w| w.starts_with("W318"))
        );
    }
}
#[test]
fn json_uses_the_same_assembly_solver() {
    let a=parse(&json!({"name":"A","silhouette":[0.5,1200],"materials":{"m":{"color":"#ffffff","roughness":0.4}},"parts":[
        {"id":"base","material":"m","form":{"box":{"width":2,"height":1,"depth":2}}},
        {"id":"cap","material":"m","form":{"box":{"width":0.5,"height":0.3,"depth":1}},"distribute":{"count":2,"across":"base.top","margin":0.1},"joint":{"host":"base","axis":"y","depth":0.01},"reach":{"datum":"base.top","min":0.1,"max":0.4}},
        {"id":"drawer","material":"m","form":{"box":{"width":0.2,"height":0.3,"depth":1}},"offset":[0,3,0],"slide":{"axis":"z","distance":1,"against":["cap_*"]}}
    ]}).to_string()).unwrap();
    let scene = compile(&a, 0).unwrap();
    let checks = review::assembly_checks(&a, &scene);
    assert_eq!(checks.len(), 5, "{checks:?}");
    assert!(checks.iter().all(|v| v["ok"] == true));
}
#[test]
fn sampled_door_and_automatic_approach_are_distinct_from_declared_tests() {
    let src = model(
        r#"door = box(.1,1,.1).material(m).hinge("z",0,90,samples=3,against=["wall"])
    wall = box(.2,.2,.08).material(m).offset(-.5,.4,.03)
    button = box(.2,.1,.2).material(m).offset(2,0,0)
    cover = box(.3,.1,.3).material(m).offset(2,.13,0)"#,
    );
    let r = audit(&src);
    assert_eq!(r["failed_fits"], 1, "{r}");
    assert_eq!(r["fits"][0]["method"], "sampled_rotation");
    assert_eq!(r["fits"][0]["fraction"], 0.5);
    let a = parse(&src.replace(",against=[\"wall\"]", "")).unwrap();
    let scene = compile(&a, 0).unwrap();
    let r = review::physical::discover(&a, &scene, &[]);
    for kind in ["travel", "possible_obstruction"] {
        assert!(
            r["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["kind"] == kind && f["state"] == "candidate"),
            "{r}"
        );
    }
}
#[test]
fn atlas_ink_is_local_and_sheet_bevels_are_balanced() {
    let src = r##"asset Test:
    paint = material("#416290",.4,size=[40mm,10mm],density=14000)
        .mask("print",text=[["A","B","","C"]],font_size=4mm,color="#ffffff")
    for i in range(4):
        tile = box(10mm,1mm,10mm).material(paint).uv("top",[.25,1],[i*.25,0]).offset(x=i*12mm)
    steel = material()
    sheet = plate([145mm,80mm,4mm],.53mm,bevel=.23mm).material(steel).offset(y=5mm)
"##;
    let scene = compile(&parse(src).unwrap(), 0).unwrap();
    assert!(
        !scene
            .warnings
            .iter()
            .any(|w| w.starts_with("W31") || w.starts_with("W301")),
        "{:?}",
        scene.warnings
    );
    let bad = compile(&parse(&src.replace("\"B\"", "\"BBBBBBBB\"")).unwrap(), 0).unwrap();
    let flags = bad
        .warnings
        .iter()
        .filter(|w| w.starts_with("W314"))
        .collect::<Vec<_>>();
    assert!(
        !flags.is_empty() && flags.iter().all(|w| w.contains("tile_1")),
        "{flags:?}"
    );
}

#[test]
fn shared_hardware_library_compiles_with_joint_and_access_checks() {
    let body = r#"include "examples/components/assembly.mesh"
    grill = louvers(80mm,60mm,12,10,m,m).offset(x=1)
    knob = knurled_dial(.03,.02,m,m).offset(x=2)
    screw = socket_screw(.008,m,m).offset(x=3)
    pad = angle_bracket(.08,.05,.1,.005,m).offset(x=4)
    jack = connector(.02,.04,m,m).offset(x=5)
    floor = box(2,.1,2).material(m)
    landing = box(.05,.1,.05).material(m).offset(y=3)
    steps = fixed_ladder(floor.top,landing.top,.6,11,.4,m)
    a = box(.1,.1,.1).offset(x=6).material(m)
    b = box(.1,.1,.1).offset(x=7).material(m)
    cord = cable_run(a.top,b.top,.01,.04,m)
"#;
    let (a, _) = meshwright::parse_for_pick(&model(body), Some("guide.mesh".as_ref())).unwrap();
    let scene = compile(&a, 0).unwrap();
    let checks = review::assembly_checks(&a, &scene);
    assert!(
        checks.len() >= 26 && checks.iter().all(|v| v["ok"] == true),
        "{checks:?}"
    );
}
#[test]
fn eye_position_changes_silhouette_density() {
    let s = model(
        r#"silhouette = [.3,1200,[0,0,0]]
    near = cylinder(.3,1).offset(x=2).material(m)
    far = cylinder(.3,1).offset(x=20).material(m)"#,
    );
    let scene = compile(&parse(&s).unwrap(), 0).unwrap();
    assert!(scene.parts["near"].mesh.triangles.len() > scene.parts["far"].mesh.triangles.len() * 2);
}
#[test]
fn doctor_prioritizes_failed_access_and_draws_the_envelope() {
    use std::{fs, process::Command};
    let d = std::env::temp_dir().join(format!("mw-access-review-{}", std::process::id()));
    fs::create_dir_all(&d).unwrap();
    let path = d.join("access.mesh");
    let body = model(
        r#"ladder = box(.6,3,.07).material(m).offset(z=.931)
        .access([.6,.4],1.9,offset=[0,-.2,.235],against=["deck"])
    deck = box(2,.1,2).offset(y=2.9).material(m)"#,
    );
    fs::write(&path, body).unwrap();
    let cmd = Command::new(env!("CARGO_BIN_EXE_meshwright"))
        .arg("doctor")
        .arg(path)
        .args(["--physical", "--require", "access", "--out"])
        .arg(&d)
        .output()
        .unwrap();
    assert_eq!(cmd.status.code(), Some(1));
    let r: Value = serde_json::from_slice(&cmd.stdout).unwrap();
    let f = &r["levels"][0]["physical"]["findings"][0];
    assert_eq!(f["kind"], "access", "{f}");
    assert_eq!(f["state"], "failed");
    assert_eq!(f["other"], "deck");
    let svg = fs::read_to_string(f["sheet"].as_str().unwrap()).unwrap();
    assert!(svg.contains("stroke-dasharray") && svg.contains("Section at witness"));
    assert!(std::path::Path::new(f["camera"].as_str().unwrap()).is_file());
    fs::remove_dir_all(d).unwrap();
}

#[test]
fn buried_part_is_distinct_from_a_surface_crossing() {
    let src = model(
        r#"case = box(2,2,2).material(m)
    pin = box(.1,.1,.1).offset(y=1).material(m)"#,
    );
    let a = parse(&src).unwrap();
    let r = review::physical::discover(&a, &compile(&a, 0).unwrap(), &[]);
    assert_eq!(r["crossings"], 0);
    assert_eq!(r["possible_enclosures"], 1);
}

#[test]
fn guide_examples_are_executable_and_pass_their_checks() {
    for chunk in include_str!("../docs/assembly.md")
        .split("```mesh\n")
        .skip(1)
    {
        let code = chunk.split("```").next().unwrap();
        let r = audit(code);
        assert_eq!(r["ok"], true, "{r}");
    }
}
