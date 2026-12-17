use glam::Vec3;
use meshwright::{CompileCache, Scene, compile, export, parse, spec::Asset};
fn input(body: &str) -> Result<Asset, String> {
    parse(&format!("asset Fitting:\n    m=material()\n    {body}"))
}
fn scene(body: &str, lod: u8) -> Result<Scene, String> {
    let a = input(body)?;
    let s = compile(&a, lod)?;
    export::glb(&a, &s)?;
    Ok(s)
}
fn error(body: &str) -> String {
    scene(body, 0).err().unwrap()
}

#[test]
fn envelope_uses_highest_hit_and_rebuilds_after_either_input_changes() {
    let s = r#"trim=box(0.8,0.02,0.3).refine(3).conform([low,high],smooth=0.1,clearance=3mm).material(m)
    low=box(1,0.1,1).material(m)
    high=box(0.35,0.16,1).material(m)"#;
    let mut cache = CompileCache::default();
    let a = cache.compile(&input(s).unwrap(), 0).unwrap();
    let b = &a.parts["trim"];
    let [lo, hi] = b.bounds();
    assert!((lo.y - 0.103).abs() < 1e-5 && (hi.y - 0.183).abs() < 1e-5);
    assert!((b.mesh.deformation[0]["min_sample_gap_mm"].as_f64().unwrap() - 3.).abs() < 1e-4);
    let next = s.replace("0.16", "0.2");
    let edited = cache.compile(&input(&next).unwrap(), 0).unwrap();
    assert_eq!(cache.reused(), 1);
    assert!((edited.parts["trim"].bounds()[1].y - 0.223).abs() < 1e-5);
    assert_eq!(
        scene(&next, 0).unwrap().parts["trim"].mesh.points,
        edited.parts["trim"].mesh.points
    );
    assert!(error(&s.replace("[low,high]", "[low,absent]")).contains("missing dependency"));
    assert!(error(&s.replace("[low,high]", "[low,low]")).contains("distinct"));
    assert!(error(&s.replace("[low,high]", "[]")).contains("distinct"));
    assert!(error(&s.replace("clearance=3mm", "clearance=-3mm")).contains("clearance"));
}

#[test]
fn drape_requires_a_bounded_gap_and_preserves_thickness() {
    let s = r#"cloth=box(1,0.02,0.3).refine(4).drape([a,b],span=0.3,sag=0.04,offset=1mm).material(m)
    a=box(0.5,0.2,0.5).offset(x=-0.35).material(m)
    b=box(0.5,0.2,0.5).offset(x=0.35).material(m)"#;
    for lod in 0..=2 {
        let sc = scene(s, lod).unwrap();
        let m = &sc.parts["cloth"].mesh;
        let [lo, hi] = m.bounds();
        assert!((lo.y - 0.161).abs() < 1e-5 && (hi.y - 0.221).abs() < 1e-5);
        assert!(
            m.points
                .iter()
                .any(|p| p.x.abs() < 1e-6 && (p.y - 0.181).abs() < 1e-5)
        );
        assert!(m.deformation[0]["bridged_samples"].as_u64().unwrap() > 0);
    }
    assert!(error(&s.replace("span=0.3", "span=0.1")).contains("increase span"));
    assert!(error(&s.replace("[a,b]", "a")).contains("support"));
    assert!(error(&s.replace("span=0.3,", "")).contains("span"));
}

#[test]
fn wrap_scales_width_and_tracks_offset_rotated_target() {
    let s = r#"grip=box(0.7,0.1,0.01).wrap(bar,210deg,offset=2mm,phase=30deg,height=0.05).material(m)
    bar=cylinder(0.2,0.4,sides=48).offset(x=2).rotate(z=90deg).material(m)"#;
    for lod in 0..=2 {
        let sc = scene(s, lod).unwrap();
        let grip = &sc.parts["grip"];
        let [lo, hi] = grip.bounds();
        assert!(grip.mesh.points.len() > 8);
        assert!((lo.x - 1.7).abs() < 1e-5 && (hi.x - 1.8).abs() < 1e-5);
        for p in &grip.mesh.points {
            let r = Vec3::new(0., p.y, p.z).length();
            assert!((0.201..=0.21201).contains(&r), "{r}");
        }
    }
    assert!(error(&s.replace("210deg", "360deg")).contains("angle"));
    assert!(error(&s.replace("height=0.05", "height=0.3")).contains("misses bar"));
}

