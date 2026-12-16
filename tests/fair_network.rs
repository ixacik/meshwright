use glam::Vec3;
use meshwright::{compile, diagnostics::inspect_seam, parse, spec::Form};
use serde_json::json;

const CORNER: &str = r#"asset Corner:
    paint = material()
    top = [[[0,1,1],[0.5,1,1],[1,1,1]],[[0,1,0.5],[0.5,1,0.5],[1,1,0.5]],[[0,1,0],[0.5,1,0],[1,1,0]]]
    face = [[[0,1,1],[0.5,1,1],[1,1,1]],[[0,0.5,1],[0.5,0.5,1],[1,0.5,1]],[[0,0,1],[0.5,0,1],[1,0,1]]]
    side = [[[1,1,1],[1,0.5,1],[1,0,1]],[[1,1,0.5],[1,0.5,0.5],[1,0,0.5]],[[1,1,0],[1,0.5,0],[1,0,0]]]
    result = fair_network([top,face,side],[[0,"front",1,"front"],[0,"right",2,"left"],[1,"right",2,"front"]],passes=1,strength=0.6)
    deck = panel(result[0],[0,-3mm,0]).material(paint)
    nose = panel(result[1],[0,0,-3mm]).material(paint)
    cheek = panel(result[2],[-3mm,0,0]).material(paint)
"#;

#[test]
fn three_incident_panels_share_one_unknown_and_keep_their_boundary() {
    for lod in 0..3 {
        let scene = compile(&parse(CORNER).unwrap(), lod).unwrap();
        for key in [
            "deck.surface(1,0)",
            "nose.surface(1,0)",
            "cheek.surface(0,0)",
        ] {
            let at = scene.anchor(key).unwrap().p;
            assert!(at.abs_diff_eq(Vec3::splat(0.9), 1e-6), "{key}: {at:?}");
        }
        let edge = scene.anchor("deck.surface(0,0)").unwrap().p;
        assert_eq!(edge, Vec3::new(0., 1., 1.));
        for (u, v) in [
            ("deck.front", "nose.front"),
            ("deck.right", "cheek.left"),
            ("nose.right", "cheek.front"),
        ] {
            assert_eq!(inspect_seam(&scene, u, v).unwrap()["max_gap_mm"], 0.);
        }
    }
}

#[test]
fn pin_propagates_through_sharing_and_mirror_constrains_only_x() {
    let model = CORNER.replace(
        "passes=1,strength=0.6",
        "passes=3,mirror=true,pins=[[2,0,0]],bending=0.8",
    );
    let asset = parse(&model).unwrap();
    let rows = |i: usize| match &asset.parts[i].form {
        Form::Panel { rows, .. } => rows,
        _ => panic!(),
    };
    assert_eq!(rows(0)[0][2], Vec3::ONE);
    assert_eq!(rows(1)[0][2], Vec3::ONE);
    assert_eq!(rows(2)[0][0], Vec3::ONE);
    assert_eq!(rows(0)[0][0].x, 0.);
    assert!(rows(0)[0][0].y < 1.);
    assert_eq!(rows(1)[0][0], rows(0)[0][0]);
    assert_eq!(rows(0)[2][1], Vec3::new(0.5, 1., 0.));
}

#[test]
fn rejects_bad_inputs_at_the_network() {
    for (from, to, reason) in [
        ("passes=1", "passes=257", "passes"),
        ("passes=1", "pins=[[4,0,0]]", "pin"),
        ("passes=1", "weights=[[]]", "weights"),
        ("1,\"right\"", "1,\"front\"", "already linked"),
        ("2,\"left\"", "3,\"left\"", "unknown grid"),
    ] {
        let e = parse(&CORNER.replace(from, to)).err().unwrap();
        assert!(e.contains(reason), "{e}");
    }
}

#[test]
fn json_sheet_and_native_network_return_same_samples() {
    let pts = json!([
        [[0, 0, 0], [0.5, 0, 0], [1, 0, 0]],
        [[0, 0, 1], [0.5, 0.2, 1], [1, 0, 1]],
        [[0, 0, 2], [0.5, 0, 2], [1, 0, 2]]
    ]);
    for kind in ["panel", "patch"] {
        let weights = json!([[[1, 1, 1], [1, 0.8, 1], [1, 1, 1]]]);
        let source = json!({"name":"A","materials":{"paint":{"color":"#AAAAAA","roughness":0.2}},"parts":[{
            "id":"skin","material":"paint","form":{(kind):{"back":[0,-0.01,0],"rows":{
                "fair_network":{"grids":[pts],"passes":3,"weights":weights},"sheet":0
            }}}
        }]});
        let native = format!(
            "asset A:\n    paint = material()\n    sheets = fair_network([{pts}],passes=3,weights={weights})\n    skin = {kind}(sheets[0],[0,-10mm,0]).material(paint)"
        );
        let a = compile(&parse(&source.to_string()).unwrap(), 0).unwrap();
        let b = compile(&parse(&native).unwrap(), 0).unwrap();
        assert_eq!(a.parts["skin"].mesh.points, b.parts["skin"].mesh.points);
        assert!(a.anchor("skin.surface(0.5,0.5)").unwrap().p.y < 0.1);
    }
}

