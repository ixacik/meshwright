use glam::Vec3;
use meshwright::{Mesh, Scene, compile, export, parse};

fn scene(body: &str, lod: u8) -> Result<Scene, String> {
    let a = parse(&format!("asset Test:\n    m = material()\n    {body}"))?;
    let s = compile(&a, lod)?;
    export::glb(&a, &s)?;
    Ok(s)
}

// Highest intersection on the centreline. Use the resulting triangles,
// independently of the shape, vertex sampling and anchor implementation.
fn top(mesh: &Mesh, x: f32, z: f32) -> f32 {
    let mut y = f32::NEG_INFINITY;
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| mesh.points[i]);
        let ab = b - a;
        let ac = c - a;
        let ap = Vec3::new(x, 0., z) - a;
        let den = ab.cross(ac).y;
        if den.abs() < 1e-14 {
            continue;
        }
        let u = ap.cross(ac).y / den;
        let v = ab.cross(ap).y / den;
        if u.min(v).min(1. - u - v) >= -1e-5 {
            y = y.max(a.y + u * ab.y + v * ac.y);
        }
    }
    y
}

#[test]
fn signed_dish_preserves_the_base_and_refines_to_tolerance() {
    let mut counts = vec![];
    for lod in 0..=2 {
        let s=scene(r#"cap = box(18mm,12mm,18mm).dish(0.65mm,skirt=8mm,tolerance=0.012mm).material(m).uv("top")
    space = box(115mm,12mm,18mm).dish(-0.4mm,axis="z").material(m).uv("wrap")"#,lod).unwrap();
        let m = &s.parts["cap"].mesh;
        let tol = 0.000012 * (1 << lod) as f32;
        for i in -48..=48 {
            let t = i as f32 / 50.;
            let surface = top(m, t * 0.009, 0.);
            let expected = 0.012 - 0.00065 * (1. - t * t);
            assert!(
                (surface - expected).abs() <= tol + 1e-7,
                "{lod} {t} {surface} {expected}"
            );
        }
        let m2 = &s.parts["space"].mesh;
        assert!((top(m2, 0., 0.) - 0.0124).abs() < 1e-6);
        for p in &m.points {
            if p.y < 0.008 {
                assert!(p.y.abs() < 1e-7 || (p.y - 0.008).abs() < 1e-7);
            }
        }
        counts.push(m.triangles.len());
    }
    assert!(counts[0] > counts[2]);
}

#[test]
fn rounded_caps_have_symmetric_crowns_with_mirrored_samples() {
    for lod in 0..=2 {
        let s = scene(
            r#"cap = profile_loft([[0,rounded_rect(18mm,18mm,1.3mm,steps=4)],
        [3.2mm,rounded_rect(17.55mm,17.7mm,1.48mm,steps=4)],
        [9.8mm,rounded_rect(14.9mm,15.15mm,1.65mm,steps=4)],
        [10.55mm,rounded_rect(14.28mm,14.63mm,1.74mm,steps=4)],
        [10.97mm,rounded_rect(13.47mm,13.82mm,1.69mm,steps=4)],
        [11.13mm,rounded_rect(12.38mm,12.75mm,1.33mm,steps=4)]],smooth=false)
        .dish(depth=0.45mm,axis="x",skirt=8mm).material(m).uv("top")"#,
            lod,
        )
        .unwrap();
        let cap = &s.parts["cap"].mesh;
        let l = top(cap, -0.005, 0.);
        let r = top(cap, 0.005, 0.);
        assert!((l - r).abs() < 0.00007);
        assert!((top(cap, 0., 0.) - 0.01068).abs() < 0.000061);
        assert!(cap.points.iter().any(|p| p.y == 0.));
    }
}

