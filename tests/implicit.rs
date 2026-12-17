use glam::Vec3;
use meshwright::{compile, field::Program, parse, parse_for_pick, spec::Form};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn example() -> &'static str {
    include_str!("../docs/implicit.md")
        .split_once("```mesh\n")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0
}

#[test]
fn branch_picks_edits_and_replay() {
    let (a, t) = parse_for_pick(example(), None).unwrap();
    let scene = compile(&a, 0).unwrap();
    let hook = &scene.parts["hook"];
    let mesh = &hook.mesh;
    let mut edges = BTreeMap::new();
    for &[a, b, c] in &mesh.triangles {
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let entries = edges.entry((u.min(v), u.max(v))).or_insert([0; 2]);
            entries[usize::from(u > v)] += 1;
        }
    }
    assert!(edges.values().all(|v| *v == [1, 1]));
    assert_eq!(mesh.points.len() + mesh.triangles.len(), edges.len() + 2);

    let pick = |target: Vec3| {
        let p = mesh
            .points
            .iter()
            .min_by(|a, b| {
                a.distance_squared(target)
                    .total_cmp(&b.distance_squared(target))
            })
            .unwrap();
        let mut hit = json!({"id":"hook","position":hook.frame.point(*p)});
        t.annotate(&scene, &mut hit);
        hit["design"].clone()
    };
    let root = pick(Vec3::new(0.022, 0.008, 0.));
    let tip = pick(Vec3::new(0.012, 0.029, 0.));
    assert_eq!(root["authored"]["controls"][0]["name"], "root", "{root}");
    assert_eq!(tip["authored"]["controls"][0]["name"], "terminal", "{tip}");
    assert_eq!(root["field"]["blends"].as_array().unwrap().len(), 1);
    assert_eq!(tip["field"]["blends"], json!([]));
    let labels = tip["field"]["contributors"].as_array().unwrap();
    assert!(
        labels
            .iter()
            .any(|v| v["name"] == "skin.branch" && v["lines"] == json!([10, 10])),
        "{tip}"
    );
    assert!(
        labels.iter().any(|v| v["stations"] == json!([3, 4])),
        "{tip}"
    );
    let other = compile(
        &parse(&example().replace("root = 6mm", "root = 10mm")).unwrap(),
        0,
    )
    .unwrap();
    let tip_points = |m: &meshwright::Mesh| {
        m.points
            .iter()
            .filter(|v| v.y > 0.021)
            .copied()
            .collect::<Vec<_>>()
    };
    let other = &other.parts["hook"].mesh;
    assert_ne!(other.points, mesh.points);
    assert_eq!(tip_points(mesh), tip_points(other));
    let Form::Implicit(field) = &a.parts[0].form else {
        panic!()
    };
    assert!(field.program.eval(0.016, 0.021, 0.) > 0.001);
    let restored = compile(&parse(example()).unwrap(), 0).unwrap();
    assert_eq!(mesh.points, restored.parts["hook"].mesh.points);
}

#[test]
fn json_program_matches_text_and_rejects_bad_registers() {
    let doc = include_str!("../docs/implicit.md")
        .split_once("```json\n")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0;
    let form: Value = serde_json::from_str(doc).unwrap();
    let json = json!({"name":"Test","materials":{"mat":{"color":"#CCCCCC","roughness":0.55}},
        "parts":[{"id":"base","material":"mat","form":form}]});
    let source = "asset Test:\n    mat=material()\n    fn sphere(x,y,z)=length(x,y,z)-0.65\n    base=implicit(sphere,[-1,-1,-1],[1,1,1],32).material(mat)";
    let a = compile(&parse(source).unwrap(), 0).unwrap();
    let b = compile(&parse(&json.to_string()).unwrap(), 0).unwrap();
    assert_eq!(a.parts["base"].mesh.points, b.parts["base"].mesh.points);
    let file = std::env::temp_dir().join(format!("mw-field-study-{}.json", std::process::id()));
    let text = json.to_string();
    std::fs::write(&file, &text).unwrap();
    let (asset, trace) = parse_for_pick(&text, Some(&file)).unwrap();
    let handles = meshwright::matching::experiments::Study {
        asset: &asset,
        scene: &b,
        file: &file,
        lod: 0,
    }
    .probe_point(&trace, "base", Vec3::new(0.65, 0., 0.));
    std::fs::remove_file(file).unwrap();
    let info = handles.unwrap();
    assert_eq!(
        info["controls"][0]["name"],
        "/parts/0/form/implicit/program/code/4/value"
    );
    assert_eq!(info["field"]["controls"][0]["name"], "radius");
    assert!(info["controls"][0]["surface_gap_mm"].as_f64().unwrap() > 5.);
    for code in [
        json!([]),
        json!([{"op":"abs","args":[0]}]),
        json!([{"op":"constant"}]),
        json!([{"op":"noise","args":[]}]),
        json!([{"op":"x","path":[]}]),
        json!([{"op":"x","bad":0}]),
    ] {
        assert!(serde_json::from_value::<Program>(json!({"code":code})).is_err());
    }
}

