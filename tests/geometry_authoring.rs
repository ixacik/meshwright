use glam::Vec3;
use meshwright::{Scene, compile, parse, warnings};
use serde_json::json;

fn part(expression: &str, lod: u8) -> Result<Scene, String> {
    let s = format!("asset Demo:\n    m = material()\n    body = {expression}.material(m)\n");
    compile(&parse(&s)?, lod)
}

#[test]
fn planes_preserve_asymmetric_sketches_and_cap_anchors() {
    for (plane, u, v, n) in [
        ("xy", Vec3::X, Vec3::Y, Vec3::Z),
        ("xz", Vec3::X, Vec3::Z, Vec3::Y),
        ("yz", Vec3::Y, Vec3::Z, Vec3::X),
    ] {
        for reverse in [true, false] {
            for shape in ["extrude", "plate"] {
                let mesh = part(
                    &format!(r#"{shape}([[1,2],[6,2],[1,8]],3,plane="{plane}",reverse={reverse})"#),
                    0,
                )
                .unwrap();
                let body = &mesh.parts["body"];
                let normal = if reverse { -n } else { n };
                assert!(mesh.anchor("body.top").unwrap().normal().distance(normal) < 1e-5);
                for x in [u + v * 2., u * 6. + v * 2., u + v * 8.] {
                    for depth in [0., 3.] {
                        let expect = x + normal * depth;
                        assert!(
                            body.mesh
                                .points
                                .iter()
                                .any(|&p| body.frame.point(p).distance(expect) < 1e-5)
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn sculpt_keeps_outside_vertices_and_matches_json() {
    let base = "profile_loft([[0,[2,2]],[1,[2,2]],[2,[2,2]]])";
    let brush = ".sculpt([1,1,0],[0.8,0.65,0.6],[0.13,0,0],hardness=0.15)";
    let input = json!({"name":"Demo","materials":{"m":{"color":"#999999","roughness":0.5}},
        "parts":[{"id":"body","material":"m","form":{"profile_loft":{"sections":[[0,[2,2]],[1,[2,2]],[2,[2,2]]]}},
        "modifiers":[{"sculpt":{"center":[1,1,0],"radius":[0.8,0.65,0.6],"delta":[0.13,0,0],"hardness":0.15}}]}]});
    let asset = parse(&input.to_string()).unwrap();
    for lod in 0..=2 {
        let plain = part(base, lod).unwrap();
        let authored = part(&format!("{base}{brush}"), lod).unwrap();
        let parsed = compile(&asset, lod).unwrap();
        let body = &authored.parts["body"].mesh;
        assert_eq!(parsed.parts["body"].mesh.points, body.points);
        assert!(body.bounds()[1].x > 1.12);
        for (old, new) in plain.parts["body"].mesh.points.iter().zip(&body.points) {
            if old.x < 0. || old.y < 0.35 || old.y > 1.65 {
                assert_eq!(old, new);
            }
        }
    }
    assert!(part(&format!("{base}.sculpt([1,1,0],0,[1,0,0])"), 0).is_err());
    assert!(part(&format!("{base}.sculpt([1,1,0],0.5,[1,0,0],hardness=1)"), 0).is_err());
}

#[test]
fn automatic_chamfer_preserves_the_unaffected_edge_and_warns() {
    let plate = "plate([[0,0],[10,0],[10,9.95],[9.95,10],[0,10]],2,bevel=0.5";
    assert!(part(&format!("{plate})"), 0).is_err());
    for lod in 0..=2 {
        let scene = part(&format!("{plate},auto_bevel=true)"), lod).unwrap();
        assert!(
            scene
                .warnings
                .iter()
                .any(|w| w.starts_with("W302 body outline: reduced bevel on 2/5")),
            "{:?}",
            scene.warnings
        );
        let mesh = &scene.parts["body"].mesh;
        assert!(mesh.points.contains(&Vec3::new(0.5, 2., 0.5)));
        assert!(mesh.tangents.iter().flatten().all(|t| t.is_finite()));
        assert!(mesh.normals.iter().flatten().all(|n| n.is_normalized()));
    }
}

#[test]
fn adjacent_cuts_can_shrink_mouths_but_never_their_walls() {
    let args =
        "plate([20,10,0],3,cuts=[[[0,0],[4,4,0],0,0.2],[[4.3,0],[4,4,0],0,0.2]],auto_bevel=true)";
    let scene = part(args, 0).unwrap();
    assert_eq!(
        scene
            .warnings
            .iter()
            .filter(|w| w.starts_with("W302"))
            .count(),
        2
    );
    assert!(part(&args.replace("4.3", "3.9"), 0).is_err());
    assert!(part(&args.replace("4.3", "4.0"), 0).is_err());
    assert!(part("plate([20,10,0],1,bevel=3,auto_bevel=true)", 0).is_ok());
}

#[test]
fn harmless_cap_slivers_do_not_hide_shading_risk() {
    let scene = part("plate([40,20,0],3,bevel=0.01)", 0).unwrap();
    let detail = warnings::explain(&scene, "W301", Some("body")).unwrap();
    assert_eq!(detail["flagged"], false);
    assert!(detail["planar_skipped"].as_u64().unwrap() > 0);
    let narrow = part("cylinder(0.01,1)", 0).unwrap();
    let detail = warnings::explain(&narrow, "W301", Some("body")).unwrap();
    assert_eq!(detail["flagged"], true);
    assert_eq!(detail["worst"]["reason"], "varying_normals");
}

#[test]
fn guide_sketches_compile_for_each_lod() {
    for guide in [
        include_str!("../docs/plate.md"),
        include_str!("../docs/profiles.md"),
    ] {
        for code in guide.split("```python\n").skip(1) {
            let code = code.split("```").next().unwrap();
            if !["asset Cushion:", "asset Cover:", "asset Bracket:"]
                .iter()
                .any(|header| code.starts_with(header))
            {
                continue;
            }
            let asset = parse(code).unwrap();
            for lod in 0..=2 {
                compile(&asset, lod).unwrap();
            }
        }
    }
}

#[test]
fn sketch_cut_center_is_in_declared_axes_for_both_syntaxes() {
    let source = r#"plate([20,12,0],3,cuts=[[[5,2],[2,2,0],1,2]],plane="xy",auto_bevel=true)"#;
    let input = json!({"name":"Demo","materials":{"m":{"color":"#999999","roughness":0.5}},
        "parts":[{"id":"body","material":"m","form":{"plate":{"height":3,"outline":[20,12,0],
            "plane":"xy","auto_bevel":true,"cuts":[[[5,2],[2,2,0],1,2]]}}}]});
    let asset = parse(&input.to_string()).unwrap();
    let scene = part(source, 0).unwrap();
    let parsed = compile(&asset, 0).unwrap();
    let body = &scene.parts["body"];
    assert_eq!(parsed.parts["body"].mesh.points, body.mesh.points);
    assert!(
        body.mesh
            .points
            .iter()
            .any(|&v| body.frame.point(v).distance(Vec3::new(4., 1., 2.)) < 1e-5)
    );
    assert!(
        scene
            .warnings
            .iter()
            .any(|w| w.starts_with("W302 body cut 0:"))
    );
}

#[test]
fn round_and_concave_chamfers_respect_wall_clearance() {
    for lod in 0..=2 {
        for form in [
            "plate([40mm,20mm,0.8mm],3mm,bevel=1.5mm,auto_bevel=true)",
            "plate([40mm,20mm,0],3mm,cuts=[[[16mm,0],[6mm,8mm,1mm],0,1.3mm]],bevel=1.2mm,auto_bevel=true)",
            "plate([[0,0],[20,0],[20,20],[12,20],[12,1],[9,1],[9,20],[0,20]],3,bevel=1,auto_bevel=true)",
        ] {
            let scene = part(&format!(r#"{form}.uv("wrap")"#), lod).unwrap();
            assert!(
                scene.warnings.iter().any(|w| w.starts_with("W302")),
                "{form}"
            );
            let mesh = &scene.parts["body"].mesh;
            assert!(
                mesh.uv
                    .iter()
                    .flatten()
                    .all(|uv| uv.min_element() >= 0. && uv.max_element() <= 1.)
            );
        }
    }
}

#[test]
fn sculpt_refuses_local_inversions() {
    let inverted = part("box(2,2,2).sculpt([1,2,1],1,[-5,0,0])", 0);
    assert!(inverted.err().unwrap().contains("folds a face"));
}
