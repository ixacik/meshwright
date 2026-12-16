use glam::Vec3;
use meshwright::{compile, export, parse};
use serde_json::json;

fn skin(radius: f32, back: f32) -> String {
    format!(
        "asset Foil:\n    ink = material()\n    wing = panel([[[0,0,0],[1,0,0]],[[0,1,0],[1,1,0]]],[0,0,{back}],edge_radius={radius},edge_steps=6).material(ink)"
    )
}

#[test]
fn solid_roll_has_exact_tangent_quarter_circles_on_both_faces() {
    for z in [0.1, -0.1] {
        let asset = parse(&skin(0.03, z)).unwrap();
        let data = json!({"name":"Foil","materials":{"ink":{"color":"#000000","roughness":0.2}},"parts":[{"id":"wing","material":"ink","form":{"panel":{"rows":[[[0,0,0],[1,0,0]],[[0,1,0],[1,1,0]]],"back":[0,0,z],"edge_radius":0.03,"edge_steps":6}}}]});
        let from_json = parse(&data.to_string()).unwrap();
        for lod in 0..=2 {
            let scene = compile(&asset, lod).unwrap();
            let b = compile(&from_json, lod).unwrap();
            export::glb(&asset, &scene).unwrap();
            let mesh = &scene.parts["wing"].mesh;
            assert_eq!(mesh.points, b.parts["wing"].mesh.points);
            for n in mesh.normals[..4].iter().flatten() {
                assert!(n.z.abs() > 0.99999, "a fillet tilted its planar cap");
            }
            assert_eq!(mesh.triangles.len(), 4 + 4 * 2 * 13);
            let section = mesh
                .points
                .iter()
                .filter(|p| p.x < 0.5 && p.y < 0.5)
                .collect::<Vec<_>>();
            assert_eq!(section.len(), 14);
            for p in section {
                let center = if p.z.abs() < 0.05 { 0.03 } else { 0.07 };
                assert!(((p.x - 0.03).hypot(p.z.abs() - center) - 0.03).abs() < 1e-6);
                assert!((p.x - p.y).abs() < 1e-6);
            }
            assert!(mesh.bounds()[0].x.abs() < 1e-6);
            assert!((mesh.bounds()[1].y - 1.).abs() < 1e-6);
        }
    }
}

#[test]
fn curved_tapered_panel_with_slope_and_invalid_limits() {
    let src = r#"asset Aero:
    ink = material()
    wing = panel([[[0,0,0],[0.65,0,0.07],[1,0,0.08]],
                  [[0.08,0.5,0.03],[0.5,0.5,0.12],[0.94,0.5,0.09]],
                  [[0.14,1,0.08],[0.42,1,0.16],[0.86,1,0.14]]],
                 [0,0,-0.04],edge_radius=8mm).material(ink).uv("wrap")"#;
    let scene = compile(&parse(src).unwrap(), 0).unwrap();
    let m = &scene.parts["wing"].mesh;
    assert!(m.points.iter().all(|p| p.is_finite()));
    assert!(
        m.normals
            .iter()
            .flatten()
            .all(|n| n.is_finite() && n.distance(Vec3::ZERO) > 0.99)
    );
    assert!(compile(&parse(&skin(0.051, -0.1)).unwrap(), 0).is_err());
    assert!(compile(&parse(&src.replace("8mm", "0mm")).unwrap(), 0).is_err());
    let narrow = skin(0.03, -0.1)
        .replace("[1,0,0]", "[0.05,0,0]")
        .replace("[0,1,0]", "[0,0.05,0]")
        .replace("[1,1,0]", "[0.05,0.05,0]");
    let Err(error) = compile(&parse(&narrow).unwrap(), 0) else {
        panic!("double-inverted face accepted")
    };
    assert!(error.contains("reverses perimeter segment"));
    let steep = skin(0.045, -0.1)
        .replace("[1,0,0]", "[1,0,2]")
        .replace("[1,1,0]", "[1,1,2]");
    let Err(error) = compile(&parse(&steep).unwrap(), 0) else {
        panic!("oversized radius accepted")
    };
    assert!(error.contains("available wall"));
}
