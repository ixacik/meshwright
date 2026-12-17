use meshwright::{Scene, compile, diagnostics, parse, surfaces_touch};

fn scene(source: &str) -> Scene {
    compile(&parse(source).unwrap(), 0).unwrap()
}

const CUP: &str = r#"asset Vessel:
    china = material()
    dia = 67mm
    wall = [[dia/2-11.5mm,0],[dia/2-5.5mm,15mm],[dia/2-2.5mm,25mm],[dia/2,49mm]]
    bowl = revolve_section(wall,4mm,rim=2mm).material(china)
    liquid = fill_section(wall,4mm,level=0.68,rim=2mm,clearance=0.15mm).material(china)
    ear = fitted_handle(wall,4mm,start=38mm,end=15mm,reach=18mm,section=[7mm,8mm],flare=1.5mm,embed=1mm).material(china)"#;

fn closed(scene: &Scene, id: &str) {
    let mesh = &scene.parts[id].mesh;
    assert_eq!(mesh.points.len() * 2, mesh.triangles.len() + 4);
    let inspect = diagnostics::inspect(scene, id, None).unwrap();
    assert_eq!(
        inspect["self_intersections"]["triangle_pairs"], 0,
        "{id}: {inspect}"
    );
}

#[test]
fn resize_preserves_two_fitted_roots_and_fill() {
    for dia in [67, 70] {
        let scene = scene(&CUP.replace("67mm", &format!("{dia}mm")));
        for id in ["bowl", "ear", "liquid"] {
            closed(&scene, id);
        }
        let bowl = &scene.parts["bowl"];
        let liquid = &scene.parts["liquid"];
        let ear = &scene.parts["ear"];
        assert!(surfaces_touch(bowl, ear));
        assert!(!surfaces_touch(bowl, liquid));
        assert!(!surfaces_touch(ear, liquid));
        assert!((bowl.mesh.bounds()[1].y - 0.049).abs() < 1e-7);
        assert!((liquid.mesh.bounds()[1].y - (0.004 + 0.68 * 0.043)).abs() < 1e-7);
        let ring = &ear.mesh.points[..ear.mesh.points.len() - 2];
        for p in ring[..32].iter().chain(&ring[ring.len() - 32..]) {
            let r = 0.0005 * (dia - 67) as f32
                + if p.y < 0.015 {
                    0.022 + 0.4 * p.y
                } else if p.y < 0.025 {
                    0.028 + 0.3 * (p.y - 0.015)
                } else {
                    0.031 + 2.5 / 24. * (p.y - 0.025)
                };
            assert!((r - p.x.hypot(p.z) - 0.001).abs() < 1e-7);
        }
    }
}

const HOUSING: &str = r#"asset Housing:
    paint=material()
    body=guided_loft(front=[[0,50mm],[141mm,55mm],[200mm,60mm]],rear=[[0,-40mm],[200mm,-40mm]],
        left=[[0,-60mm],[100mm,-70mm],[200mm,-60mm]],right=[[0,60mm],[200mm,60mm]],
        corner=[[0,8mm],[200mm,10mm]]).material(paint)"#;

#[test]
fn four_guides_retain_independent_knot_heights() {
    for z in [55, 88] {
        let s = scene(&HOUSING.replace("55mm", &format!("{z}mm")));
        closed(&s, "body");
        let p = &s.parts["body"].mesh.points;
        for (height, axis, value) in [
            (0.141, 2, z as f32 * 0.001),
            (0.141, 2, -0.040),
            (0.1, 0, -0.070),
            (0.1, 0, 0.060),
        ] {
            assert!(
                p.iter()
                    .any(|q| (q.y - height).abs() < 1e-7 && (q[axis] - value).abs() < 1e-7)
            );
        }
    }
}

#[test]
fn reject_impossible_sections() {
    for (src, from, to, reason) in [
        (CUP, "rim=2mm", "rim=3mm", "rim"),
        (CUP, "level=0.68", "level=1.1", "level"),
        (CUP, "start=38mm", "start=25mm", "footprints"),
        (CUP, "embed=1mm", "embed=4mm", "embed"),
        (CUP, "embed=1mm", "embed=3.95mm", "inner wall"),
        (HOUSING, "[0,8mm]", "[0,80mm]", "corner"),
        (HOUSING, "[0,8mm]", "[1mm,8mm]", "heights"),
    ] {
        let e = parse(&src.replace(from, to)).err().unwrap();
        assert!(e.contains(reason), "{e}");
    }
}

