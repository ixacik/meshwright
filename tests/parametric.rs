use meshwright::{EvaluationCache, compile, parse, parse_cached, parse_for_pick};
use serde_json::json;

const FOLD: &str = r#"asset Fold:
    copper = material()
    depth = 14mm
    fn relief(x,y):
        t = [x,y]
        return depth*gauss(t,[0.25,0.5],[0.2,0.1])
    fn pleat(u,v,w):
        a = 360*u
        r = w
        r += relief(sin(a),v)
        r += 5mm*cos(4*a+v*60)
        return [r*cos(a), v, -r*sin(a)]
    robe = parametric(pleat,64,16,args=[1],lod_error=[6mm,30mm]).material(copper)
"#;

#[test]
fn periodic_loft_tracks_controls_and_preserves_watertight_lods() {
    let shadowed = FOLD.replace(
        "    copper",
        "    r = 100
    copper",
    );
    let (a, t) = parse_for_pick(&shadowed, None).unwrap();
    let mut previous = usize::MAX;
    for lod in 0..=2 {
        let scene = compile(&a, lod).unwrap();
        let m = &scene.parts["robe"].mesh;
        let mut edges = std::collections::BTreeMap::new();
        for [a, b, c] in &m.triangles {
            for (p, q) in [(a, b), (b, c), (c, a)] {
                *edges.entry((p.min(q), p.max(q))).or_insert(0) += 1;
            }
        }
        assert!(edges.values().all(|n| *n == 2));
        if lod == 0 {
            assert_eq!(m.points.len(), 64 * 17);
            let mut hit = json!({"id":"robe"});
            t.annotate(&scene, &mut hit);
            let map = &hit["design"]["authored"];
            assert_eq!(map["controls"][0]["name"], "depth", "{map}");
            assert_eq!(map["controls"].as_array().unwrap().len(), 1);
            assert_eq!(map["functions"][0]["lines"], json!([8, 13]));
        }
        assert!(
            m.points.len() < previous,
            "lod {lod}: {} vs {previous}",
            m.points.len()
        );
        previous = m.points.len();
    }
}

#[test]
fn fixed_and_json_lofts_agree_with_custom_knots() {
    let src = r#"asset Test:
    mat=material()
    fn p(a,h):
        a *= 90
        return [cos(a),h,-sin(a)]
    stem=parametric(p,[0,1,2,3,4],[-1,0,2],wrap="u",lod_error=[0,0.1,0.2]).material(mat)"#;
    let points = [[1, 0], [0, -1], [-1, 0], [0, 1]];
    let json = json!({
        "name":"Test","materials":{"mat":{"color":"#CCCCCC","roughness":0.55}},
        "parts":[{"id":"stem","material":"mat","form":{"profile_loft":{
            "smooth":false,"sections":[[-1,points],[0,points],[2,points]],"lod_error":[0,0.1,0.2]
        }}}]
    });
    let text = parse(src).unwrap();
    let json = parse(&json.to_string()).unwrap();
    for lod in 0..=2 {
        let a = compile(&text, lod).unwrap();
        let b = compile(&json, lod).unwrap();
        assert_eq!(a.parts["stem"].mesh.points, b.parts["stem"].mesh.points);
        assert_eq!(a.triangles, b.triangles);
        assert_eq!(
            a.parts["stem"].mesh.points.len(),
            if lod == 0 { 12 } else { 8 }
        );
    }
}

#[test]
fn adaptive_surface_refines_to_chord_limit_and_retains_caps() {
    let src = "asset Test:\n    mat=material()\n    fn p(u,v)=[sin(u*360),2*v,cos(u*360)]\n    base=parametric(p,4,1,tolerance=5mm).material(mat)";
    let scene = compile(&parse(src).unwrap(), 0).unwrap();
    let m = &scene.parts["base"].mesh;
    assert_eq!(m.points.len(), 64);
    for edge in m.points[..32].windows(2) {
        assert!(1. - ((edge[0] + edge[1]) * 0.5).length() <= 0.005);
    }
}

#[test]
fn reject_open_rings_wrong_rows_incomplete_functions_and_bad_samples() {
    for (old, new, reason) in [
        (
            "v, -r*sin(a)",
            "v+u, -r*sin(a)",
            "u endpoints must coincide",
        ),
        ("v, -r*sin(a)", "v+cos(a), -r*sin(a)", "Y must be constant"),
        (
            "return depth",
            "val = depth",
            "end the function with return",
        ),
        ("0.2,0.1", "0.2,0", "positive Gaussian widths"),
        ("r = w", "r += w", "line 9 (r)"),
        (
            "a = 360*u",
            "a = 360/(u-0.5)",
            "at (0.5, 0): in pleat: line 8",
        ),
        ("64,16", "257,16", "3..256 u"),
        ("64,16", "64,128", "2..128 v"),
    ] {
        let e = parse(&FOLD.replace(old, new)).err().unwrap();
        assert!(e.contains(reason), "{e}");
    }
    let a = parse(&FOLD.replace("6mm", "-6mm")).unwrap();
    assert!(
        compile(&a, 1)
            .err()
            .unwrap()
            .contains("nonnegative lengths")
    );
}

