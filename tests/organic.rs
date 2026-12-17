use glam::Vec3;
use meshwright::{compile, export, parse};
use serde_json::{Value, json};

const FORK: &str = r#"asset Fork:
    m = material()
    nodes = [[0,0,0,12mm],[0,40mm,0,10mm],[-26mm,72mm,0,6mm],[26mm,72mm,0,7mm]]
    frame = envelope(nodes,[[0,1],[1,2],[1,3]],radius=5mm,resolution=72).material(m)
"#;

fn asset(form: Value) -> String {
    json!({
        "name":"Test","materials":{"m":{"color":"#999999","roughness":0.4}},
        "parts":[{"id":"frame","material":"m","form":form}]
    })
    .to_string()
}

#[test]
fn connected_branch_is_stable_across_inputs_and_export() {
    let a = parse(FORK).unwrap();
    let b = parse(&asset(json!({"envelope":{
        "nodes":[[0,0,0,0.012],[0,0.04,0,0.010],[-0.026,0.072,0,0.006],[0.026,0.072,0,0.007]],
        "edges":[[3,1],[1,0],[2,1]],"radius":0.005,"resolution":72
    }})))
    .unwrap();
    for lod in 0..=2 {
        let scene = compile(&a, lod).unwrap();
        let other = compile(&b, lod).unwrap();
        let mesh = &scene.parts["frame"].mesh;
        let shuffled = &other.parts["frame"].mesh;
        assert_eq!(mesh.points, shuffled.points);
        assert_eq!(mesh.triangles, shuffled.triangles);
        assert_eq!(mesh.points.len(), mesh.triangles.len() / 2 + 2);
        let [lo, hi] = mesh.bounds();
        assert!(lo.x < -0.031 && hi.x > 0.032 && hi.y > 0.078);
        assert!(export::glb(&a, &scene).is_ok());
    }
}

#[test]
fn taper_is_tangent_to_both_end_balls() {
    let a = parse(&asset(json!({"sdf":{
        "balls":[[0,0,0,0,1,0,0.55,0.15]],"resolution":64
    }})))
    .unwrap();
    let scene = compile(&a, 0).unwrap();
    let mesh = &scene.parts["frame"].mesh;
    let [lo, hi] = mesh.bounds();
    assert!(lo.distance(Vec3::splat(-0.55)) < 0.003);
    assert!(hi.distance(Vec3::new(0.55, 1.15, 0.55)) < 0.003);
    let mut count = 0;
    for p in &mesh.points {
        if (0.25..0.95).contains(&p.y) {
            // Radial distance of a tangent line to the two circles.
            let expected = (0.55 - 0.4 * p.y) / (1.0f32 - 0.4 * 0.4).sqrt();
            assert!((p.with_y(0.).length() - expected).abs() < 0.0005);
            count += 1;
        }
    }
    assert!(count > 100);
}

#[test]
fn rejects_broken_skeletons_and_invalid_fields() {
    for (from, to, msg) in [
        ("[1,3]", "[3,3]", "distinct"),
        ("[1,3]", "[1,5]", "indices"),
        ("[1,3]", "[2,1]", "duplicate"),
        ("[1,3]", "[0,2]", "disconnected"),
        ("12mm", "50mm", "radius change"),
        ("12mm", "0mm", "positive radius"),
        ("72)", "23)", "resolution"),
    ] {
        let a = parse(&FORK.replace(from, to)).unwrap();
        let err = compile(&a, 0).err().unwrap();
        assert!(err.contains(msg), "{err}");
    }
}

