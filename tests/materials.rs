use meshwright::{compile, export, parse, parse_file};
use serde_json::{Value, json};

fn material(text: &str) -> Value {
    let a = parse(text).unwrap();
    let scene = compile(&a, 0).unwrap();
    let bytes = export::glb(&a, &scene).unwrap();
    let end = 20 + u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&bytes[20..end]).unwrap();
    doc["materials"][0].clone()
}

#[test]
fn material_library_exports_independent_coat_and_registered_channels() {
    let asset = parse_file("examples/materials.mesh").unwrap();
    assert_eq!(asset.parts.len(), asset.materials.len());
    let scene = compile(&asset, 0).unwrap();
    let dir = std::env::temp_dir().join(format!("mw-autolib-{}", std::process::id()));
    export::write_textures(&asset, &scene, &dir).unwrap();
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(dir.join("materials.json")).unwrap()).unwrap();
    for name in [
        "tyre_tread",
        "red_automotive_weave",
        "black_alcantara",
        "grained_plastic",
        "fluted_lens",
    ] {
        let t = &manifest[name];
        assert!(t["basecolor"].is_string() && t["normal"].is_string() && t["orm"].is_string());
    }
    assert!(
        manifest["windscreen"]["provenance"]["channel_defaults"]
            .as_array()
            .unwrap()
            .contains(&json!("geometry normals"))
    );
    assert_eq!(
        meshwright::diagnostics::costs(&scene)["materials"]["gloss_solid_red"]["texture_bytes"],
        4 * 512 * 512 * 4
    );
    let m = &manifest["gloss_solid_red"];
    assert_eq!(
        m["provenance"]["channels"]["clearcoat_normal"]["pixels"],
        json!([512, 512])
    );
    assert_ne!(
        std::fs::read(dir.join(m["clearcoat_normal"].as_str().unwrap())).unwrap(),
        std::fs::read(dir.join(m["normal"].as_str().unwrap())).unwrap()
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn shared_frontends_export_matching_optical_layers_and_provenance() {
    let mesh = r##"asset Paint:
    paint = material("#CD2104",0.26,finish="paint",clearcoat=1,clearcoat_roughness=0.15,
        orange_peel=0.6,clearcoat_normal_scale=0.4,anisotropy=0.4,anisotropy_rotation=90deg,
        sheen_color="#BBBB22",sheen_roughness=0.65,tile=[100mm,50mm],orientation=30deg,
        source="local",author="studio",license="project",version="3",resolution=128)
    body = box(1,1,1).material(paint)
"##;
    let json = json!({"name":"Paint","materials":{"paint":{
        "color":"#CD2104","roughness":0.26,"finish":"paint","clearcoat":1,"clearcoat_roughness":0.15,
        "orange_peel":0.6,"clearcoat_normal_scale":0.4,"anisotropy":0.4,"anisotropy_rotation":90,
        "sheen_color":"#BBBB22","sheen_roughness":0.65,"tile":[0.1,0.05],"orientation":30,
        "source":"local","author":"studio","license":"project","version":"3","resolution":128}},
        "parts":[{"id":"body","material":"paint","form":{"box":{"width":1,"height":1,"depth":1}}}]});
    let mat = material(mesh);
    assert_eq!(mat, material(&json.to_string()));
    assert_eq!(mat["extras"]["meshwright"]["license"], "project");
    let ext = &mat["extensions"];
    let coat = &ext["KHR_materials_clearcoat"]["clearcoatNormalTexture"];
    assert!(coat["index"].is_number() && coat["index"] != mat["normalTexture"]["index"]);
    assert!(
        (ext["KHR_materials_anisotropy"]["anisotropyRotation"]
            .as_f64()
            .unwrap()
            - std::f64::consts::FRAC_PI_2)
            .abs()
            < 1e-6
    );
    assert!(
        ext["KHR_materials_sheen"]["sheenColorFactor"][1]
            .as_f64()
            .unwrap()
            > 0.4
    );
}

#[test]
fn physical_repeat_is_applied_before_tangent_generation() {
    let a = parse(
        r#"asset Tile:
    m = material(tile=[0.1,0.05],orientation=90deg)
    raw = material()
    box_base = box(1,1,1).material(raw).uv("box").offset(4,0,0)
    wrap_base = box(1,1,1).material(raw).uv("wrap").offset(6,0,0)
    plate = box(1,1,1).material(m).uv("box")
    decal = box(1,1,1).material(m).uv("wrap").offset(2,0,0)
"#,
    )
    .unwrap();
    let s = compile(&a, 0).unwrap();
    for (name, reference, scale) in [
        ("plate", "box_base", glam::Vec2::new(10., 20.)),
        ("decal", "wrap_base", glam::Vec2::ONE),
    ] {
        let mesh = &s.parts[name].mesh;
        for (i, &uv) in mesh.uv.iter().enumerate() {
            for (p, q) in uv.into_iter().zip(s.parts[reference].mesh.uv[i]) {
                let expected = glam::Vec2::new(-q.y, q.x) * scale;
                assert!(p.distance(expected) < 1e-4);
            }
            let [a, b, c] = uv;
            let [x, y, z] = mesh.triangles[i].map(|j| mesh.points[j]);
            let axis = (y - x) * (c - a).y - (z - x) * (b - a).y;
            let t = mesh.tangents[i][0].truncate();
            assert!(t.dot(axis.normalize()).abs() > 0.999);
        }
    }
}

#[test]
fn material_failures_are_actionable() {
    for (settings, needle) in [
        ("tile=[0,1]", "tile"),
        ("anisotropy=1.1", "anisotropy"),
        ("orange_peel=1", "clearcoat"),
        (
            "clearcoat=1,orange_peel=1,clearcoat_normal_map=\"bad.png\"",
            "choose",
        ),
        ("sheen_color=\"invalid\"", "#RRGGBB"),
        (
            "clearcoat=1,clearcoat_normal_map=\"missing.png\"",
            "missing.png",
        ),
    ] {
        let a = parse(&format!(
            "asset Error:\n    paint = material({settings})\n    part = box(1,1,1).material(paint)"
        ))
        .unwrap();
        let err = compile(&a, 0).err().unwrap();
        assert!(err.contains("paint") && err.contains(needle), "{err}");
    }
}

#[test]
fn inserted_cover_uses_master_tile_coordinates() {
    let source = r#"asset Window:
    paint = material(tile=[100mm,50mm])
    host = panel([[[-1,-1,0],[1,-1,0]],[[-1,1,0],[1,1,0]]],[0,0,-0.01])
        .region("port",[[0.2,0.2],[0.8,0.2],[0.8,0.8],[0.2,0.8]],0.04,thickness=3mm,cover=paint,floor=paint)
        .material(paint)"#;
    let a = parse(source).unwrap();
    let scene = compile(&a, 0).unwrap();
    for name in ["host", "port_cover"] {
        let mesh = &scene.parts[name].mesh;
        let mut seen = false;
        for (&tri, &uv) in mesh.triangles.iter().zip(&mesh.uv) {
            let xyz = tri.map(|k| mesh.points[k]);
            if xyz.iter().all(|p| p.z.abs() < 1e-6) {
                for (p, q) in xyz.into_iter().zip(uv) {
                    let desired = (p.truncate() + glam::Vec2::ONE) * glam::Vec2::new(10., 20.);
                    assert!(
                        desired.distance(q) < 1e-4,
                        "{name} expected {desired} got {q}"
                    );
                }
                seen = true;
            }
        }
        assert!(seen);
    }
}
