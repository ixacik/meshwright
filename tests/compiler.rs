use glam::Vec3;
use meshwright::{Scene, compile, export, parse, render};
use serde_json::{Value, json};

const TANK: &str = include_str!("../examples/tank.json");
const MOTOR: &str = include_str!("../examples/motor.json");

fn scene(parts: Value) -> Result<Scene, String> {
    let s =
        json!({"name":"test","materials":{"m":{"color":"#b9d1f3","roughness":0.4}},"parts":parts});
    compile(&parse(&s.to_string())?, 0)
}
fn cylinder(id: &str) -> Value {
    json!({"id":id,"material":"m","form":{"cylinder":{"radius":1,"height":2}}})
}
fn failure(result: Result<Scene, String>, code: &str) {
    match result {
        Ok(_) => panic!("expected {code}"),
        Err(e) => assert!(e.contains(code), "{e} missing {code}"),
    }
}

#[test]
fn benchmarks_are_one_contact_group_and_lose_triangles() {
    for source in [TANK, MOTOR] {
        let asset = parse(source).unwrap();
        let mut last = usize::MAX;
        for lod in 0..=2 {
            let s = compile(&asset, lod).unwrap();
            assert!(s.triangles < last);
            last = s.triangles;
            assert_eq!(s.groups.len(), 1);
            assert!(s.warnings.is_empty(), "{:?}", s.warnings);
            for check in s.checks {
                assert_eq!(check["metres"], 0.)
            }
            for p in s.parts.values() {
                assert!(
                    p.mesh
                        .normals
                        .iter()
                        .flatten()
                        .all(|n| (n.length() - 1.).abs() < 1e-4)
                );
                assert!(p.mesh.uv.iter().flatten().all(|v| v.is_finite()));
            }
        }
    }
}

#[test]
fn anchors_reflow_and_forward_references_work() {
    for r in [1., 2., 3.] {
        let mut body = cylinder("body");
        body["form"]["cylinder"]["radius"] = json!(r);
        let mut cap = cylinder("cap");
        cap["on"] = json!("body.side(-90,0.3)");
        let s = scene(json!([cap, body])).unwrap();
        let f = s.anchor("cap.top").unwrap();
        assert!(f.p.distance(Vec3::new(0., 0.6, r + 2.)) < 1e-4);
        assert!(f.normal().distance(Vec3::Z) < 1e-5);
    }
}
#[test]
fn bends_and_planar_fittings_survive_resolution_changes() {
    for n in [12, 16, 24, 32, 48, 64] {
        let mut motor = parse(MOTOR).unwrap();
        motor.segments = n;
        let s = compile(&motor, 0).unwrap();
        assert!(s.anchor("boot.top").unwrap().normal().distance(Vec3::Z) < 1e-4);
        assert!(s.anchor("conduit.end").unwrap().normal().distance(-Vec3::Z) < 1e-4);
        let mut tank = parse(TANK).unwrap();
        tank.segments = n;
        let s = compile(&tank, 0).unwrap();
        assert_eq!(s.parts["elbow"].route.len(), 5);
        assert!(s.parts["elbow"].route[2].x > 1.3);
    }
}
#[test]
fn detects_a_submillimetre_gap_without_declared_check() {
    let mut lid = cylinder("lid");
    lid["on"] = json!("base.top");
    lid["offset"] = json!([0, 0.0004, 0]);
    let s = scene(json!([cylinder("base"), lid])).unwrap();
    assert_eq!(s.groups.len(), 2);
    assert!(s.warnings[0].contains("W403"));
}
#[test]
fn errors_are_actionable() {
    let mut a = cylinder("a");
    let mut b = cylinder("b");
    a["on"] = json!("b.top");
    failure(scene(json!([a])), "E102");
    b["on"] = json!("a.top");
    failure(scene(json!([a, b])), "E103");
    failure(scene(json!([a, a])), "E003");
    let mut invalid = parse(TANK).unwrap();
    invalid.checks[0].distance = 0.0032;
    failure(compile(&invalid, 0), "3.200");
    let mut unknown = cylinder("u");
    unknown["form"]["cylinder"]["heigt"] = json!(1.0);
    failure(scene(json!([unknown])), "unknown field");
}
#[test]
fn rejects_broken_surfaces_and_short_bends() {
    for form in [
        json!({"revolve":{"profile":[[1,0],[0,1],[1,2]]}}),
        json!({"revolve":{"profile":[[1,1],[1,0]]}}),
        json!({"extrude":{"height":1,"polygon":[[0,0],[1,1],[0,1],[1,0]]}}),
        json!({"loft":{"sections":[[0,1,1,0.5],[1,1,1,0.4]]}}),
        json!({"sweep":{"radius":0.2,"bend":0.3,"path":[[0,0,0],[0,0.1,0],[1,0.1,0]]}}),
        json!({"ring":{"outer":1,"inner":1,"height":1}}),
    ] {
        failure(
            scene(json!([{"id":"bad","material":"m","form":form}])),
            "E200",
        )
    }
}
#[test]
fn swept_path_has_flat_caps_and_nonplanar_bends() {
    let s=scene(json!([{"id":"hose","material":"m","form":{"sweep":{"path":[[0,0,0],[1,0,0],[1,0,1],[1,1,1]],"radius":0.1,"bend":0.25}}}])).unwrap();
    assert_eq!(s.anchor("hose.end").unwrap().p, Vec3::ONE);
    assert!(s.anchor("hose.start").unwrap().normal().distance(-Vec3::X) < 1e-5);
}
#[test]
fn cpu_preview_is_reproducible() {
    let mut a = parse(TANK).unwrap();
    a.segments = 12;
    let s = compile(&a, 0).unwrap();
    let data = render::preview(&a, &s, 96, false).unwrap();
    assert_eq!(data, render::preview(&a, &s, 96, false).unwrap());
    assert_eq!(&data[1..4], b"PNG");
    assert!(data.len() > 1000)
}

