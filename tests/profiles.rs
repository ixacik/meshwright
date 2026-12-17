use glam::Vec3;
use meshwright::{Scene, compile, export, parse};
use serde_json::{Value, json};

fn solid(form: Value) -> Result<Scene, String> {
    let source = json!({
        "name":"Test","lightmap":1024,
        "materials":{"m":{"color":"#CCCCCC","roughness":0.55}},
        "parts":[{"id":"test","material":"m","form":form}]
    });
    compile(&parse(&source.to_string())?, 0)
}

#[test]
fn concave_caps_retain_the_open_notch_in_both_windings() {
    // A U whose centroid and vertex average both fall inside the notch.
    let mut p = vec![
        [0, 0],
        [4, 0],
        [4, 4],
        [3, 4],
        [3, 1],
        [1, 1],
        [1, 4],
        [0, 4],
    ];
    let q = p.clone();
    p[1..].reverse();
    let scene = solid(json!({"profile_loft":{"sections":[[0,p],[2,q]]}})).unwrap();
    let mesh = &scene.parts["test"].mesh;
    let mut caps = [0., 0.];
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| mesh.points[i]);
        if a.y == b.y && a.y == c.y {
            let normal = (b - a).cross(c - a);
            let center = (a + b + c) / 3.;
            assert!(center.x <= 1. || center.x >= 3. || center.z <= 1.);
            caps[(a.y / 2.) as usize] += normal.y * 0.5;
        }
    }
    assert_eq!(caps, [-10., 10.]);
    assert_eq!(mesh.lightmap.len(), mesh.triangles.len());
}

#[test]
fn unequal_vertex_counts_keep_original_corners() {
    let p = [[1, 0], [0, -1], [-1, 0], [0, 1]];
    let q = [[2, 0], [1, -1], [-1, -1], [-2, 0], [-1, 1], [1, 1]];
    let scene = solid(json!({"profile_loft":{"sections":[[0,p],[2,q]]}})).unwrap();
    let mesh = &scene.parts["test"].mesh;
    for [x, z] in p {
        assert!(mesh.points.contains(&Vec3::new(x as f32, 0., z as f32)));
    }
    for [x, z] in q {
        assert!(mesh.points.contains(&Vec3::new(x as f32, 2., z as f32)));
    }
}

#[test]
fn sampled_sweep_keeps_waypoints_section_keys_and_twist() {
    let src = r#"
asset Trim:
    m = material()
    path = [[0,0,0],[0,1,0],[0,2,0]]
    rings = [[0,[1,1]],[0.25,[1,1]],[1,[1,1]]]
    seal = profile_sweep(path,rings,steps=1).material(m)
"#;
    let scene = compile(&parse(src).unwrap(), 0).unwrap();
    let mut sweep = json!({"profile_sweep":{
        "path":[[0,0,0],[0,1,0],[0,2,0]],
        "sections":[[0,[1,1]],[0.25,[1,1]],[1,[1,1]]],
        "steps":1
    }});
    let points = &scene.parts["seal"].mesh.points;
    assert_eq!(points.len(), 4 * 48);
    assert_eq!(
        points,
        &solid(sweep.clone()).unwrap().parts["test"].mesh.points
    );
    sweep["profile_sweep"]["twist"] = json!(120);
    let twisted = solid(sweep.clone()).unwrap();
    assert_eq!(twisted.parts["test"].mesh.points.len(), 9 * 48);
    for bad in [0, 17] {
        sweep["profile_sweep"]["steps"] = json!(bad);
        assert!(solid(sweep.clone()).err().unwrap().contains("steps"));
    }
}

#[test]
fn transported_profiles_export_at_all_lods() {
    let src = r##"
asset Spoke:
    alloy = material("#ADB9CC", 0.26, 0.85)
    path_points = [[0,0,0],[36mm,5mm,0],[95mm,16mm,8mm],[160mm,11mm,28mm]]
    shapes = [[0,[45mm,22mm,5mm]],[0.42,[24mm,16mm]],[1,[44mm,17mm,6mm]]]
    arm = profile_sweep(path_points, shapes, twist=18deg, up=[0,0,1]).material(alloy).uv("wrap")
"##;
    let spec = parse(src).unwrap();
    let mut count = usize::MAX;
    for lod in 0..=2 {
        let scene = compile(&spec, lod).unwrap();
        assert!(scene.triangles < count);
        count = scene.triangles;
        let m = &scene.parts["arm"].mesh;
        assert!(
            m.uv.iter()
                .flatten()
                .all(|v| v.min_element() >= 0. && v.max_element() <= 1.)
        );
        assert!(m.tangents.iter().flatten().all(|v| v.is_finite()));
        let start = scene.anchor("arm.start").unwrap();
        let end = scene.anchor("arm.end").unwrap();
        assert!(start.normal().distance(-Vec3::new(36., 5., 0.).normalize()) < 1e-5);
        assert!(end.normal().distance(Vec3::new(65., -5., 20.).normalize()) < 1e-5);
        assert_eq!(&export::glb(&spec, &scene).unwrap()[..4], b"glTF");
    }
}

#[test]
fn straight_sweep_respects_width_axis_twist_and_station() {
    let scene = solid(json!({"profile_sweep":{
        "path":[[0,0,0],[4,0,0]],"sections":[[0,[2,1]],[0.25,[4,1]],[1,[1,1]]],
        "twist":90,"up":[0,0,1]
    }}))
    .unwrap();
    let mesh = &scene.parts["test"].mesh;
    let angle = 22.5f32.to_radians();
    for target in [
        Vec3::Z,
        Vec3::new(1., -2. * angle.sin(), 2. * angle.cos()),
        Vec3::new(4., -0.5, 0.),
    ] {
        assert!(mesh.points.iter().any(|v| v.distance(target) < 1e-5));
    }
}

