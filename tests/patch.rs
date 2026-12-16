use glam::Vec3;
use meshwright::{Mesh, compile, export, parse};
use serde_json::{Value, json};

fn scene(patch: Value, lod: u8) -> Result<Mesh, String> {
    let source = json!({
        "name":"Hood", "lightmap":512, "segments":32,
        "materials":{"paint":{"color":"#223344","roughness":0.2}},
        "parts":[{"id":"shell","form":{"patch":patch},"material":"paint"}]
    });
    let asset = parse(&source.to_string())?;
    let scene = compile(&asset, lod)?;
    let glb = export::glb(&asset, &scene)?;
    assert_eq!(&glb[..4], b"glTF");
    Ok(scene.parts["shell"].mesh.as_ref().clone())
}

fn plane() -> Value {
    json!({
        "rows":[[[-1,0,1],[1,0,1]],[[-1,0,-1],[1,0,-1]]],
        "back":[0,-0.01,0], "resolution":[32,24]
    })
}

fn top(m: &Mesh, x: f32, z: f32) -> f32 {
    m.points
        .iter()
        .filter(|p| (p.x - x).abs() < 1e-5 && (p.z - z).abs() < 1e-5)
        .map(|p| p.y)
        .reduce(f32::max)
        .expect("sampled landmark")
}

#[test]
fn coons_through_boundary_landmarks_and_fair_interior() {
    let coons = json!({
        "back":[0,-0.01,0], "edges":[
            [[-1,0,1],[0,0.12,1],[1,0,1]],
            [[-1,0,-1],[0,0.08,-1],[1,0,-1]],
            [[-1,0,1],[-1,0.02,0],[-1,0,-1]],
            [[1,0,1],[1,0.04,0],[1,0,-1]]
        ]
    });
    let mesh = scene(coons.clone(), 0).unwrap();
    assert!((top(&mesh, 0., 0.) - 0.13).abs() < 1e-6);
    let mut fair = coons;
    fair["fairness"] = json!(0.7);
    let mesh = scene(fair, 0).unwrap();
    assert!(top(&mesh, 0., 0.) < 0.13);
    for (x, z, expected) in [
        (0., 1., 0.12),
        (0., -1., 0.08),
        (-1., 0., 0.02),
        (1., 0., 0.04),
    ] {
        assert!((top(&mesh, x, z) - expected).abs() < 1e-6);
    }
}

#[test]
fn mirrored_strokes_use_shape_preserving_width_and_lod_scaling() {
    let mut p = plane();
    p["symmetry"] = json!(true);
    p["features"] = json!([
        {"ridge":{"path":[[0.3,0],[0.25,0.5],[0.3,1]],"height":[0,0.035,0],"width":[0.05,0.14,0.09],"sharpness":0.3,"mirror":true}},
        {"inset":{"center":[0.5,0.5],"radii":[0.08,0.12],"depth":0.013}}
    ]);
    let mut count = usize::MAX;
    for lod in 0..=2 {
        let m = scene(p.clone(), lod).unwrap();
        assert!(m.triangles.len() < count);
        count = m.triangles.len();
        for x in [-0.5, 0.5] {
            assert!((top(&m, x, 0.) - 0.035).abs() < 1e-6);
            assert!(top(&m, x, 1.).abs() < 1e-6);
        }
        assert!((top(&m, 0., 0.) + 0.013).abs() < 1e-6);
        assert!(m.lightmap.iter().flatten().all(|uv| uv.is_finite()));
        assert!(m.tangents.iter().flatten().all(|t| t.is_finite()));
    }
}

#[test]
fn pinch_narrows_existing_detail_and_pins_boundary() {
    let mut p = plane();
    p["features"] = json!([{"ridge":{"path":[[0.5,0],[0.5,1]],"height":0.02,"width":0.25}}]);
    let before = scene(p.clone(), 0).unwrap();
    p["features"]
        .as_array_mut()
        .unwrap()
        .push(json!({"pinch":{"path":[[0.5,0],[0.5,1]],"amount":0.6,"width":0.25}}));
    let after = scene(p, 0).unwrap();
    let idx = before
        .points
        .iter()
        .position(|v| v.x == 0.125 && v.z == 0. && v.y > 0.)
        .unwrap();
    assert!(after.points[idx].x < before.points[idx].x);
    assert_eq!(before.points[idx].y, after.points[idx].y);
    assert_eq!(top(&before, 0.125, 1.), top(&after, 0.125, 1.));
}

#[test]
fn mesh_language_parses_all_sculpting_tools() {
    let asset = parse(
        r#"asset Test:
    p = material()
    shape = patch([[[-1,0,1],[1,0,1]],[[-1,0,-1],[1,0,-1]]], [0,-5mm,0])
        .inflate([0.3,0.4],[0.2,0.3],12mm)
        .bulge([0.7,0.4],[0.15,0.3],25mm)
        .depress([0.5,0.4],[0.12,0.2],9mm)
        .emboss([0.5,0.8],[0.12,0.1],2mm)
        .inset([0.5,0.8],[0.06,0.06],1mm)
        .groove([[0.1,0.1],[0.2,0.9]],3mm,0.06)
        .crease([[0.4,0.1],[0.6,0.9]],2mm,0.06)
        .ridge([[0.1,0.4],[0.9,0.4]], [0,5mm,0], 0.1)
        .pinch([[0.1,0.4],[0.9,0.4]],0.25,0.1)
        .relax(0.1).fair(0.2).material(p)
"#,
    )
    .unwrap();
    let s = compile(&asset, 0).unwrap();
    let [min, max] = s.parts["shape"].mesh.bounds();
    assert!(min.y < -0.01 && max.y > 0.02);
    assert!(min.abs().abs_diff_eq(Vec3::new(1., min.y.abs(), 1.), 1e-6));
}

#[test]
fn malformed_inputs_are_diagnostics() {
    for (field, val, needle) in [
        ("rows", json!([[[0, 0, 1]], []]), "rectangular"),
        ("back", json!([0, 0, 0]), "nonzero"),
        ("fairness", json!(1.1), "fairness"),
        ("resolution", json!([1024, 1024]), "150000"),
        (
            "features",
            json!([{"ridge":{"path":[[0,0],[0,0]],"width":0.2,"height":0.1}}]),
            "path",
        ),
        (
            "features",
            json!([{"crease":{"path":[[0,0],[1,0]],"width":[0,1],"depth":0.1}}]),
            "width",
        ),
        (
            "features",
            json!([{"inflate":{"center":[1,2],"radii":[1,2],"height":0.1}}]),
            "center",
        ),
    ] {
        let mut p = plane();
        p[field] = val;
        let error = scene(p, 0).err().unwrap();
        assert!(error.contains(needle), "{error}");
    }
}

#[test]
fn continuity_mode_changes_interior_interpolation_but_preserves_knots() {
    // At halfway between the first two knots, a symmetric tent gives
    // 0.5 linear, 0.625 centered Hermite and 0.6875 natural cubic.
    let mut p = plane();
    p["rows"] = json!([
        [[-1, 0, 1], [0, 0.1, 1], [1, 0, 1]],
        [[-1, 0, -1], [0, 0.1, -1], [1, 0, -1]]
    ]);
    for (mode, expected) in [("G0", 0.05), ("G1", 0.0625), ("G2", 0.06875)] {
        p["continuity"] = json!(mode);
        let mesh = scene(p.clone(), 0).unwrap();
        assert!((top(&mesh, -0.5, 0.) - expected).abs() < 1e-6);
        assert!((top(&mesh, 0., 0.) - 0.1).abs() < 1e-6);
    }
}