#[test]
fn follow_edge_samples_world_curve_and_tracks_panel_normal() {
    let s = r#"trim=box(0.02,0.01,1).follow_edge(panel_a.front,offset=1mm).material(m)
    panel_a=panel([[[-1,0,1],[0,0.2,1],[1,0,1]],[[-1,0,-1],[0,0.2,-1],[1,0,-1]]],[0,-0.01,0]).offset(x=2).material(m)"#;
    for edge in ["front", "rear", "left", "right"] {
        for reverse in ["true", "false"] {
            let src = s
                .replace("front", edge)
                .replace("1mm)", &format!("1mm,reverse={reverse})"));
            let sc = scene(&src, 0).unwrap();
            let [lo, hi] = sc.parts["trim"].bounds();
            if matches!(edge, "front" | "rear") {
                assert!((hi.y - 0.211).abs() < 1e-5 && lo.x <= 1. && hi.x >= 3.);
            } else {
                assert!(hi.y > 0.010 && lo.z <= -1. && hi.z >= 1.);
            }
        }
    }
    let alias = s.replace("follow_edge(", "follow(");
    let inverted = scene(&alias.replace("[0,-0.01,0]", "[0,0.01,0]"), 0).unwrap();
    let [bottom, top] = inverted.parts["trim"].bounds();
    assert!(bottom.y < 0. && top.y < 0.2);
    assert_eq!(
        scene(&alias, 0).unwrap().parts["trim"].mesh.points,
        scene(s, 0).unwrap().parts["trim"].mesh.points
    );
    let raw = s.replace(
        "panel_a.front",
        "[[1,0,0],[1,0,1],[1,0,2]],region=[0.2,0.8]",
    );
    let b = scene(&raw, 0).unwrap().parts["trim"].bounds();
    assert!((b[0].z - 0.4).abs() < 1e-5 && (b[1].z - 1.6).abs() < 1e-5);
    assert!(error(&s.replace("panel_a.front", "[[0,0,0],[0,0,0]]")).contains("repeated"));
    assert!(error(&s.replace("front", "missing")).contains("front"));
}

#[test]
fn wire_forms_lower_identically() {
    for (op, obj) in [
        (
            "conform([x,y],0.01,smooth=0.03,clearance=0.002)",
            r#"{"conform":{"target":["x","y"],"offset":0.01,"smooth":0.03,"clearance":0.002}}"#,
        ),
        (
            "drape(x,0.2,0.05)",
            r#"{"drape":{"target":"x","span":0.2,"sag":0.05}}"#,
        ),
        (
            "wrap(x,120deg,phase=20deg)",
            r#"{"wrap":{"target":"x","angle":120,"phase":20}}"#,
        ),
        (
            "follow_edge(x.left,reverse=true)",
            r#"{"follow_edge":{"edge":"x.left","reverse":true}}"#,
        ),
    ] {
        let json = r##"{"name":"Sample","materials":{"m":{"color":"#abcdef","roughness":0.5}},
        "parts":[{"id":"test","material":"m","form":{"box":{"width":1,"height":1,"depth":1}},
        "modifiers":[OBJ]}]}"##
            .replace("OBJ", obj);
        let a: Asset = serde_json::from_str(&json).unwrap();
        let b = input(&format!("test=box(1,1,1).{op}.material(m)")).unwrap();
        assert!(a.parts[0].modifiers == b.parts[0].modifiers);
    }
}

#[test]
fn sweep_witness_names_tight_segment_and_limit() {
    let e = error("hose=sweep([[0,0,0],[1,0,0],[1,0.2,0],[1,0.2,1]],0.02,0.15).material(m)");
    assert!(
        e.contains("Stations 1 and 2") && e.contains("below 0.099"),
        "{e}"
    );
    let e =
        error("hose=profile_sweep([[0,0,0],[1,0,0],[1,1,0]],[[0,[4,4]],[1,[4,4]]]).material(m)");
    assert!(
        e.contains("profile vertex") && e.contains("Scale both profile axes"),
        "{e}"
    );
}
