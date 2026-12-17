use meshwright::{compile, parse, warnings};
use serde_json::{Value, json};

fn audit(source: &str) -> Value {
    let a = parse(source).unwrap();
    let s = compile(&a, 0).unwrap();
    warnings::audit(&a, &s, 0, false)
}

#[test]
fn seat_probes_measure_compression_tilt_and_misses() {
    let src = r##"asset Test:
    m = material("#abc123",.4)
    slab = box(60mm,5mm,30mm).material(m)
    pin = cylinder(5mm,4mm).material(m).seat(slab.top,4mm,compression=.4mm).offset(y=-.2mm)
"##;
    let r = audit(src);
    assert_eq!(r["ok"], true, "{r}");
    assert!((r["fits"][0]["penetration_mm"].as_f64().unwrap() - 0.2).abs() < 0.001);
    for edit in [".rotate(x=10deg)", ".offset(x=30mm)"] {
        let r = audit(&format!("{}{}", src.split(".offset").next().unwrap(), edit));
        assert_eq!(r["failed_fits"], 1, "{r}");
    }
}
#[test]
fn nest_tracks_the_insert_and_audits_movement() {
    let src = r##"asset Test:
    m = material("#abc123",.4)
    base = box(60mm,8mm,30mm).material(m)
    key = plate([14mm,10mm,1mm],3mm).nest(base,2mm,.25mm,at=[5mm,0]).material(m)
"##;
    for w in ["14mm", "22mm"] {
        let r = audit(&src.replace("14mm", w));
        assert_eq!(r["fit_count"], 1);
        assert_eq!(r["ok"], true, "{r}");
    }
    assert_eq!(
        audit(&format!("{}.offset(x=1mm)", src.trim_end()))["failed_fits"],
        1
    );
    let r=audit(&json!({"name":"A","materials":{"m":{"color":"#ffffff","roughness":0.4}},"parts":[
        {"id":"base","material":"m","form":{"box":{"width":2,"height":1,"depth":2}}},
        {"id":"cap","material":"m","form":{"box":{"width":1,"height":0.3,"depth":1}},"nest":{"host":"base","depth":0.1,"gap":0.01},"seat":{"radius":0.3}}
    ]}).to_string());
    assert_eq!(r["fit_count"], 2);
    assert_eq!(r["ok"], true, "{r}");
}
#[test]
fn print_follows_a_cylinder_and_is_reusable() {
    let src = r##"asset Test:
    m = material("#abc123",.4)
    can = cylinder(80mm,110mm).material(m)
    ink = print_on(can,[0,55mm,80mm],[0,0,1],[40mm,10mm]).material(m).label("Test",6mm,density=12000)
"##;
    let a = parse(src).unwrap();
    let scene = compile(&a, 0).unwrap();
    let mark = &scene.parts["ink"];
    assert_eq!(a.materials[&mark.material].alpha_cutoff, Some(0.5));
    assert!(mark.mesh.triangles.len() > 4);
    for v in &mark.mesh.points {
        assert!((v.x.hypot(v.z) - 0.080).abs() < 0.0003);
    }
    assert!(
        mark.mesh
            .uv
            .iter()
            .flatten()
            .all(|q| q.min_element() >= 0. && q.max_element() <= 1.)
    );
    meshwright::export::glb(&a, &scene).unwrap();
    let bad = parse(&src.replace("55mm", "455mm")).unwrap();
    assert!(compile(&bad, 0).err().unwrap().contains("missed host"));
}
#[test]
fn named_landmarks_guide_tangents_and_grain() {
    let src = r##"asset Test:
    m = material("#aaaaaa",.4)
    stock = profile_loft([[0,[[1,1],[1,-1],[-1,-1],[-1,1]]],[1,[[2,-1],[-2,-1],[-2,1],[0,1],[2,1]]]],
        landmarks=[["edge",[0,4]],["back",[2,1]]],tangents=[["edge",[0,0]]],grain=true).material(m)
"##;
    let a = parse(src).unwrap();
    let s = compile(&a, 0).unwrap();
    let mesh = &s.parts["stock"].mesh;
    assert!(mesh.points.len() > 10);
    let at = mesh
        .points
        .iter()
        .find(|p| p.y > 0. && p.y < 1. && p.x > 1. && p.z > 0.99)
        .unwrap();
    assert!(at.x < 1. + at.y);
    let bad = parse(&src.replace("edge\",[0,4]", "edge\",[0,9]")).unwrap();
    assert!(compile(&bad, 0).err().unwrap().contains("outside section"));
}
#[test]
fn stamps_over_slots_are_reported() {
    let src = r##"asset Test:
    m=material()
    stamp=plate([20mm,10mm,1mm],1mm,[[[0,0],[4mm,6mm,1mm],0,0]]).material(m)
        .engrave("I",4mm,offset=[5mm,0])
"##;
    let check = |s: &str| {
        compile(&parse(s).unwrap(), 0)
            .unwrap()
            .warnings
            .iter()
            .any(|w| w.starts_with("W314"))
    };
    assert!(!check(src));
    assert!(check(&src.replace("5mm,0", "0,0")));
}

