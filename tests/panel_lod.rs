use meshwright::{compile, export, parse};
use serde_json::json;

fn rows() -> serde_json::Value {
    let rows: Vec<_> = (0..=34)
        .map(|j| {
            (0..=34)
                .map(|i| {
                    let x = i as f32 / 34.;
                    let y = j as f32 / 34.;
                    [x, y, 0.12 * x * (1. - x) + 0.04 * y * (1. - y)]
                })
                .collect::<Vec<_>>()
        })
        .collect();
    json!(rows)
}

#[test]
fn post_trim_panel_retains_outline_and_bounds_source_error() {
    let source = format!(
        r#"asset Grid:
    enamel = material()
    body = panel({},[0,0,-0.01],lod_error=[0,0.2mm,8mm],max_angle=20deg)
        .region("port",[[0.33,0.33],[0.65,0.33],[0.65,0.65],[0.33,0.65]],depth=32mm,lip=2mm,rim=enamel,wall=enamel)
        .material(enamel)"#,
        rows()
    );
    let asset = parse(&source).unwrap();
    let original = compile(&asset, 0).unwrap();
    let mut budget = original.triangles;
    for (lod, tol) in [(1, 0.0002), (2, 0.008)] {
        let scene = compile(&asset, lod).unwrap();
        assert!(
            scene.triangles < budget,
            "lod={lod} {} / {}",
            scene.triangles,
            budget
        );
        budget = scene.triangles;
        export::glb(&asset, &scene).unwrap();
        assert_eq!(
            original.parts["port_rim"].mesh.points,
            scene.parts["port_rim"].mesh.points
        );
        let mesh = &scene.parts["body"].mesh;
        for &p in &original.parts["body"].mesh.points {
            if p.x == 0. || p.x == 1. || p.y == 0. || p.y == 1. {
                assert!(mesh.points.contains(&p));
            }
        }
        for u in 0..=34 {
            for v in 0..=34 {
                let key = format!("body.surface({},{})", u as f32 / 34., v as f32 / 34.);
                let a = original.anchor(&key);
                let b = scene.anchor(&key);
                assert_eq!(a.is_ok(), b.is_ok());
                if let Ok(pos) = a {
                    let err = pos.p.distance(b.unwrap().p);
                    assert!(err <= tol + 1e-6, "{key} error {err}");
                }
            }
        }
    }
}

#[test]
fn max_angle_protects_highlights_and_modes_are_exclusive() {
    let make = |angle: f32| {
        json!({"name":"Guard","materials":{"enamel":{"color":"#eeeeee","roughness":0.2}},"parts":[
          {"id":"body","material":"enamel","form":{"panel":{"rows":rows(),"back":[0,0,-0.01],"lod_error":[0,0.001,0.02],"max_angle":angle}}}
        ]})
    };
    let scene = |value: &serde_json::Value| compile(&parse(&value.to_string()).unwrap(), 2);
    let initial = make(20.);
    let coarse = scene(&initial).unwrap();
    let strict = scene(&make(0.1)).unwrap();
    assert!(coarse.triangles < strict.triangles / 2);
    // Smooth faces retain original normals at surviving vertices, despite
    // reduced interior valence and the fan topology around block centers.
    let normals = |scene: &meshwright::Scene| {
        let mesh = &scene.parts["body"].mesh;
        let mut table = std::collections::BTreeMap::new();
        for (tri, normals) in mesh.triangles.iter().zip(&mesh.normals) {
            for (&id, &n) in tri.iter().zip(normals) {
                if n.z > 0.8 {
                    table.insert(mesh.points[id].to_array().map(f32::to_bits), n);
                }
            }
        }
        table
    };
    let full = normals(&strict);
    for (p, n) in normals(&coarse) {
        assert!(n.distance(full[&p]) < 0.00001);
    }
    let src = format!(
        "asset Guard:\n    enamel = material()\n    body = panel({},[0,0,-0.01],lod_error=[0,1mm,20mm],max_angle=20deg).material(enamel)",
        rows()
    );
    let native = compile(&parse(&src).unwrap(), 2).unwrap();
    assert_eq!(
        native.parts["body"].mesh.triangles,
        coarse.parts["body"].mesh.triangles
    );
    let mut invalid = initial;
    invalid["parts"][0]["form"]["panel"]["tolerance"] = json!(0.001);
    assert!(scene(&invalid).is_err());
    assert!(scene(&make(90.)).is_err());
}

#[test]
fn panel_screen_budget_uses_camera_depth_and_retains_angle_limit() {
    let src = format!(
        "asset Screen:\n    enamel = material()\n    body = panel({},[0,0,-0.01],max_angle=20deg).screen(0.5,[0.1,1,6],1080,60deg).material(enamel)",
        rows()
    );
    let asset = parse(&src).unwrap();
    let mut count = usize::MAX;
    for lod in 0..=2 {
        let scene = compile(&asset, lod).unwrap();
        assert!(scene.triangles < count);
        count = scene.triangles;
    }
    let json = json!({"name":"Screen","materials":{"enamel":{"color":"#eeeeee","roughness":0.2}},"parts":[
      {"id":"body","material":"enamel","form":{"panel":{"rows":rows(),"back":[0,0,-0.01],"screen":{"error":0.5,"distances":[0.1,1,6],"height":1080,"fov":60},"max_angle":20}}}
    ]});
    let scene = compile(&parse(&json.to_string()).unwrap(), 2).unwrap();
    assert_eq!(count, scene.triangles);
}
