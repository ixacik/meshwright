use meshwright::{Scene, compile, export, parse};
use serde_json::{Value, json};

fn json_plate(plate: Value) -> Result<Scene, String> {
    let s = json!({"name":"Fixture","segments":36,"lightmap":1024,
      "materials":{"m":{"color":"#CCCCCC","roughness":0.55}},
      "parts":[{"id":"test","material":"m","form":{"plate":plate}}]});
    compile(&parse(&s.to_string())?, 0)
}

#[test]
fn apertures_and_blind_pockets_remove_exact_volumes() {
    // Concave L-shaped blind pocket in an extruded rectangle with a through-cut.
    let plate = json!({"outline":[20,10,0],"height":4,"cuts":[
        [[-5,0],[4,2,0],0,0],
        [[4,0],[[-2,-2],[2,-2],[2,0],[0,0],[0,2],[-2,2]],1,0]
    ]});
    let scene = json_plate(plate).unwrap();
    let m = &scene.parts["test"].mesh;
    let mut volume = 0.;
    let mut areas = [0.; 5];
    for t in &m.triangles {
        let [a, b, c] = t.map(|i| m.points[i].as_dvec3());
        let n = (b - a).cross(c - a);
        if a.y == b.y && b.y == c.y {
            areas[a.y as usize] += n.y * 0.5;
        }
        volume += n.dot(a);
    }
    assert_eq!(areas, [-192., 0., 0., 12., 180.]);
    assert_eq!(volume / 6., 20. * 10. * 4. - 4. * 2. * 4. - 12.);
    assert_eq!(m.lightmap.len(), m.triangles.len());
}

#[test]
fn machined_rail_preserves_faces_and_through_cuts_at_all_lods() {
    let src = r##"
asset Rail:
    alloy = material("#B4B5B9",0.4,0.65)
    usb = [3.54mm,9.25mm,1.77mm]
    rail = plate([5.85mm,96mm,0],3mm,cuts=[
        [[0,-37mm],[4.55mm,17.4mm,1.08mm],0,0.15mm],
        [[0,-15.9mm],usb,0,0.15mm],
        [[0,0.7mm],usb,3mm,0.15mm],
        [[0,22.6mm],[4.08mm,4.08mm],0,0.15mm]
    ]).rotate(z=90deg).material(alloy).uv("wrap")
"##;
    let asset = parse(src).unwrap();
    let mut prev = usize::MAX;
    for lod in 0..=2 {
        let scene = compile(&asset, lod).unwrap();
        let m = &scene.parts["rail"].mesh;
        // A connected, closed manifold with four through holes has χ = -6.
        assert_eq!(m.triangles.len() / 2, m.points.len() + 6);
        for (tri, normals) in m.triangles.iter().zip(&m.normals) {
            let [a, b, c] = tri.map(|k| m.points[k]);
            if a.y == b.y && a.y == c.y {
                assert!(normals.iter().all(|v| v.x.abs() + v.z.abs() < 1e-6));
            }
        }
        assert!(
            m.uv.iter()
                .flatten()
                .all(|uv| uv.min_element() >= 0. && uv.max_element() <= 1.)
        );
        assert!(m.tangents.iter().flatten().all(|t| t.is_finite()));
        assert!(m.triangles.len() < prev);
        prev = m.triangles.len();
        assert_eq!(&export::glb(&asset, &scene).unwrap()[..4], b"glTF");
    }
}

#[test]
fn concave_rim_and_collinear_holes() {
    let mut cuts = vec![];
    for x in [-3, 3] {
        for y in -3..=3 {
            cuts.push(json!([[x, y], [1.5, 0.5, 0], 0, 0.05]));
        }
    }
    json_plate(
        json!({"outline":[[-5,-5],[5,-5],[5,5],[1,5],[1,-1],[-1,-1],[-1,5],[-5,5]],
         "height":1,"bevel":0.2,"cuts":cuts}),
    )
    .unwrap();
}

#[test]
fn deck_with_two_recesses_and_top_bevel() {
    let src = r##"
asset Deck:
    alloy = material("#C1C3C6",0.4,0.7)
    deck = plate([355.7mm,248.1mm,15.5mm],2mm,cuts=[
       [[0,-47.6mm],[277.4mm,115.4mm,4.7mm],1.05mm,0.21mm],
       [[0,65.8mm],[160.7mm,99.2mm,6.35mm],1.05mm,0.21mm]
    ],bevel=0.21mm).material(alloy).uv("fit")
"##;
    let asset = parse(src).unwrap();
    for lod in 0..=2 {
        let scene = compile(&asset, lod).unwrap();
        let m = &scene.parts["deck"].mesh;
        assert_eq!(m.triangles.len() / 2 + 2, m.points.len());
    }
}

#[test]
fn rejects_overlap_edge_breakout_and_oversized_bevels() {
    for (cuts, problem) in [
        (
            json!([[[0, 0], [4, 4, 0], 0, 0.2], [[4.3, 0], [4, 4, 0], 0, 0.2]]),
            "overlap",
        ),
        (
            json!([[[0, 0], [4, 4, 0], 0, 0], [[0, 0], [1, 1, 0], 0, 0]]),
            "overlap",
        ),
        (json!([[[7, 0], [6, 4, 0], 0, 0]]), "edge"),
        (json!([[[0, 0], [1, 1, 0], 4, 0]]), "thickness"),
        (json!([[[0, 0], [1, 1, 0], 1, 1]]), "bevel"),
    ] {
        let result = json_plate(json!({"outline":[20,10,0],"height":3,"cuts":cuts}));
        let err = result.err().unwrap();
        assert!(err.contains(problem), "{err}");
    }
}

#[test]
fn solid_face_anchors_use_rotated_local_bounds_and_point_checks() {
    use glam::Vec3;
    let src = r#"
asset Housing:
    m = material()
    body = plate([0.1,0.2,0.01],0.04).offset(1,2,3).rotate(15,35,7).material(m)
    pin = box(0.002,0.01,0.004).attach(body.left).offset(x=0.005,z=-0.02).material(m)
    check(body.front,body.back,distance=0.2)
    check(body.left,body.right,distance=0.1)
    check(body.rear,body.back)
    check(pin.left,pin.right,distance=0.002)
"#;
    let asset = parse(src).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let base = scene.anchor("body.origin").unwrap();
    for (name, normal, along_x, along_z) in [
        ("left", -Vec3::X, Vec3::Y, Vec3::Z),
        ("right", Vec3::X, -Vec3::Y, Vec3::Z),
        ("front", Vec3::Z, Vec3::X, -Vec3::Y),
        ("back", -Vec3::Z, Vec3::X, Vec3::Y),
    ] {
        let face = scene.anchor(&format!("body.{name}")).unwrap();
        let local = Vec3::Y * 0.02 + normal * Vec3::new(0.05, 0.02, 0.1);
        assert!(face.p.distance(base.point(local)) < 1e-6);
        assert!(face.normal().distance(base.q * normal) < 1e-6);
        assert!((face.q * Vec3::X).distance(base.q * along_x) < 1e-6);
        assert!((face.q * Vec3::Z).distance(base.q * along_z) < 1e-6);
    }
    assert!(
        scene
            .anchor("pin.origin")
            .unwrap()
            .p
            .distance(base.point(Vec3::new(-0.05, 0.025, -0.02)))
            < 1e-6
    );
}
