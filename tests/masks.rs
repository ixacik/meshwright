use glam::Vec2;
use meshwright::{Compiler, compile, export, masks, parse, parse_file};
use serde_json::{Value, json};
use std::fs;

const SWATCH: &str = r##"asset Test:
    base = material("#000000",0.3,size=[200mm,100mm],density=500,padding=3)
        .mask("strip",path=[[0.1,0.5],[0.9,0.5]],width=8mm,color="#227788",height=1mm,
              roughness=0.1,metallic=0.81,ao=0.6,emissive="#c8fafe")
    body = box(1,1,1).material(base).uv("wrap")
"##;

#[test]
fn shared_mask_bakes_registered_maps_with_json_parity_and_no_geometry() {
    let asset = parse(SWATCH).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let mesh = &scene.parts["body"].mesh;
    let bare =
        parse("asset Test:\n  base = material()\n  body = box(1,1,1).material(base).uv(\"wrap\")")
            .unwrap();
    let bare_mesh = compile(&bare, 0).unwrap().parts["body"].mesh.clone();
    assert_eq!(mesh.points, bare_mesh.points);
    assert_eq!(mesh.triangles, bare_mesh.triangles);
    for uv in mesh.uv.iter().flatten() {
        assert!((3. / 106. - 1e-5..=103. / 106. + 1e-5).contains(&uv.x));
        assert!((3. / 56. - 1e-5..=53. / 56. + 1e-5).contains(&uv.y));
    }
    let bytes = export::glb(&asset, &scene).unwrap();
    let json = json!({
        "name":"Test","materials":{"base":{"color":"#000000","roughness":0.3,
         "size":[0.2,0.1],"density":500,"padding":3,"masks":[{"id":"strip",
         "path":[[0.1,0.5],[0.9,0.5]],"width":0.008,"color":"#227788","height":0.001,
         "roughness":0.1,"metallic":0.81,"ao":0.6,"emissive":"#c8fafe"}]}},
        "parts":[{"id":"body","source":"input:5","form":{"box":{"width":1,"height":1,"depth":1}},
        "material":"base","uv":{"mapping":"wrap"}}]
    });
    let other = parse(&json.to_string()).unwrap();
    assert!(bytes == export::glb(&other, &compile(&other, 0).unwrap()).unwrap());
    let dir = std::env::temp_dir().join(format!("mw-maps-{}", std::process::id()));
    export::write_textures(&asset, &scene, &dir).unwrap();
    let read = |name| {
        let data = fs::read(dir.join(format!("base_{name}.png"))).unwrap();
        assert!(bytes.windows(data.len()).any(|s| s == data));
        let mut reader = png::Decoder::new(&data[..]).read_info().unwrap();
        let mut v = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut v).unwrap();
        assert_eq!((frame.width, frame.height), (106, 56));
        v
    };
    let mid = 4 * (28 * 106 + 53);
    for (name, expected) in [
        ("basecolor", [34, 119, 136]),
        ("emissive", [200, 250, 254]),
        ("orm", [153, 26, 207]),
    ] {
        let bytes = read(name);
        assert!(
            bytes[mid..mid + 3]
                .iter()
                .zip(expected)
                .all(|(&x, y)| x.abs_diff(y) <= 1)
        );
    }
    let normal = read("normal");
    let channel = |row: usize| normal[4 * (row * 106 + 53) + 1];
    assert!(channel(26) < 110 && channel(29) > 145);
    fs::remove_dir_all(dir).unwrap();
    let hits = masks::pick(&asset.materials["base"], Vec2::splat(0.5)).unwrap();
    assert_eq!(hits[0]["id"], "strip");
    assert_eq!(hits[0]["segment"], 0);
    assert_eq!(
        masks::pick(&asset.materials["base"], Vec2::splat(0.2)).unwrap(),
        json!([])
    );
}

