use glam::Vec3;
use meshwright::{Mesh, compile, export, parse};
use serde_json::{Value, json};

fn field(operation: &str, radius: f32, balls: Value) -> Mesh {
    let source = json!({
        "name":"Test","materials":{"a":{"color":"#999999","roughness":0.4}},
        "parts":[{"id":"test","material":"a","form":{"sdf":{
            "balls":balls,"operation":operation,"radius":radius,"resolution":32
        }}}]
    });
    let scene = compile(&parse(&source.to_string()).unwrap(), 0).unwrap();
    (*scene.parts["test"].mesh).clone()
}

fn volume(mesh: &Mesh) -> f32 {
    mesh.triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| mesh.points[i]);
            a.dot(b.cross(c)) / 6.
        })
        .sum()
}

#[test]
fn signed_distance_operations_and_capsules() {
    let balls = json!([[-0.5, 0, 0, 1.0], [0.5, 0, 0, 1.0]]);
    let a = volume(&field("union", 0., balls.clone()));
    let b = volume(&field("subtract", 0., balls.clone()));
    let c = volume(&field("intersect", 0., balls.clone()));
    let blended = volume(&field("union", 0.5, balls));
    let sphere = 4. * std::f32::consts::PI / 3.;
    assert!((a + c - 2. * sphere).abs() < 0.12);
    assert!((b + c - sphere).abs() < 0.12);
    assert!(a > b && b > c && blended > a);
    let capsule = field("union", 0., json!([[0, 0, 0, 0, 2, 0, 1]]));
    assert!((volume(&capsule) - sphere - 2. * std::f32::consts::PI).abs() < 0.2);
}

#[test]
fn blends_consume_radial_groups_and_rebuild_all_lods() {
    let a = parse(
        r##"asset Wheel:
    metal = material("#777777")
    lightmap = 512
    cast = blend([hub,spokes,rim],12mm,60).material(metal)
    hub = cylinder(80mm,60mm).material(metal)
    rim = ring(190mm,240mm,60mm).material(metal)
    spokes = box(160mm,50mm,50mm).material(metal).radial(5,140mm)
"##,
    )
    .unwrap();
    let mut previous = usize::MAX;
    for lod in 0..=2 {
        let scene = compile(&a, lod).unwrap();
        assert_eq!(scene.parts.len(), 1);
        let mesh = &scene.parts["cast"].mesh;
        // A wheel with five apertures is a single connected genus-five shell.
        assert_eq!(
            mesh.points.len() as i32 - mesh.triangles.len() as i32 / 2,
            -8
        );
        assert!(scene.triangles < previous);
        previous = scene.triangles;
        assert!(
            mesh.lightmap
                .iter()
                .flatten()
                .all(|v| v.is_finite() && v.min_element() > 0. && v.max_element() < 1.)
        );
        assert!(export::glb(&a, &scene).is_ok());
    }
}

#[test]
fn bores_and_transformed_input_bounds_survive_remeshing() {
    let a = parse(
        r##"asset Bore:
    metal = material("#777777")
    bored = blend([shell,tool],resolution=40,operation="subtract").material(metal)
    shell = box(1,1,1).material(metal).offset(x=2)
    tool = cylinder(0.2,2).offset(2,-0.5,0).material(metal)
"##,
    )
    .unwrap();
    let scene = compile(&a, 0).unwrap();
    let mesh = &scene.parts["bored"].mesh;
    assert!((volume(mesh) - (1. - std::f32::consts::PI * 0.04)).abs() < 0.035);
    assert_eq!(mesh.points.len(), mesh.triangles.len() / 2);
    assert!(mesh.bounds()[0].distance(Vec3::new(1.5, 0., -0.5)) < 0.015);
}

#[test]
fn modifier_syntax_and_bad_inputs() {
    let source = r##"asset Shapes:
    metal = material("#777777")
    core = box(1,1,1).material(metal).remesh(24)
    bud = ellipsoid([0.3,0.5,0.3]).material(metal).offset(x=0.5).blend_into(core,0.1,30)
"##;
    let scene = compile(&parse(source).unwrap(), 0).unwrap();
    assert_eq!(scene.parts.len(), 1);
    assert!(scene.parts["bud"].bounds()[1].x > 0.74);
    for (from, to, msg) in [
        ("remesh(24)", "remesh(2)", "resolution"),
        ("core,0.1", "missing,0.1", "missing"),
        ("core,0.1", "core,-0.1", "radius"),
    ] {
        let bad = parse(&source.replace(from, to)).unwrap();
        assert!(compile(&bad, 0).err().unwrap().contains(msg));
    }
}

#[test]
fn union_closes_the_common_plane_of_abutting_solids() {
    let source = r##"asset Touch:
    paint = material("#888888")
    left = box(1,1,1).material(paint)
    right = box(1,1,1).material(paint).offset(x=1)
    whole = blend([left,right],resolution=32).material(paint)
"##;
    let scene = compile(&parse(source).unwrap(), 0).unwrap();
    let m = &scene.parts["whole"].mesh;
    assert_eq!(m.points.len(), m.triangles.len() / 2 + 2);
    assert!(m.points.iter().all(|p| {
        let q = (*p - Vec3::new(0.5, 0.5, 0.)).abs();
        q.x > 0.94 || q.y > 0.44 || q.z > 0.44
    }));
}
