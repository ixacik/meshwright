use glam::Vec3;
use meshwright::{Scene, compile, diagnostics, export, parse};
fn scene(body: &str, lod: u8) -> Result<Scene, String> {
    let s = format!("asset Surfacing:\n    lightmap = 512\n    m = material()\n    {body}");
    let a = parse(&s)?;
    let sc = compile(&a, lod)?;
    export::glb(&a, &sc)?;
    Ok(sc)
}
#[test]
fn bridge_follows_world_edges_and_supports_uv_anchors() {
    let s = r#"strip = bridge(left.right,right.left,[0,-0.05,0],"G2").material(m)
    plate = cylinder(0.05,0.01).attach(strip.surface(0.5,0.5)).material(m)
    left = patch([[[-2,0,1],[-1,0,1]],[[-2,0,-1],[-1,0,-1]]],[0,-0.05,0]).material(m).uv("box")
    right = patch([[[1,0,1],[2,0,1]],[[1,0,-1],[2,0,-1]]],[0,-0.05,0]).offset(y=0.25).material(m)
    check(left.surface(1,0.5),strip.surface(0.5,0))
    check(right.surface(0,0.5),strip.surface(0.5,1))"#;
    for lod in 0..=2 {
        let sc = scene(s, lod).unwrap();
        let p = sc.anchor("plate.origin").unwrap();
        assert!(p.p.distance(Vec3::Y * 0.125) < 1e-5);
        assert!(p.normal().x < -0.15);
        assert_eq!(sc.report()["seams"][0]["target"], "G2");
        let d = diagnostics::inspect(&sc, "left", Some("strip")).unwrap();
        assert!(d["seam"]["matched_edges"].as_u64().unwrap() >= 12);
        assert!(d["seam"]["max_gap_mm"].as_f64().unwrap() < 0.01);
    }
    for kind in ["G0", "G1"] {
        scene(&s.replace("G2", kind), 1).unwrap();
    }
}
#[test]
fn loop_subdivision_and_sharp_features() {
    let base = "cube = box(1,1,1).material(m)";
    let soft = scene(&format!("{base}.subdivide(2)"), 0).unwrap();
    let hard = scene(&format!("{base}.subdivide(2,45deg)"), 0).unwrap();
    let simple = scene(base, 0).unwrap();
    assert_eq!(soft.triangles, simple.triangles * 16);
    assert_eq!(hard.parts["cube"].bounds(), simple.parts["cube"].bounds());
    assert!(soft.parts["cube"].bounds()[1].x < 0.5);
    assert!(
        soft.parts["cube"]
            .mesh
            .lightmap
            .iter()
            .flatten()
            .all(|v| v.is_finite())
    );
    assert!(scene(&format!("{base}.subdivide(8)"), 0).is_err());
}
#[test]
fn bend_twist_and_taper_act_on_welded_geometry() {
    let s = r#"strut = box(0.1,1,0.08).refine(4).twist(90deg,region=[0.1,0.9]).taper(0.4).flare(0.25,region=[0.8,1]).bend(90deg).material(m)"#;
    let sc = scene(s, 0).unwrap();
    let b = sc.parts["strut"].bounds();
    assert!((b[1].x - std::f32::consts::FRAC_2_PI).abs() < 0.01);
    assert!(b[1].y < 0.7);
    assert!(scene(&s.replace("90deg).material", "3000deg).material"), 0).is_err());
}
#[test]
fn conform_projects_onto_front_skin_in_world_space() {
    let s = r#"trim = box(0.5,0.02,0.5).refine(2).offset(x=2).conform(roof,5mm).material(m)
    roof = patch([[[-1,0,1],[0,0.1,1],[1,0,1]],[[-1,0,-1],[0,0.1,-1],[1,0,-1]]],[0,-0.02,0]).material(m).offset(x=2)"#;
    let sc = scene(s, 0).unwrap();
    let b = sc.parts["trim"].bounds();
    assert!((b[1].y - 0.125).abs() < 1e-5);
    assert!(b[0].y < 0.105);
    assert!(scene(&s.replacen("x=2", "x=5", 1), 0).is_err());
}
#[test]
fn adaptive_grid_keeps_uv_landmarks_and_error_bound() {
    let s = r#"panel_a = panel([[[0,0,0],[1,0,0],[2,0.1,0],[3,0.2,0],[4,0.3,0]],[[0,0,1],[1,0,1],[2,0.1,1],[3,0.2,1],[4,0.3,1]]],[0,-0.02,0],tolerance=1mm).material(m).uv("wrap")"#;
    let sc = scene(s, 0).unwrap();
    assert_eq!(sc.triangles, 20);
    assert!(
        sc.anchor("panel_a.surface(0.25,0.5)")
            .unwrap()
            .p
            .distance(Vec3::new(1., 0., 0.5))
            < 1e-6
    );
    let cut = r#"part = patch([[[0,0,0],[1,0,0]],[[0,0,1],[1,0,1]]],[0,-0.01,0]).opening([0.5,0.5],[0.2,0.3]).material(m)"#;
    let sc = scene(cut, 1).unwrap();
    assert!(sc.anchor("part.surface(0.5,0.5)").is_err());
}
#[test]
fn blend_chain_consumes_inputs_and_keeps_children() {
    let s = r#"union = box(1,1,1).blend_into(left,0.1,28).blend_into(right,0.1,28).material(m)
    left = cylinder(0.4,1).offset(x=-0.5).material(m)
    right = cylinder(0.4,1).offset(x=0.5).material(m)
    badge = cylinder(0.25,0.05).attach(left.top).material(m)"#;
    let sc = scene(s, 0).unwrap();
    assert_eq!(sc.parts.len(), 2);
    assert!(sc.parts["badge"].parent.is_none());
    assert!(sc.parts["union"].bounds()[0].x < -0.88);
    assert_eq!(
        sc.triangles,
        sc.parts
            .values()
            .map(|p| p.mesh.triangles.len())
            .sum::<usize>()
    );
}
#[test]
fn named_edges_drive_a_crowned_surface() {
    let s = r#"bonnet = surface(front=[[-1,0,1],[1,0,1]],rear=[[-1,0,-1],[1,0,-1]],
        left=fender.right,right=[[1,0,1],[1,0.2,0],[1,0,-1]],back=[0,-0.01,0])
        .crown(30mm).material(m)
    fender = patch([[[-2,0,1],[-1,0,1]],[[-2,0,0],[-1,0.2,0]],[[-2,0,-1],[-1,0,-1]]],[0,-0.01,0]).material(m)
    check(fender.surface(1,0.25),bonnet.surface(0,0.25))"#;
    for lod in 0..=2 {
        let sc = scene(s, lod).unwrap();
        assert!((sc.anchor("bonnet.surface(0.5,0.5)").unwrap().p.y - 0.23).abs() < 1e-5);
    }
    assert!(scene(&s.replace("left=fender.right", "left=bonnet.left"), 0).is_err());
}