#[test]
fn cache_invalidates_edits_in_a_nested_local_and_global() {
    let path = std::env::temp_dir().join(format!("mw-parametric-{}.mesh", std::process::id()));
    let mut cache = EvaluationCache::default();
    for (i, s) in [
        FOLD.to_string(),
        FOLD.to_string(),
        FOLD.replace("t = [x,y]", "t = [x,y*2]"),
        FOLD.replace("14mm", "12mm"),
    ]
    .iter()
    .enumerate()
    {
        std::fs::write(&path, s).unwrap();
        let warm = parse_cached(&path, &mut Vec::new(), Some(&mut cache)).unwrap();
        assert!(warm == meshwright::parse_file(&path).unwrap());
        assert_eq!(cache.hits() > 0, i == 1);
    }
    std::fs::remove_file(path).unwrap();
}

#[test]
fn picks_recover_original_parameters_for_fixed_and_adaptive_wall_vertices() {
    for sampling in ["32,4", "4,1,tolerance=5mm"] {
        let src = format!(
            "asset Test:\n    mat=material()\n    fn p(u,v)=[sin(u*360),2*v,cos(u*360)]\n    base=parametric(p,{sampling},lod_error=[25mm,9cm]).material(mat).offset(y=3)"
        );
        let (asset, trace) = parse_for_pick(&src, None).unwrap();
        for lod in 0..=2 {
            let scene = compile(&asset, lod).unwrap();
            let part = &scene.parts["base"];
            let mut seam = false;
            for (i, t) in part.mesh.triangles.iter().enumerate() {
                let [a, b, c] = t.map(|j| part.mesh.points[j]);
                let position = part.frame.point((a + b + c) / 3.);
                let mut hit = json!({"id":"base","triangle":i,"position":position});
                trace.annotate(&scene, &mut hit);
                let info = &hit["design"]["parametric"];
                if a.y == b.y && b.y == c.y {
                    assert!(info.is_null());
                    continue;
                }
                assert_eq!(info["function"], "p");
                let uv: [f64; 2] = serde_json::from_value(info["interpolated"].clone()).unwrap();
                let corners: [[f64; 2]; 3] =
                    serde_json::from_value(info["vertices"].clone()).unwrap();
                for k in 0..2 {
                    let avg = corners.iter().map(|p| p[k]).sum::<f64>() / 3.;
                    assert!((uv[k] - avg).abs() < 1e-5);
                }
                for ([u, v], p) in corners.into_iter().zip([a, b, c]) {
                    let angle = u * std::f64::consts::TAU;
                    let actual =
                        glam::Vec3::new(angle.sin() as f32, (2. * v) as f32, angle.cos() as f32);
                    assert!(actual.distance(p) < 1e-6);
                    seam |= u == 1.;
                }
            }
            assert!(seam);
        }
    }
}

#[test]
fn guide_examples_compile_and_schedule_independently() {
    let code = include_str!("../docs/curves.md")
        .split_once("asset Pleats:")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0;
    let code = format!("asset Pleats:{code}");
    let serial = rayon::ThreadPoolBuilder::new()
        .num_threads(1)
        .build()
        .unwrap();
    let a = serial.install(|| parse(&code).unwrap());
    assert!(a == parse(&code).unwrap());
    let sampled = code.replace(
        "64,16,args=[1],lod_error=[6mm,30mm]",
        "16,8,tolerance=2mm,args=[1]",
    );
    let b = parse(&sampled).unwrap();
    for lod in 0..=2 {
        compile(&a, lod).unwrap();
        compile(&b, lod).unwrap();
    }
}

#[test]
fn straight_tapers_keep_support_rings_when_chord_error_alone_would_create_slivers() {
    let source = r#"asset Taper:
    alloy = material()
    fn tip(u,v):
        r = 1 - 0.96*v
        return [r*cos(360*u),6*v,r*sin(360*u)]
    finial = parametric(tip,64,32,lod_error=[1cm,2cm]).material(alloy)"#;
    let asset = parse(source).unwrap();
    let full = compile(&asset, 0).unwrap();
    for lod in 1..=2 {
        let scene = compile(&asset, lod).unwrap();
        assert!(scene.triangles < full.triangles);
        assert!(
            scene.parts["finial"]
                .mesh
                .points
                .iter()
                .any(|p| p.y > 0. && p.y < 6.)
        );
        assert!(
            scene.warnings.iter().all(|w| !w.starts_with("W301")),
            "{:?}",
            scene.warnings
        );
    }
}