#[test]
fn risk_groups_identical_copies_and_prioritizes_failed_seats() {
    let s = r##"asset Test:
    m=material()
    a=box(0.1,0.2,0.1).material(m)
    base=box(1,1,1).material(m)
    pin=cylinder(.01,.02).material(m).seat(base.top,.009).offset(y=.005).radial(4,.25)
"##;
    let a = parse(s).unwrap();
    let scene = compile(&a, 0).unwrap();
    let audit = warnings::audit(&a, &scene, 0, false);
    let risks = meshwright::render::feedback::rank(
        &a,
        &scene,
        &scene.parts.keys().cloned().collect::<Vec<_>>(),
        &audit,
    );
    assert_eq!(risks[0].reason, "seat");
    assert_eq!(risks[0].copies, 4);
}

#[test]
fn guide_realism_builds_with_declared_fits() {
    for block in include_str!("../docs/realism.md")
        .split("```python\n")
        .skip(1)
    {
        let s = block.split("```").next().unwrap();
        let a = parse(s).unwrap();
        let scene = compile(&a, 0).unwrap();
        let result = warnings::audit(&a, &scene, 0, false);
        assert_eq!(result["ok"], true, "{result}");
        assert!(
            !scene.warnings.iter().any(|w| w.starts_with("W31")),
            "{:?}",
            scene.warnings
        );
    }
}

#[test]
fn json_slope_limit_finds_an_abrupt_transition() {
    let v = json!({"name":"Steep","materials":{"m":{"color":"#ffffff","roughness":0.5}},"parts":[
      {"id":"handle","material":"m","form":{"profile_loft":{"sections":[[0,[[1,1],[1,-1],[-1,-1],[-1,1]]],[1,[[1,2],[1,-1],[-1,-1],[-1,2]]]],
        "landmarks":[["crown",0],["heel",2]],"grain":true,"tangents":[["crown",[0,0]]],"slope_limits":[["crown","z",0,1,25]]}}}
    ]});
    let a = parse(&v.to_string()).unwrap();
    let scene = compile(&a, 0).unwrap();
    assert!(
        scene
            .warnings
            .iter()
            .any(|s| s.starts_with("W317 handle crown"))
    );
}

#[test]
fn json_projection_checks_the_ink_material_and_side_frame() {
    let mut scene = json!({"name":"Mark","materials":{
        "lacquer":{"color":"#333333","roughness":0.3},
        "ink":{"color":"#ffffff","roughness":0.4,"alpha_cutoff":0.5,"size":[0.05,0.02],"masks":[
            {"id":"clear","rect":[[0,0],[1,1]],"alpha":0},
            {"id":"text","text":"TEST","font_size":0.01,"alpha":1}
        ]}},
        "parts":[{"id":"base","material":"lacquer","form":{"box":{"width":1,"height":1,"depth":1}}},
        {"id":"logo","material":"ink","form":{"print_on":{"host":"base","at":[0.5,0.5,0],"normal":[1,0,0],"span":[0.05,0.02]}}}]
    });
    let build = |s: &Value| compile(&parse(&s.to_string()).unwrap(), 0);
    let s = build(&scene).unwrap();
    assert!(s.parts["logo"].mesh.points.iter().all(|p| p.x > 0.5));
    scene["parts"][1]["material"] = json!("lacquer");
    assert!(build(&scene).err().unwrap().contains("alpha-masked"));
}

#[test]
fn sharing_a_pocket_keeps_component_placement() {
    let s = r##"asset Test:
    m=material()
    component switch():
        base=box(32mm,5mm,18mm).material(m)
        cap=cylinder(4mm,3mm,sides=6).nest(base,2mm,.15mm).material(m)
    bank=switch().rotate(x=90).offset(x=.7)
"##;
    let r = audit(s);
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["fits"][0]["host"], "bank_base");
}
