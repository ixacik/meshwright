use meshwright::{compile, parse};
use serde_json::json;

const FOLD: &str = include_str!("../examples/fold.mesh");

#[test]
fn turned_sheet_carries_tangent_and_releases_into_a_flat_side() {
    for lod in 0..=2 {
        let scene = compile(&parse(FOLD).unwrap(), lod).unwrap();
        let seam = &scene.seams()[0];
        let check = &seam["continuity_check"];
        assert_eq!(check["passed"], true);
        assert_eq!(check["enforced"], true);
        assert!(check["max_tangent_angle_deg"].as_f64().unwrap() < 0.01);
        assert!(seam["max_gap_mm"].as_f64().unwrap() < 0.001);
        let point = scene.anchor("side.surface(0.5,0.5)").unwrap().p;
        assert!(point.abs_diff_eq(glam::vec3(0.305, -0.04, 0.), 1e-6));
        let turn = scene.anchor("deck.surface(1,0.5)").unwrap().p;
        assert!(turn.abs_diff_eq(glam::vec3(0.3, 0.06, 0.), 1e-6));
    }
}

#[test]
fn metric_flow_has_one_definition_in_json_and_mesh() {
    let source = json!({"name":"Fold","materials":{"paint":{"color":"#88AABB","roughness":0.25}},
    "parts":[{"id":"deck","material":"paint","form":{"patch":{
        "rows":[[[0,0.12,0.1],[0.3,0.12,0.1]],[[0,0.12,-0.1],[0.3,0.12,-0.1]]],
        "back":[0,-0.003,0],"resolution":[96,24],
        "features":[{"turn_edge":{"edge":"right","toward":[0,-1,0],"width":0.06,"setback":0.06}}]
    }}},{"id":"side","material":"paint","form":{"patch":{
        "rows":[[[0.3,0.06,0.1],[0.31,-0.14,0.1]],[[0.3,0.06,-0.1],[0.31,-0.14,-0.1]]],
        "back":[-0.003,0,0],"resolution":[96,24],
        "joins":[{"edge":"left","target":"deck.right","continuity":"G1","width":0.03}]
    }}}]});
    let a = compile(&parse(&source.to_string()).unwrap(), 0).unwrap();
    let b = compile(&parse(FOLD).unwrap(), 0).unwrap();
    assert_eq!(a.seams(), b.seams());
    for name in ["deck", "side"] {
        let x = &a.parts[name].mesh.points;
        let y = &b.parts[name].mesh.points;
        assert_eq!(x.len(), y.len());
        assert!(x.iter().zip(y).all(|(p, q)| p.abs_diff_eq(*q, 1e-6)));
    }
}

#[test]
fn invalid_flow_cannot_degrade_to_a_coincident_crease() {
    for s in [
        ".flow(\"left\",deck.right,0)",
        ".join(\"left\",deck.right,\"G0\",width=30mm)",
        ".join(\"left\",deck.right,\"G1\",width=30mm,gap=2mm)",
    ] {
        let model = FOLD.replace(".flow(\"left\",deck.right,30mm)", s);
        assert!(
            compile(&parse(&model).unwrap(), 0)
                .err()
                .unwrap()
                .contains("flow needs")
        );
    }
}
