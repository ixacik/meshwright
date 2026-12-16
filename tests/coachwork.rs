use glam::Vec3;
use meshwright::{Compiler, compile, parse};
use serde_json::json;

const COACH: &str = include_str!("../examples/coachwork.mesh");

#[test]
fn shared_rails_survive_two_edits_at_every_lod() {
    for (flare, crown) in [(60, 340), (80, 340), (60, 355), (80, 355)] {
        let edit = COACH
            .replace("flare = 60mm", &format!("flare = {flare}mm"))
            .replace("crown = 340mm", &format!("crown = {crown}mm"));
        let asset = parse(&edit).unwrap();
        let c = Compiler::new(&asset).unwrap();
        for lod in 0..=2 {
            let scene = c.lod(lod).unwrap();
            assert!(scene.warnings.is_empty(), "{:?}", scene.warnings);
            assert_eq!(scene.parts.len(), 8);
            assert_eq!(scene.groups.len(), 1);
            let host = &scene.parts["quarter"].mesh;
            let lip = &scene.parts["arch_return"].mesh;
            let liner = &scene.parts["arch_liner"].mesh;
            let backing = &scene.parts["arch_back"].mesh;
            let n = scene.checks[0]["stations"].as_u64().unwrap() as usize;
            for (a, b) in lip
                .points
                .chunks_exact(lip.points.len() / n)
                .zip(liner.points.chunks_exact(liner.points.len() / n))
            {
                assert!(host.points.contains(&a[0]));
                assert!(host.points.contains(a.last().unwrap()));
                assert_eq!(a[a.len() - 3], b[0]);
                assert_eq!(a[a.len() - 2], *b.last().unwrap());
                assert!(backing.points.contains(&b[b.len() / 2 - 1]));
            }
            let at = |s| scene.anchor(s).unwrap().p;
            let center = Vec3::new(0., crown as f32, flare as f32) * 0.001;
            assert!(at("arch_return.edge(0.5)").distance(center) < 2e-6);
            assert!(
                at("arch_liner.edge(0.5)").distance(center - Vec3::new(0., 0.007, 0.024)) < 2e-6
            );
            assert!(
                at("arch_liner.surface(0.5,1)").distance(center + Vec3::new(0., 0.025, -0.314))
                    < 2e-6
            );
            assert!(at("arch_return.edge(1)").distance(at("quarter.surface(1,0)")) < 2e-6);
            assert!((at("arch_back.surface(0.5,1)").y + 0.085).abs() < 2e-6);
            assert_eq!(scene.parts["door_cover"].material, "paint");
            assert_eq!(
                scene.parts["door_return"].source.as_deref(),
                Some("coachwork:lip")
            );
            let check = &scene.checks[1];
            assert_eq!(check["backed"], true);
            assert!(check["max_deviation_mm"].as_f64().unwrap() < 0.5);
            for measured in check["sampled_gap_mm"].as_array().unwrap() {
                assert!((measured.as_f64().unwrap() - 3.).abs() < 0.10, "{check}");
            }
        }
    }
}

#[test]
fn json_and_language_make_the_same_shut_line_and_clipped_rails() {
    let source = r#"asset Lid:
    body = material()
    seal = material()
    shell = panel([[[0,0,0],[1,0,0]],[[0,1,0],[1,1,0]]],[0,0,-3mm])
        .extract_region("lid",[[0.25,0.25],[0.25,0.75],[0.75,0.75],[0.75,0.25]],3mm,12mm,1.5mm,seal)
        .return_edge("lip","left",18mm,span=[0.1,0.8],liner=seal,length=160mm)
        .material(body)"#;
    let mat = json!({"color":"#ffffff","roughness":0.5});
    let raw = json!({"name":"Lid","materials":{"body":mat,"seal":mat},"parts":[
      {"id":"shell","material":"body","form":{"panel":{"rows":[[[0,0,0],[1,0,0]],[[0,1,0],[1,1,0]]],"back":[0,0,-0.003]}},
       "regions":[{"name":"lid","outline":[[0.25,0.25],[0.25,0.75],[0.75,0.75],[0.75,0.25]],"gap":0.003,"depth":0.012,"edge_radius":0.0015,"seal":"seal"}],
       "returns":[{"name":"lip","edge":"left","depth":0.018,"span":[0.1,0.8],"liner":"seal","length":0.16}]}
    ]});
    let a = compile(&parse(source).unwrap(), 0).unwrap();
    let b = compile(&parse(&raw.to_string()).unwrap(), 0).unwrap();
    for (name, p) in &a.parts {
        assert_eq!(p.mesh.points, b.parts[name].mesh.points);
        assert_eq!(p.mesh.triangles, b.parts[name].mesh.triangles);
    }
    assert_eq!(a.checks, b.checks);
    assert_eq!(a.anchor("lip_return.edge(0)").unwrap().p, Vec3::Y * 0.1);
    assert_eq!(a.anchor("lip_return.edge(1)").unwrap().p, Vec3::Y * 0.8);
    let bounds = |s: &str| a.parts[s].mesh.bounds();
    let seal = bounds("lid_seal");
    assert!((seal[1].z + 0.012).abs() < 1e-6);
    assert!((bounds("lid_cover")[0].x - 0.262).abs() < 1e-6);
    assert_eq!(bounds("lid_return")[0].z, seal[1].z);
    assert_eq!(bounds("lid_rim")[0].z, seal[1].z);
    assert!(bounds("lid_rim")[0].x >= seal[0].x);
    assert!(bounds("lid_return")[1].x <= seal[1].x);
    // Each edge direction also works when the back vector reverses.
    for side in ["left", "right", "front", "rear"] {
        let revised = source.replace("left", side).replace("-3mm", "3mm");
        compile(&parse(&revised).unwrap(), 0).unwrap();
    }
}

