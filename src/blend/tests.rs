use super::*;
use crate::{compile, parse};

fn metrics(points: Vec<(f32, f32)>) -> (f32, f32) {
    let n = points.len();
    assert!(n > 100, "insufficient samples {n}");
    let (a, b) = points
        .into_iter()
        .fold((0., 0.), |(a, b), (x, y)| (a + x * x, b + y * y));
    ((a / n as f32).sqrt(), (b / n as f32).sqrt())
}

#[test]
fn analytical_sphere_preserves_curvature() {
    let source = r#"asset Sphere:
    m = material()
    shape = sdf([[0,0,0,0.2]],resolution=40).material(m)"#;
    let scene = compile(&parse(source).unwrap(), 0).unwrap();
    let mesh = &scene.parts["shape"].mesh;
    let mut samples = vec![];
    for (tri, ns) in mesh.triangles.iter().zip(&mesh.normals) {
        for (&idx, &n) in tri.iter().zip(ns) {
            let p = mesh.points[idx];
            let normal = p.normalize();
            samples.push((
                (p.length() - 0.2) * 1000.,
                normal.cross(n).length().atan2(normal.dot(n)).to_degrees(),
            ));
        }
    }
    let (mm, degrees) = metrics(samples);
    assert!(mm < 0.001 && degrees < 0.1, "{mm} mm, {degrees}° RMS");
}

#[test]
fn fusion_keeps_flange_flats_and_ring_highlights() {
    // At 144 across the wheel the flange fillets are only ~1.3 cells wide.
    let source = r#"asset Wheel:
    segments = 96
    m = material()
    boss = revolve([[52mm,161mm],[61mm,175mm],[64mm,198mm],[62mm,211mm],[58mm,216mm],[52mm,217mm]]).material(m)
    spoke = profile_sweep([[0,0,0],[35mm,5mm,0],[85mm,3mm,0],[139mm,-5mm,0]],
        [[0,[76mm,41mm,11mm]],[0.2,[53mm,36mm,10mm]],[0.72,[36mm,26mm,6mm]],
         [0.87,[37mm,24mm,4mm]],[1,[57mm,22mm,4mm]]],up=[0,0,1])
        .offset(y=192mm).radial(5,48mm,180deg).material(m)
    flange = ring(177mm,205mm,20mm,4mm).offset(y=185mm).material(m)
    casting = blend([boss,spoke,flange],radius=10mm,resolution=144).material(m)"#;
    let scene = compile(&parse(source).unwrap(), 0).unwrap();
    let mesh = &scene.parts["casting"].mesh;
    let mut front = vec![];
    let mut rim = vec![];
    let mut volume = 0.;
    let mut area = 0.;
    for (tri, ns) in mesh.triangles.iter().zip(&mesh.normals) {
        let [a, b, c] = tri.map(|k| mesh.points[k]);
        volume += a.dot((b - a).cross(c - a)) / 6.;
        area += (b - a).cross(c - a).length() * 0.5;
        for (&idx, &n) in tri.iter().zip(ns) {
            let p = mesh.points[idx];
            let angle = |v: Vec3| n.cross(v).length().atan2(n.dot(v)).to_degrees();
            let radial = p.with_y(0.);
            let radius = radial.length();
            if p.y > 0.203
                && (0.183..0.199).contains(&radius)
                && (p.z.atan2(p.x) * 5.).sin().abs() > 0.92
            {
                front.push(((p.y - 0.205) * 1000., angle(Vec3::Y)));
            }
            if (0.191..0.199).contains(&p.y) && radius > 0.202 {
                rim.push(((radius - 0.205) * 1000., angle(radial.normalize())));
            }
        }
    }
    let (front_mm, front_deg) = metrics(front);
    let (rim_mm, rim_deg) = metrics(rim);
    assert!(
        front_mm < 0.001 && front_deg < 0.9,
        "{front_mm} mm, {front_deg}° RMS"
    );
    // 96 sides inscribed in the nominal circle. Sagitta is 0.110 mm.
    assert!(
        rim_mm < 0.110 && rim_deg < 1.1,
        "{rim_mm} mm, {rim_deg}° RMS"
    );
    // Stay within 1% of the pre-projection volume and surface area.
    assert!((volume / 0.00211068 - 1.).abs() < 0.01, "volume {volume}");
    assert!((area / 0.212711 - 1.).abs() < 0.01, "area {area}");
    assert_eq!(
        mesh.points.len() as i32 - (mesh.triangles.len() / 2) as i32,
        -8
    );
}

#[test]
fn positive_radius_keeps_overlapping_planes_flat() {
    let source = r#"asset Parallel:
    paint = material()
    left = box(1,1,1).material(paint)
    right = box(1,1,1).material(paint).offset(x=0.5)
    whole = blend([left,right],radius=0.15,resolution=48).material(paint)"#;
    let scene = compile(&parse(source).unwrap(), 0).unwrap();
    let m = &scene.parts["whole"].mesh;
    let err = m
        .points
        .iter()
        .filter(|p| p.y > 0.9 && p.x > -0.25 && p.x < 0.75 && p.z.abs() < 0.25)
        .map(|p| (p.y - 1.).abs())
        .fold(0., f32::max);
    assert!(err < 1e-5, "max plane displacement {err}");
    // Offset the second block above the first. The re-entrant corner at
    // (0,1) should still receive a fillet, touching (-k/4,1+k/4).
    let stepped = source.replace("offset(x=0.5)", "offset(x=0.5,y=0.5)");
    let scene = compile(&parse(&stepped).unwrap(), 0).unwrap();
    let m = &scene.parts["whole"].mesh;
    let reach = m
        .points
        .iter()
        .filter(|p| p.z.abs() < 0.25)
        .map(|p| (-p.x).min(p.y - 1.))
        .fold(0., f32::max);
    assert!((0.022..0.045).contains(&reach), "fillet reach {reach}");
}

#[test]
fn tight_smooth_join_requires_a_front_facing_normal_on_both_sides() {
    let sloping = glam::Vec3::new(0.8, -0.6, 0.);
    let faces = [glam::Vec3::Y, sloping];
    let n = super::shared_normal(glam::Vec3::Y, &faces).unwrap();
    assert!(n.is_normalized() && faces.iter().all(|&f| f.dot(n) > 0.05));
    assert!(super::shared_normal(glam::Vec3::X, &[sloping, -sloping]).is_none());
}