#[test]
fn image_gradient_polygon_rect_and_mirrored_repeat_obey_layer_order() {
    let dir = std::env::temp_dir().join(format!("mw-mask-image-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("m.mesh");
    fs::write(
        dir.join("alpha.png"),
        export::png(1, 1, &[128, 0, 0]).unwrap(),
    )
    .unwrap();
    fs::write(
        &file,
        r##"asset Test:
    m = material(resolution=64,padding=0)
        .mask("fade",gradient=[[0,0],[1,0]],roughness=0.5)
        .mask("inlay",polygon=[[0,0],[0.5,0],[0.5,1],[0,1]],ao=0.6,repeat=[2,1],mirror=true)
        .mask("square",rect=[[0.4,0.4],[0.6,0.6]],height=0.2mm,blend="add")
        .mask("image",image="alpha.png",color="#EEEEEE",blend="multiply")
    body = box(1,1,1).material(m).uv("wrap")
"##,
    )
    .unwrap();
    let asset = parse_file(&file).unwrap();
    compile(&asset, 0).unwrap();
    let pick = |u| masks::pick(&asset.materials["m"], Vec2::new(u, 0.5)).unwrap();
    for u in [0.125, 0.875] {
        let hits = pick(u);
        assert_eq!(hits[0]["weight"], u);
        assert_eq!(hits[1]["id"], "inlay");
        assert_eq!(hits[2]["id"], "image");
        assert!((hits[2]["weight"].as_f64().unwrap() - 128. / 255.).abs() < 1e-6);
    }
    assert_eq!(pick(0.5)[1]["id"], "square");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn bad_mask_and_lod_references_get_local_errors() {
    for (args, message) in [
        ("circle=[0.1,0.2]", "radius"),
        ("path=[[0,0],[1,1]]", "width"),
        ("gradient=[[0,0],[0,0]]", "distinct"),
        ("rect=[[0,0],[1,1]],repeat=[0,1]", "repeat"),
        ("rect=[[0,0],[1,1]],circle=[0,0]", "choose one"),
        ("circle=[0,0],radius=1,color=\"invalid\"", "RRGGBB"),
    ] {
        let s = format!(
            "asset Test:\n  mat = material().mask(\"motif\",{args},roughness=0.1)\n  a = box(1,1,1).material(mat)"
        );
        let err = compile(&parse(&s).unwrap(), 0).err().unwrap();
        assert!(
            err.contains("motif") && err.contains("mat") && err.contains(message),
            "{err}"
        );
    }
    for line in ["lod_material(missing)", "lod_material(base,from_lod=0)"] {
        let asset = parse(&format!("{}.{}", SWATCH.trim(), line)).unwrap();
        assert!(compile(&asset, 0).err().unwrap().contains("lod_material"));
    }
}

#[test]
fn fuel_door_rebuilds_after_radius_and_crown_edits_and_bakes_at_distance() {
    let source = include_str!("../examples/fuel_door.mesh");
    for (radius, crown) in [(72, 13), (83, 21)] {
        let asset = parse(
            &source
                .replace("72mm", &format!("{radius}mm"))
                .replace("13mm", &format!("{crown}mm")),
        )
        .unwrap();
        let compiler = Compiler::new(&asset).unwrap();
        for lod in 0..=2 {
            let scene = compiler.lod(lod).unwrap();
            let cut = &scene.parts["cut"];
            let printed = &scene.parts["printed"];
            assert_eq!(cut.material, if lod == 0 { "enamel" } else { "baked" });
            // Both skins have the same maximum height on the horizontal midline.
            let z = crown as f32 / 1000.;
            for part in [cut, printed] {
                assert!((part.bounds()[1].z - z).abs() < 1e-6);
            }
            let at = |x: f32| scene.anchor(&format!("cut.surface({x},0.5)")).unwrap().p.z;
            let depth = z - at(0.5 + radius as f32 / 240.);
            if lod == 0 {
                assert!(depth > 0.0007, "{depth}");
            } else {
                assert!(depth.abs() < 1e-6);
            }
            assert!(printed.mesh.triangles.len() < cut.mesh.triangles.len());
            let bytes = export::glb(&asset, &scene).unwrap();
            let end = 20 + u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
            let doc: Value = serde_json::from_slice(&bytes[20..end]).unwrap();
            assert_eq!(
                doc["materials"].as_array().unwrap().len(),
                if lod == 0 { 2 } else { 1 }
            );
        }
    }
}