#[test]
fn rejected_inputs_name_the_affected_operation() {
    for (from, to, reason) in [
        ("gap=3mm", "gap=0", "gap"),
        ("return_edge=12mm", "return_edge=1mm", "return deeper"),
        ("length=290mm", "length=0", "positive length"),
        ("depth=24mm", "depth=2mm", "depth"),
        ("clearance=32mm", "clearance=-1mm", "clearance"),
        ("floor_height=-85mm", "floor_height=190mm", "floor_height"),
        ("front", "diagonal", "front, rear"),
        ("radius=4mm", "span=[0.4,0.2]", "span"),
        ("gap=3mm", "gap=2", "outline"),
    ] {
        let err = compile(&parse(&COACH.replace(from, to)).unwrap(), 0)
            .err()
            .unwrap();
        assert!(err.contains(reason), "{from}: {err}");
    }
}

#[test]
fn tight_adaptive_cover_shares_vertices_and_normals_with_both_shoulders() {
    let source = COACH.replace("seal=rubber", "seal=rubber,tolerance=0.02mm");
    let asset = parse(&source).unwrap();
    let scene = compile(&asset, 2).unwrap();
    let exterior = |name: &str| {
        let mesh = &scene.parts[name].mesh;
        let mut map = std::collections::BTreeMap::new();
        for (tri, n) in mesh.triangles.iter().zip(&mesh.normals) {
            for (&id, &normal) in tri.iter().zip(n) {
                if normal.z > 0.85 {
                    map.insert(mesh.points[id].to_array().map(f32::to_bits), normal);
                }
            }
        }
        map
    };
    for (a, b) in [("quarter", "door_rim"), ("door_return", "door_cover")] {
        let left = exterior(a);
        let right = exterior(b);
        let mut shared = 0;
        for (position, normal) in &left {
            if let Some(other) = right.get(position) {
                shared += 1;
                assert_eq!(normal, other, "{a} to {b}");
            }
        }
        assert!(shared > 20, "only {shared} matched samples for {a} to {b}");
    }
    assert!(scene.checks[1]["max_deviation_mm"].as_f64().unwrap() <= 0.0201);
}

#[test]
fn tyre_checks_clipped_faces_even_when_every_vertex_is_outside() {
    // All face vertices are at X = ±1 m, far outside the tyre radius.
    let src = r#"asset Envelope:
    paint = material()
    quarter = panel([[[-1,0,0],[1,0,0]],[[-1,1,0],[1,1,0]]],[0,0,-3mm])
        .return_edge("arch","front",24mm,radius=4mm,liner=paint,length=290mm,
            floor_height=-500mm,tyre=[[0,-250mm,-160mm],200mm,200mm,30mm])
        .material(paint)"#;
    let scene = compile(&parse(src).unwrap(), 0).unwrap();
    let margin = scene.checks[0]["radial_margin_in_padded_width_mm"]
        .as_f64()
        .unwrap();
    assert!((margin - 43.).abs() < 0.001);
    for (dims, part) in [
        ("235mm,200mm,10mm", "arch_liner"),
        ("200mm,300mm,10mm", "arch_back"),
    ] {
        let changed = src.replace("200mm,200mm,30mm", dims);
        let err = compile(&parse(&changed).unwrap(), 0).err().unwrap();
        assert!(err.contains("E425") && err.contains(part), "{err}");
    }
}