#[test]
fn endpoint_frames_follow_wall_resize_and_transform() {
    use glam::Vec3;
    for dia in [67, 70] {
        let text = CUP.replace("67mm", &format!("{dia}mm")).replace(
            "embed=1mm)",
            "embed=1mm).rotate(y=45).offset(11mm,20mm,3mm)",
        );
        let s = scene(&text);
        let frame = s.parts["ear"].frame;
        for (name, y, r) in [
            ("start", 0.038, 0.031 + 0.013 * 2.5 / 24.),
            ("end", 0.015, 0.028),
        ] {
            let anchor = s.anchor(&format!("ear.{name}")).unwrap();
            let x = r + 0.0005 * (dia - 67) as f32;
            assert!(anchor.p.abs_diff_eq(frame.point(Vec3::new(x, y, 0.)), 1e-7));
            assert!(anchor.normal().abs_diff_eq(frame.q * -Vec3::X, 1e-5));
        }
    }
}

#[test]
fn indexed_route_json_validation() {
    use serde_json::json;
    let mut model = json!({"name":"Route","materials":{"m":{"color":"#FFFFFE","roughness":0.2}},
    "parts":[{"id":"test","material":"m","form":{"indexed":{
        "points":[[0,0,0],[1,0,0],[0,1,0],[0,0,1]],
        "triangles":[[0,2,1],[0,1,3],[0,3,2],[1,2,3]],
        "route":[[0,0,0],[1,0,0]]
    }}}]});
    let s = scene(&model.to_string());
    assert_eq!(s.anchor("test.end").unwrap().p, glam::Vec3::X);
    for route in [json!([[0, 0, 0]]), json!([[0, 0, 0], [0, 0, 0]])] {
        model["parts"][0]["form"]["indexed"]["route"] = route;
        let err = parse(&model.to_string())
            .and_then(|a| compile(&a, 0))
            .err()
            .unwrap();
        assert!(err.contains("indexed route"), "{err}");
    }
}

const POP: &str = r#"asset VesselSites:
    m=material()
    wall=[[15mm,0],[17mm,12mm],[31mm,22mm],[26mm,31mm],[33mm,49mm]]
    bowl=revolve_section(wall,4mm,sides=16).material(m)
    for p,rot,size,id in scatter_vessel(wall,4mm,48,3mm,seed=12,level=0.85,clearance=0.2mm,scale=[0.8,1.2],sides=16):
        bead=box(2mm*size,4mm*size,4mm*size).pivot(y=2mm*size).offset(p).rotate(rot).material(m)"#;

#[test]
fn vessel_sites_contained_separated_and_prefix_stable() {
    let a = scene(POP);
    let b = scene(&POP.replace(",48,", ",64,"));
    let c = scene(&POP.replace("seed=12", "seed=19"));
    assert_ne!(a.parts["bead_0"].frame.p, c.parts["bead_0"].frame.p);
    let mut prior = vec![];
    for i in 0..48 {
        let id = format!("bead_{i}");
        let bead = &a.parts[&id];
        let f = bead.frame;
        assert_eq!(b.parts[&id].frame.p, f.p);
        assert_eq!(b.parts[&id].frame.q, f.q);
        assert!(!surfaces_touch(&a.parts["bowl"], bead));
        let [lo, hi] = bead.mesh.bounds();
        let r = (hi - lo).length() / 2.;
        let center = f.point((lo + hi) * 0.5);
        assert!(center.y - r >= 0.00419 && center.y + r <= 0.004 + 0.043 * 0.85 - 0.00019);
        for &(p, other) in &prior {
            assert!(center.distance(p) >= r + other + 0.00019);
        }
        prior.push((center, r));
    }
    for (from, to, reason) in [
        ("48,3mm", "48,31mm", "placed 0"),
        ("48,3mm", "48,0mm", "positive bounding"),
        ("level=0.85", "level=1.5", "level"),
        ("clearance=0.2mm", "clearance=-1mm", "clearance"),
    ] {
        let e = parse(&POP.replace(from, to)).err().unwrap();
        assert!(e.contains(reason), "{e}");
    }
}