#[test]
fn densely_sampled_rounded_caps_avoid_slivers() {
    let src = r##"
asset Blade:
    segments = 76
    paint = material("#6B7E80", 0.4)
    root = [39mm,44mm,10mm]
    tip = [33mm,23mm,7mm]
    blade = profile_loft([[0,root],[10mm,tip]]).material(paint)
"##;
    let scene = compile(&parse(src).unwrap(), 0).unwrap();
    assert!(scene.warnings.is_empty(), "{:?}", scene.warnings);
}

#[test]
fn invalid_sections_paths_and_frames_are_rejected() {
    for (form, err) in [
        (
            json!({"profile_loft":{"sections":[[1,[1,1]],[1,[1,1]]]}}),
            "increasing",
        ),
        (
            json!({"profile_loft":{"sections":[[0,[[0,0],[2,2],[0,2],[2,0]]],[1,[1,1]]]}}),
            "edges 0 and 2 intersect or overlap",
        ),
        (
            json!({"profile_loft":{"sections":[[0,[2,1,1]],[1,[1,1]]]}}),
            "corner radius must be positive and below both half-spans (section 0, station 0)",
        ),
        (
            json!({"profile_loft":{"sections":[
                [0,[[1,1],[1,-1],[-1,-1],[-1,1]]],
                [1,[[-1,-1],[-1,1],[1,1],[1,-1]]]
            ]}}),
            "edge 0 reverses between samples 0 and 1 (stations 0 to 1)",
        ),
        (
            json!({"profile_sweep":{"path":[[0,0,0],[1,0,0]],"sections":[[0,[1,1]],[2,[1,1]]]}}),
            "arc fractions",
        ),
        (
            json!({"profile_sweep":{"path":[[0,0,0],[1,0,0]],"up":[1,0,0],"sections":[[0,[1,1]],[1,[1,1]]]}}),
            "nonparallel",
        ),
        (
            json!({"profile_sweep":{"path":[[0,0,0],[1,0,0],[0,0,0]],"sections":[[0,[1,1]],[1,[1,1]]]}}),
            "reverses",
        ),
        (
            json!({"profile_sweep":{"path":[[0,0,0],[1,0,0],[1,1,0]],"sections":[[0,[4,4]],[1,[4,4]]]}}),
            "folds",
        ),
    ] {
        let message = solid(form).err().unwrap();
        assert!(message.contains(err), "{message}");
    }
}

#[test]
fn tapered_round_sections_keep_circular_corners_and_planar_flats() {
    let source = r#"asset Rail:
    m = material()
    rail = profile_sweep([[0,0,0],[0,0.2,0]],[
        [0,[90mm,26mm,10mm]],[0.12,[32mm,26mm,4mm]],
        [0.61,[21mm,26mm,6mm]],[1,[36mm,26mm,2mm]]],up=[1,0,0]).material(m)"#;
    let a = parse(source).unwrap();
    for lod in 0..=2 {
        let s = compile(&a, lod).unwrap();
        let m = &s.parts["rail"].mesh;
        let n = 48 >> lod;
        let k = n / 4;
        for row in m.points.chunks_exact(n) {
            let r = row[0].x - row[k - 1].x;
            let center = Vec3::new(row[k - 1].x, row[0].y, row[1].z);
            assert!(r > 0.);
            for p in &row[1..k] {
                assert!(
                    (p.distance(center) - r).abs() < 2e-7,
                    "{p} vs {center}, radius {r}"
                );
            }
        }
        // Both caps stay planar despite a steep taper. The entire negative
        // depth face, including both fillet tangent points, shares its normal.
        for (&tri, &ns) in m.triangles.iter().zip(&m.normals) {
            let [p, q, r] = tri.map(|i| m.points[i]);
            if p.y == q.y && q.y == r.y {
                let outward = if p.y == 0. { -Vec3::Y } else { Vec3::Y };
                assert!(ns.iter().all(|n| n.distance(outward) < 1e-5));
            } else {
                for (id, normal) in tri.into_iter().zip(ns) {
                    if (k - 1..=k + 1).contains(&(id % n)) {
                        assert!(normal.distance(-Vec3::Z) < 1e-5, "{normal}");
                    }
                }
            }
        }
    }
}

#[test]
fn transported_frame_is_independent_of_lod_and_added_station() {
    let source = r#"asset Handle:
    m = material()
    bar = profile_sweep([[0,0,0],[1,0,0],[2,1,0.5],[3,0,1.5],[4,0,2]],
        [[0,[0.09,0.05]],[1,[0.09,0.05]]],up=[0,0,1],twist=32deg).material(m)"#;
    let mut reference = None;
    for text in [
        source.to_owned(),
        source.replace("[1,[0.09", "[0.39,[0.09,0.05]],[1,[0.09"),
    ] {
        let a = parse(&text).unwrap();
        for lod in 0..=2 {
            let s = compile(&a, lod).unwrap();
            let m = &s.parts["bar"].mesh;
            let tip = m.points[m.points.len() - (48 >> lod)];
            let base = *reference.get_or_insert(tip);
            assert!(tip.distance(base) < 1e-6, "{tip} vs {base}");
        }
    }
}