#[test]
fn explicit_axes_csg_and_invalid_domains() {
    let src = "asset Test:\n    mat=material()\n    fn sample_x(t)=t\n    knots=sample(sample_x,-1,1,26)\n    fn cut(x,y,z)=smax(box(x,y,z,0.5,0.5,0.5),-length(x,y,0)+0.25,0.08)\n    base=implicit(cut,axes=[knots,knots,knots]).material(mat)";
    let mesh = compile(&parse(src).unwrap(), 0).unwrap();
    let m = &mesh.parts["base"].mesh;
    assert_eq!(m.points.len() * 2, m.triangles.len());
    for bad in [
        src.replace("knots,knots,knots", "knots,knots,[0,1,1,2]"),
        src.replace("0.5,0.5,0.5", "2,2,2"),
        src.replace("0.5,0.5,0.5", "0,0,0"),
        src.replace("axes=[knots,knots,knots]", "[-1,-1,-1],[1,1,1],768"),
        src.replace("0.08)", "-0.1)"),
        src.replace("length(x,y,0)", "cut(x,y,0)"),
    ] {
        assert!(parse(&bad).and_then(|a| compile(&a, 0)).is_err(), "{bad}");
    }
}

#[test]
fn paired_draped_inserts_change_only_the_selected_upper_lid() {
    let source = r#"asset Cover:
    include "components/implicit.mesh"
    clay = material()
    left = 5mm
    right = 5mm
    fn skin(x,y,z):
        u = abs(x)-21mm
        host = egg(x,y,z,48mm,25mm,25mm)
        orb = length(u,y,z-23mm)-11mm
        top = mix(left,right,smoothstep(-5mm,5mm,x))
        gap = aperture(u,y,8mm,bottom=4mm,top=top)
        return drape(host,orb,gap,z-23mm,2mm,softness=0.8mm,clearance=0.3mm)
    cover = implicit(skin,[-55mm,-33mm,-33mm],[55mm,33mm,42mm],90).material(clay)
"#;
    let build = |src: &str| {
        let (a, t) = parse_for_pick(src, Some("examples/Cover.mesh".as_ref())).unwrap();
        let scene = compile(&a, 0).unwrap();
        let Form::Implicit(skin) = &a.parts[0].form else {
            panic!()
        };
        let mut pick = json!({"id":"cover","position":[-0.021,0.005,0.035]});
        t.annotate(&scene, &mut pick);
        assert_eq!(
            pick["design"]["authored"]["controls"][0]["name"], "left",
            "{pick}"
        );
        (scene, skin.program.clone())
    };
    let (a, base) = build(source);
    let (b, edited) = build(&source.replace("left = 5mm", "left = 4mm"));
    for s in [&a, &b] {
        let m = &s.parts["cover"].mesh;
        assert_eq!(m.points.len() * 2, m.triangles.len() + 4);
    }
    let fixed = |scene: &meshwright::Scene| {
        scene.parts["cover"]
            .mesh
            .points
            .iter()
            .filter(|p| p.x > 0. || p.y < -0.005)
            .copied()
            .collect::<Vec<_>>()
    };
    assert_eq!(fixed(&a), fixed(&b));
    let exposed = |p: &Program| {
        (-75..=75)
            .flat_map(|x| (-37..=50).map(move |y| (x, y)))
            .filter(|&(x, y)| p.eval(-0.021 + x as f64 * 0.0001, y as f64 * 0.0001, 0.0345) > 0.)
            .count()
    };
    assert!(exposed(&edited) < exposed(&base));
}

#[test]
fn active_control_survives_lexical_cap_and_reassignment() {
    let source = r#"asset Select:
    clay=material()
    a=1mm
    b=2mm
    c=3mm
    d=4mm
    e=5mm
    f=6mm
    g=7mm
    h=8mm
    tip=12mm
    fn skin(x,y,z):
        r=max(a,b,c,d,e,f,g,h,tip)
        dist=length(x,y,z)
        dist-=r
        return dist
    body=implicit(skin,[-20mm,-20mm,-20mm],[20mm,20mm,20mm],24).material(clay)
"#;
    let (a, t) = parse_for_pick(source, None).unwrap();
    let scene = compile(&a, 0).unwrap();
    let mut hit = json!({"id":"body","position":[0.012,0.,0.]});
    t.annotate(&scene, &mut hit);
    let design = &hit["design"];
    assert_eq!(design["authored"]["truncated"], true);
    assert_eq!(design["authored"]["controls"][0]["name"], "tip");
    assert_eq!(design["field"]["active_controls"], json!(["tip"]));
    let items = design["field"]["contributors"].as_array().unwrap();
    assert!(
        items
            .iter()
            .any(|v| v["name"] == "skin.dist" && v["lines"] == json!([14, 14]))
    );
    assert!(
        items
            .iter()
            .any(|v| v["name"] == "skin.dist#2" && v["lines"] == json!([15, 15]))
    );
}
