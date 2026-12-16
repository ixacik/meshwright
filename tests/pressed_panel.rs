use meshwright::{Compiler, Scene, compile, parse};
use serde_json::json;

const PANEL: &str = include_str!("../examples/pressed_panel.mesh");

fn at(scene: &Scene, u: f32, v: f32) -> glam::Vec3 {
    scene.anchor(&format!("door.surface({u},{v})")).unwrap().p
}

#[test]
fn edit_keeps_fasteners_on_the_flanges_and_ribs_at_physical_depth() {
    for width_mm in [480, 600] {
        let source = PANEL.replace("width = 480mm", &format!("width = {width_mm}mm"));
        let asset = parse(&source).unwrap();
        let engine = Compiler::new(&asset).unwrap();
        let width = width_mm as f32 * 0.001;
        let mut previous = usize::MAX;
        for lod in 0..=2 {
            let scene = engine.lod(lod).unwrap();
            assert!(scene.warnings.is_empty(), "{:?}", scene.warnings);
            assert!(scene.triangles < previous);
            previous = scene.triangles;
            // Sample between ribs, where both guide curves are straight.
            for (u, sign) in [(0.14, -1.), (0.86, 1.)] {
                let height = |mm: f32| at(&scene, u + sign * mm * 0.001 / width, 0.38).z;
                assert!((height(42.) + 0.014).abs() < 1e-5);
                assert!(height(-42.).abs() < 1e-5);
                assert!((height(0.) + 0.007).abs() < 0.001);
                // After easing both ends, the 14mm step has a 1:2 central
                // slope. Probe in millimetres rather than normalized UVs.
                assert!((height(-5.) + 0.0045).abs() < 0.001);
                assert!((height(5.) + 0.0095).abs() < 0.001);
            }
            for v in [0.27, 0.50, 0.73] {
                assert!((at(&scene, 0.5, v).z - 0.006).abs() < 1e-5);
                assert!(at(&scene, 0.5, v + 0.1).z.abs() < 1e-5);
            }
            for (name, u, v) in [
                ("lower_left", 0.06, 0.09),
                ("lower_right", 0.94, 0.09),
                ("upper_left", 0.06, 0.91),
                ("upper_right", 0.94, 0.91),
            ] {
                let bolt = scene.anchor(&format!("{name}.bottom")).unwrap().p;
                assert!(bolt.distance(at(&scene, u, v)) < 1e-5);
                assert!((bolt.x - (u - 0.5) * width).abs() < 1e-5);
                assert!((bolt.z + 0.014).abs() < 1e-5);
            }
        }
    }
}

fn coupon(feature: &str) -> String {
    format!(
        r#"asset Coupon:
    m = material()
    door = patch([[[0,0,0],[0.5,0,0.04],[1,0,0]],[[0,0.4,0],[0.5,0.4,0.04],[1,0.4,0]]],
        [0,0,-0.002],resolution=[16,16]){feature}.material(m)"#
    )
}

#[test]
fn prescribed_slopes_replace_the_domed_cross_section_on_each_side() {
    let source = coupon(
        ".shoulder([[0.5,0],[0.5,1]],60mm,100mm,inner_slope=[0.1,0.2,0.3],outer_slope=-0.1)",
    );
    let a = parse(&source).unwrap();
    for lod in 0..=2 {
        let s = compile(&a, lod).unwrap();
        for (v, slope) in [(0., 0.1), (0.5, 0.2), (1., 0.3)] {
            let z = |u| at(&s, u, v).z;
            assert!((z(0.25) - (0.04 - 0.25 * slope)).abs() < 1e-5);
            assert!((z(0.5) - 0.07).abs() < 1e-5);
            assert!((z(0.75) - 0.075).abs() < 1e-5);
            assert!((z(1.) - 0.05).abs() < 1e-5);
        }
    }
}

#[test]
fn signed_profile_and_shoulder_share_json_and_language_geometry() {
    let mesh = coupon(
        r#".shoulder([[0.5,0],[0.5,1]],[0.02,0.04],[0.15,0.2],round=0.4)
        .section_profile([[0,0.5],[1,0.5]],[[-0.1,-0.005],[0,0.01],[0.1,0.015]],scale=-1,side="left",axis="u")"#,
    );
    let doc = json!({"name":"Coupon","materials":{"m":{"color":"#ffffff","roughness":0.5}},
    "parts":[{"id":"door","material":"m","form":{"patch":{
        "rows":[[[0,0,0],[0.5,0,0.04],[1,0,0]],[[0,0.4,0],[0.5,0.4,0.04],[1,0.4,0]]],
        "back":[0,0,-0.002],"resolution":[16,16],"features":[
            {"shoulder":{"path":[[0.5,0],[0.5,1]],"height":[0.02,0.04],"width":[0.15,0.2],"round":0.4}},
            {"section_profile":{"path":[[0,0.5],[1,0.5]],"profile":[[-0.1,-0.005],[0,0.01],[0.1,0.015]],
                "scale":-1,"side":"left","axis":"u"}}
        ]}}}]});
    let a = parse(&mesh).unwrap();
    let b = parse(&doc.to_string()).unwrap();
    for lod in 0..=2 {
        let x = compile(&a, lod).unwrap();
        let y = compile(&b, lod).unwrap();
        assert_eq!(x.parts["door"].mesh.points, y.parts["door"].mesh.points);
        assert!((at(&x, 0.5, 0.5).z - 0.045).abs() < 1e-5);
        // A left-facing profile uses its positive end at low v. The sign
        // of scale reverses the relief without reversing those endpoints.
        assert!((at(&x, 0.5, 0.).z - 0.035).abs() < 1e-5);
        assert!((at(&x, 0.5, 1.).z - 0.065).abs() < 1e-5);
    }
}

#[test]
fn invalid_sections_do_not_compile() {
    for feature in [
        ".shoulder([[0.5,0],[0.5,1]],10mm,[30mm,0])",
        ".shoulder([[0.5,0],[0.5,1]],10mm,30mm,round=0.55)",
        ".shoulder([[0.5,0],[0.5,0.7],[0.6,0.6],[0.6,1]],10mm,30mm)",
        ".section_profile([[0,0.5],[1,0.5]],[[0,0],[0,0.01]],axis=\"u\")",
        ".section_profile([[0.5,0.1],[0.5,1]],[[0,0],[0.1,0.01]])",
    ] {
        let err = parse(&coupon(feature))
            .and_then(|a| compile(&a, 0))
            .err()
            .unwrap_or_else(|| panic!("accepted {feature}"));
        assert!(err.contains("patch feature"), "{feature}: {err}");
    }
}

#[test]
fn picking_recovers_the_guide_section_and_physical_dimensions() {
    let a = parse(PANEL).unwrap();
    let scene = compile(&a, 0).unwrap();
    let hit = meshwright::render::pick(&a, &scene, [128, 128], 256, 0., 0.).unwrap();
    let features = &hit["design"]["patch"]["features"];
    let left = &features[0]["section"];
    assert_eq!(left["kind"], "shoulder");
    assert_eq!(left["width_mm"], 40.);
    assert_eq!(left["height_mm"], -14.);
    assert_eq!(left["side"], "left");
    assert_eq!(left["path_segment"], 1);
    let rib = &features[3]["section"];
    assert_eq!(rib["kind"], "section_profile");
    assert_eq!(rib["axis"], "u");
    assert_eq!(rib["profile_mm"][2], json!([-9., 6.]));
}