#[test]
fn ray_mount_follows_local_shape_changes_and_rotation() {
    let source = format!(
        "{FORK}    mark = cylinder(1mm,4mm).attach(frame.ray(0,20mm,0,0,0,1)).material(m)\n"
    );
    for r in [12, 16] {
        let axis = parse(
            &source
                .replace("12mm", &format!("{r}mm"))
                .replace("72).material", "72).rotate(y=90).material"),
        )
        .unwrap();
        let scene = compile(&axis, 0).unwrap();
        let mark = scene.parts["mark"].frame;
        let slope = (r as f32 - 10.) / 40.;
        let expected = (r as f32 + 10.) * 0.0005 / (1. - slope * slope).sqrt();
        assert!(mark.p.distance(Vec3::new(expected, 0.02, 0.)) < 0.0001);
        assert!((mark.normal().y - slope).abs() < 0.01);
    }
}

#[test]
fn ray_anchor_preserves_outward_normal_and_selects_nearest_side() {
    let a = parse(
        r#"asset Test:
    mat = material()
    stock = ring(1,2,1).material(mat)
"#,
    )
    .unwrap();
    let scene = compile(&a, 0).unwrap();
    let bore = scene.anchor("stock.ray(0,0.5,0,3,0,0)").unwrap();
    assert!(bore.normal().x < -0.99 && (bore.p.x - 1.).abs() < 1e-4);
    let rim = scene.anchor("stock.ray(3,0.5,0,-1,0,0)").unwrap();
    assert!(rim.normal().x > 0.99 && (rim.p.x - 2.).abs() < 1e-4);
    for args in [
        "3,0.5,0,1,0,0",
        "1,0",
        "0,0,0,0,0,0",
        "0,0,0,NaN,0,0",
        "0,0,0,1,1,1,1",
    ] {
        assert!(scene.anchor(&format!("stock.ray({args})")).is_err());
    }
}

const CAGE: &str = r#"asset Bud:
    m = material()
    points = [[0,0,0],[1,0,0],[0,1,0],[0,0,1]]
    triangles = [[0,2,1],[0,1,3],[0,3,2],[1,2,3]]
    bud = indexed(points,triangles,subdivisions=2).material(m)
"#;

#[test]
fn raw_cage_has_exact_loop_weights_and_lod_counts() {
    let source = parse(CAGE).unwrap();
    let data = parse(&asset(json!({"indexed":{
        "points":[[0,0,0],[1,0,0],[0,1,0],[0,0,1]],
        "triangles":[[0,2,1],[0,1,3],[0,3,2],[1,2,3]],"subdivisions":2
    }})))
    .unwrap();
    for lod in 0..=2 {
        let scene = compile(&source, lod).unwrap();
        let other = compile(&data, lod).unwrap();
        let mesh = &scene.parts["bud"].mesh;
        let reference = &other.parts["frame"].mesh;
        assert_eq!(mesh.points, reference.points);
        assert_eq!(mesh.triangles, reference.triangles);
        assert_eq!(mesh.triangles.len(), [64, 16, 4][usize::from(lod)]);
        assert_eq!(mesh.points.len(), mesh.triangles.len() / 2 + 2);
        if lod == 1 {
            assert!(mesh.points[0].distance(Vec3::splat(0.1875)) < 1e-6);
            assert!(mesh.points[4].distance(Vec3::new(0.375, 0.125, 0.125)) < 1e-6);
        }
        if lod == 2 {
            assert_eq!(mesh.points, [Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::Z]);
        }
        export::glb(&source, &scene).unwrap();
    }
}

#[test]
fn indexed_refuses_invalid_cages_before_using_indices() {
    for (before, after, msg) in [
        ("[0,2,1]", "[0,2,5]", "vertex 5"),
        ("[0,2,1]", "[0,2,0]", "degenerate"),
        ("[0,2,1]", "[0,1,2]", "directed"),
        ("[0,0,1]]", "[0,0,1],[1,1,1]]", "unused"),
        ("[1,0,0]", "[-1,0,0]", "inverted"),
        ("subdivisions=2", "subdivisions=7", "six subdivisions"),
        ("subdivisions=2", "crease=181", "crease"),
    ] {
        let asset = parse(&CAGE.replace(before, after)).unwrap();
        let err = compile(&asset, 0).err().unwrap();
        assert!(err.contains(msg), "{err}");
    }
}