fn u32_at(buf: &[u8], i: usize) -> usize {
    u32::from_le_bytes(buf[i..i + 4].try_into().unwrap()) as usize
}
#[test]
fn glb_layout_indices_textures_and_instancing() {
    let asset = parse(MOTOR).unwrap();
    let s = compile(&asset, 0).unwrap();
    let file = export::glb(&asset, &s).unwrap();
    assert_eq!(&file[..4], b"glTF");
    assert_eq!(u32_at(&file, 4), 2);
    assert_eq!(u32_at(&file, 8), file.len());
    let end = 20 + u32_at(&file, 12);
    let doc: Value = serde_json::from_slice(&file[20..end]).unwrap();
    let bin = &file[end + 8..];
    assert_eq!(u32_at(&file, end), bin.len());
    assert_eq!(&file[end + 4..end + 8], b"BIN\0");
    let num = |v: &Value| v.as_u64().unwrap() as usize;
    let view = |v: &Value| {
        let v = &doc["bufferViews"][num(v)];
        let offset = num(&v["byteOffset"]);
        assert_eq!(offset % 4, 0);
        &bin[offset..offset + num(&v["byteLength"])]
    };
    let acc = |id: &Value| &doc["accessors"][num(id)];
    let meshes = doc["meshes"].as_array().unwrap();
    assert!(meshes.len() < s.parts.len());
    for img in doc["images"].as_array().unwrap() {
        assert_eq!(&view(&img["bufferView"])[1..4], b"PNG")
    }
    let mut triangles = 0;
    for node in doc["nodes"].as_array().unwrap() {
        let p = &meshes[num(&node["mesh"])]["primitives"][0];
        let count = num(&acc(&p["attributes"]["POSITION"])["count"]);
        for (attr, stride) in [
            ("POSITION", 12),
            ("NORMAL", 12),
            ("TEXCOORD_0", 8),
            ("COLOR_0", 12),
        ] {
            let a = acc(&p["attributes"][attr]);
            assert_eq!(num(&a["count"]), count);
            assert_eq!(view(&a["bufferView"]).len(), count * stride);
        }
        let indices = acc(&p["indices"]);
        let bytes = view(&indices["bufferView"]);
        assert_eq!(num(&indices["count"]) * 4, bytes.len());
        triangles += bytes.len() / 12;
        for i in (0..bytes.len()).step_by(4) {
            assert!(u32_at(bytes, i) < count)
        }
    }
    assert_eq!(triangles, s.triangles);
}