#[test]
fn centered_bend_has_equal_tails_and_preserves_legacy_start() {
    let s=scene(r#"center = box(20mm,2mm,9mm).refine(2).bend(20deg,"x",region=[0.1,0.9],pivot="center").material(m)
    start = box(20mm,2mm,9mm).refine(2).bend(20deg,"x",region=[0.1,0.9]).material(m)"#,0).unwrap();
    let m = &s.parts["center"].mesh;
    assert!((top(m, -0.009, 0.) - top(m, 0.009, 0.)).abs() < 1e-6);
    assert!((top(m, 0., 0.) - 0.002).abs() < 1e-6);
    let start = &s.parts["start"].mesh;
    assert!((top(start, -0.010, 0.) - 0.002).abs() < 1e-6);
    assert!(top(start, 0.008, 0.) > 0.004);
}

#[test]
fn rigid_path_frames_locate_assemblies_and_parts_at_the_same_station() {
    let s = scene(
        r#"rail = [[0,0,-4mm],[0,6mm,4mm]]
    component pair():
        cap = box(6mm,2mm,7mm).material(m)
        child = box(3mm,1mm,4mm).attach(cap.top).material(m)
    carrier = pair().follow(rail,at=5mm).offset(y=2mm)
    duplicate = box(6mm,2mm,7mm).material(m).follow(rail,z=0).offset(y=2mm)
    stop = box(3mm,1mm,2mm).material(m).follow(rail,at=arc_length(rail),orient=false)"#,
        0,
    )
    .unwrap();
    let f = s.parts["carrier_cap"].frame;
    assert!(f.p.distance(Vec3::new(0., 0.0046, -0.0012)) < 1e-7);
    assert!(f.normal().distance(Vec3::new(0., 0.8, -0.6)) < 1e-6);
    assert!(s.parts["duplicate"].frame.p.distance(f.p) < 1e-7);
    assert!(
        s.parts["carrier_child"]
            .frame
            .p
            .distance(f.point(Vec3::Y * 0.002))
            < 1e-7
    );
    assert_eq!(s.parts["stop"].frame.normal(), Vec3::Y);
}

#[test]
fn json_and_language_match_with_composed_operations() {
    let input = r##"{"name":"Sample","materials":{"m":{"color":"#abcdef","roughness":0.5}},
        "parts":[{"id":"test","material":"m","form":{"box":{"width":0.02,"height":0.01,"depth":0.015}},
        "follow":{"path":[[0,0,0],[0,0.03,0.04]],"at":0.025},
        "modifiers":[{"dish":{"depth":0.0004,"skirt":0.005}},{"bend":{"angle":3,"axis":"z","pivot":"center"}}]}]}"##;
    let a: meshwright::spec::Asset = serde_json::from_str(input).unwrap();
    let b = parse(
        r#"asset Sample:
    m=material()
    test=box(20mm,10mm,15mm).dish(0.4mm,skirt=5mm).bend(3deg,"z",pivot="center")
        .material(m).follow([[0,0,0],[0,30mm,40mm]],at=25mm)"#,
    )
    .unwrap();
    assert!(a.parts[0].modifiers == b.parts[0].modifiers);
    assert_eq!(a.parts[0].offset, b.parts[0].offset);
    assert_eq!(a.parts[0].rotate, b.parts[0].rotate);
    for lod in 0..=2 {
        let json = compile(&a, lod).unwrap();
        let text = compile(&b, lod).unwrap();
        assert_eq!(
            json.parts["test"].mesh.points,
            text.parts["test"].mesh.points
        );
    }
}

#[test]
fn invalid_follow_dish_and_pivot_report_a_design_error() {
    for (op, error) in [
        (r#".follow([[0,0,0],[0,0,1]],at=2)"#, "outside"),
        (r#".follow([[0,0,0],[0,1,0]],at=0)"#, "parallel"),
        (r#".follow([[0,0,0],[0,1,0]],z=0)"#, "increasing"),
        (r#".follow([[0,0,0],[0,0,1]],z=0,at=0)"#, "exactly one"),
        (r#".bend(0,pivot="left")"#, "pivot"),
        (r#".dish(3mm,skirt=8mm)"#, "smaller"),
        (r#".dish(0.5mm,axis="y")"#, "x or z"),
        (r#".dish(0.5mm,tolerance=0.0000001mm)"#, "tolerance"),
    ] {
        let err = scene(&format!("cap=box(10mm,10mm,10mm).material(m){op}"), 0)
            .err()
            .unwrap();
        assert!(err.contains(error), "{err}");
    }
}

#[test]
fn guide_example_has_symmetric_tilts_with_level_middle_row() {
    let source = include_str!("../docs/composition.md")
        .split("## Placing rigid rows")
        .nth(1)
        .unwrap()
        .split("```python")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let a = parse(source).unwrap();
    let scene = compile(&a, 0).unwrap();
    let mut rows = Vec::new();
    for part in scene.parts.values() {
        if part.frame.p.x.abs() < 1e-6 {
            rows.push(part.frame);
        }
    }
    rows.sort_by(|a, b| a.p.z.total_cmp(&b.p.z));
    assert_eq!(rows.len(), 5);
    assert!(rows[2].normal().distance(Vec3::Y) < 1e-6);
    assert!(rows.windows(2).all(|p| p[0].normal().z > p[1].normal().z));
    for (a, b) in rows.iter().zip(rows.iter().rev()) {
        assert!((a.p.y - b.p.y).abs() < 1e-6);
        assert!((a.normal().z + b.normal().z).abs() < 1e-6);
    }
}

#[test]
fn signed_stations_keep_the_parabolic_tangent_even_at_uneven_endpoints() {
    let s = scene(
        r#"guide = [[0,2mm,-20mm],[0,0.125mm,-5mm],[0,0.5mm,10mm],[0,4.5mm,30mm]]
    for z in [-20mm,-5mm,10mm,30mm]:
        row=box(6mm,2mm,5mm).follow(guide,z=z).material(m)"#,
        0,
    )
    .unwrap();
    for row in s.parts.values() {
        let f = row.frame;
        let expected = Vec3::new(0., 10. * f.p.z, 1.).normalize();
        assert!((f.q * Vec3::Z).distance(expected) < 1e-6);
    }
}
