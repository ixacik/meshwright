use glam::Vec2;
use meshwright::{Mesh, compile, export, parse};
use serde_json::{Value, json};

fn trimmed(cuts: Value, back: f32, mapping: &str) -> meshwright::Result<meshwright::Scene> {
    let source = json!({
        "name":"Hatch","lightmap":1024,
        "materials":{"alloy":{"color":"#A2B0C0","roughness":0.3}},
        "parts":[{"id":"shell","material":"alloy", "uv":{"mapping":mapping},
            "form":{"panel":{"rows":[[[0,0,0],[1,0,0]],[[0,1,0],[1,1,0]]],
                "back":[0,0,back],"openings":cuts}}}]
    });
    compile(&parse(&source.to_string())?, 0)
}

// A closed triangular surface with g through-holes has V-F/2 = 2-2g.
// Also shoot a line down the aperture to catch any residual caps.
fn through(mesh: &Mesh, line: Vec2, genus: isize) {
    assert_eq!(
        mesh.points.len() as isize - (mesh.triangles.len() / 2) as isize,
        2 - 2 * genus
    );
    for tri in &mesh.triangles {
        let [a, b, c] = tri.map(|k| mesh.points[k].truncate());
        let signed = [
            (b - a).perp_dot(line - a),
            (c - b).perp_dot(line - b),
            (a - c).perp_dot(line - c),
        ];
        assert!(
            signed.iter().any(|&v| v > 0.) && signed.iter().any(|&v| v < 0.),
            "cap at {line:?}"
        );
    }
}

#[test]
fn mirrored_recesses_pierce_both_skins_and_preserve_lightmaps() {
    let cuts = json!([{"center":[0.3,0.5],"size":[0.2,0.4],"depth":0.05,"transition":0.06,"radius":0.04,"taper":0.3,"mirror":true}]);
    for back in [-0.015_f32, 0.015] {
        for mapping in ["surface", "atlas", "wrap"] {
            let scene = trimmed(cuts.clone(), back, mapping).unwrap();
            let m = &scene.parts["shell"].mesh;
            for x in [0.3, 0.7] {
                through(m, Vec2::new(x, 0.5), 2);
            }
            assert!(m.points.iter().any(|p| (p.z.abs() - 0.065).abs() < 1e-6));
            for &[a, b, c] in &m.lightmap {
                assert_ne!((b - a).perp_dot(c - a), 0.);
                for p in [a, b, c] {
                    assert!(p.min_element() > 0. && p.max_element() < 1.);
                }
            }
        }
    }
}

#[test]
fn curved_patch_preserves_perforation_across_lods() {
    let a = parse(
        r##"asset Vent:
    steel = material("#6B7680", 0.44)
    hatch = patch([[[0,0,0],[0.5,0,0.1],[1,0,0]],
                   [[0,1,0],[0.5,1,0.2],[1,1,0]]], [0,0,-8mm], resolution=[52,44])
        .intake([0.5,0.5],[0.3,0.35],depth=35mm,transition=0.06,radius=0.035,taper=-0.2,lip_radius=2mm)
        .material(steel)
"##,
    )
    .unwrap();
    let mut previous = usize::MAX;
    for lod in 0..3 {
        let scene = compile(&a, lod).unwrap();
        let m = &scene.parts["hatch"].mesh;
        through(m, Vec2::splat(0.5), 1);
        assert!(m.triangles.len() < previous);
        previous = m.triangles.len();
        export::glb(&a, &scene).unwrap();
    }
}

#[test]
fn square_and_round_cutouts_coexist_on_one_panel() {
    let scene = trimmed(
        json!([
            {"center":[0.2,0.3],"size":[0.25,0.2]},
            {"center":[0.7,0.6],"size":[0.2,0.2],"radius":0.1}
        ]),
        0.01,
        "surface",
    )
    .unwrap();
    through(&scene.parts["shell"].mesh, Vec2::new(0.7, 0.6), 2);
}

#[test]
fn invalid_apertures_fail_early() {
    for cut in [
        json!({"size":[0.2,0.2],"center":[0.5,0.5],"mirror":true}),
        json!({"size":[0.2,0.2],"center":[0.5,0.5],"radius":0.3}),
        json!({"size":[0.2,0.2],"center":[0.5,0.5],"depth":0.1}),
        json!({"size":[0.2,0.2],"center":[0.05,0.5]}),
    ] {
        let err = trimmed(json!([cut]), 0.1, "surface").err().unwrap();
        assert!(err.contains("opening"), "{err}");
    }
}

#[test]
fn rolled_rim_has_circular_cross_sections_on_both_faces() {
    let square = |r| json!([{"center":[0.5,0.5],"size":[0.4,0.4],"lip_radius":r}]);
    for back in [-0.02_f32, 0.02] {
        let scene = trimmed(square(0.004), back, "atlas").unwrap();
        let m = &scene.parts["shell"].mesh;
        through(m, Vec2::splat(0.5), 1);
        let mut arcs = [0, 0];
        for p in &m.points {
            if p.x > 0.3 && p.x < 0.31 && p.y > 0.3 && p.y < 0.31 {
                let v = p.z * back.signum();
                let side = usize::from(v > 0.01);
                let center = if side == 0 { 0.004 } else { 0.016 };
                let distance = (p.x - 0.3).hypot(v - center);
                assert!((distance - 0.004).abs() < 1e-6);
                arcs[side] += 1;
            }
        }
        assert!(arcs.iter().all(|n| *n >= 4));
        for &[a, b, c] in &m.lightmap {
            assert_ne!((b - a).perp_dot(c - a), 0.);
        }
    }
    for (r, depth) in [(-0.002, 0.02), (0.01, 0.02), (0.21, 0.5)] {
        let err = trimmed(square(r), depth, "wrap").err().unwrap();
        assert!(err.contains("lip_radius"), "{err}");
    }
}

#[test]
fn zero_lip_radius_preserves_the_original_cut() {
    let base = json!([{"center":[0.3,0.5],"size":[0.2,0.4],"radius":0.04,"mirror":true}]);
    let scene = trimmed(base.clone(), 0.012, "surface").unwrap();
    let mut cut = base;
    cut[0]["lip_radius"] = json!(0.0);
    let unchanged = trimmed(cut.clone(), 0.012, "surface").unwrap();
    let a = &scene.parts["shell"].mesh;
    let b = &unchanged.parts["shell"].mesh;
    assert_eq!(a.points, b.points);
    assert_eq!(a.triangles, b.triangles);
    assert_eq!(a.uv, b.uv);
    cut[0]["lip_radius"] = json!(0.003);
    let rounded = trimmed(cut, 0.012, "surface").unwrap();
    let b = &rounded.parts["shell"].mesh;
    assert!(b.triangles.len() > a.triangles.len());
    through(b, Vec2::new(0.3, 0.5), 2);
    through(b, Vec2::new(0.7, 0.5), 2);
}