#[test]
fn plain_and_trimmed_panels_exclude_shallow_wall_normals() {
    let source = r#"asset Panels:
    paint = material()
    a = panel([[[0,0,0],[1,0,0]],[[0,0,1],[1,0,1]]],[0,-0.01,-0.01])
        .region("slot",[[0.3,0.3],[0.7,0.3],[0.7,0.7],[0.3,0.7]],depth=0.1).material(paint)
    b = panel([[[0,0,1],[1,0,1]],[[0,0,2],[1,0,2]]],[0,-0.01,0.01]).material(paint)
"#;
    let scene = compile(&parse(source).unwrap(), 0).unwrap();
    let seam = inspect_seam(&scene, "a.rear", "b.front").unwrap();
    assert_eq!(seam["max_gap_mm"], 0.);
    assert!(
        seam["max_normal_angle_deg"].as_f64().unwrap() < 0.001,
        "{seam}"
    );
}

#[test]
fn variable_physical_reach_accepts_positive_tracks_only() {
    let fold = include_str!("../examples/fold.mesh");
    for i in 0..3 {
        let scene = compile(
            &parse(&fold.replace("30mm", "[32mm,70mm,35mm]")).unwrap(),
            i,
        )
        .unwrap();
        assert_eq!(scene.seams()[0]["continuity_check"]["passed"], true);
    }
    let bad = parse(&fold.replace("30mm", "[32mm,0,35mm]")).unwrap();
    assert!(compile(&bad, 0).err().unwrap().contains("flow needs"));
}

const ROLL: &str = r#"asset Roll:
    paint = material()
    stock = patch([[[0,0,0],[300mm,0,0]],[[0,0,120mm],[300mm,0,120mm]]],[0,-3mm,0],resolution=[120,32])
        .roll_edge("right",[0,-1,0],[40mm,60mm,50mm]).material(paint)
"#;

#[test]
fn circular_profile_keeps_local_radius_and_straight_land() {
    for lod in 0..3 {
        let scene = compile(&parse(ROLL).unwrap(), lod).unwrap();
        for (v, r) in [(0., 0.04), (0.5, 0.06), (1., 0.05)] {
            let end = scene.anchor(&format!("stock.surface(1,{v})")).unwrap().p;
            assert!(end.abs_diff_eq(Vec3::new(0.3, -r, 0.12 * v), 1e-6));
            let flat = scene.anchor(&format!("stock.surface(0.5,{v})")).unwrap().p;
            assert!(flat.abs_diff_eq(Vec3::new(0.15, 0., 0.12 * v), 1e-6));
            // 120/60/30 across. The last 1/30 of the panel always lands on a vertex.
            let p = scene
                .anchor(&format!("stock.surface(0.96666667,{v})"))
                .unwrap()
                .p;
            let center = Vec3::new(0.3 - r, -r, 0.12 * v);
            assert!((p.distance(center) - r).abs() < 1e-6, "{p:?} {r:?}");
        }
    }
}

#[test]
fn roll_reports_infeasible_radius_at_actual_section() {
    let source = ROLL.replace("60mm", "400mm");
    let e = compile(&parse(&source).unwrap(), 0).err().unwrap();
    assert!(e.contains("station") && e.contains("radius exceeds"), "{e}");
}

#[test]
fn align_mismatched_reversed_rails_keeps_pins_and_tangent_plane() {
    // Each side runs in a different direction, with 4 and 6 spans.
    let a = (0..=4)
        .map(|k| {
            vec![
                [0., 0., k as f64 / 4.],
                [0.5, 0., k as f64 / 4.],
                [1., 0., k as f64 / 4.],
            ]
        })
        .collect::<Vec<_>>();
    let b = (0..=6)
        .map(|k| {
            vec![
                [1., 0., 1. - k as f64 / 6.],
                [1.5, 0.3, 1. - k as f64 / 6.],
                [2., 0.6, 1. - k as f64 / 6.],
            ]
        })
        .collect::<Vec<_>>();
    let source = format!(
        r#"asset Fold:
    paint = material()
    pair = fair_network({},[[0,"right",1,"left",true]],passes=1,strength=0.25,align=true,tangency=0.45,pins=[[0,1,1]])
    a = panel(pair[0],[0,-1mm,0]).material(paint)
    b = panel(pair[1],[0,-1mm,0]).material(paint)
"#,
        json!([a, b])
    );
    let asset = parse(&source).unwrap();
    let rows = |i: usize| match &asset.parts[i].form {
        Form::Panel { rows, .. } => rows,
        _ => panic!(),
    };
    assert_eq!(rows(0).len(), 13);
    assert_eq!(rows(1).len(), 13);
    assert_eq!(rows(0)[3][1], Vec3::new(0.5, 0., 0.25));
    for (a, b) in rows(0).iter().zip(rows(1).iter().rev()) {
        assert_eq!(a[2], b[0]);
    }
    let center = rows(0)[6][2];
    let left = center - rows(0)[6][1];
    let right = rows(1)[6][1] - center;
    assert!(left.normalize().dot(right.normalize()) > 0.99999);
    assert!(left.length() < 0.3);
    compile(&asset, 0).unwrap();
    assert!(
        parse(&source.replace("align=true", "align=false"))
            .err()
            .unwrap()
            .contains("same stations")
    );
}
