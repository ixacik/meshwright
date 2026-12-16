use meshwright::{Compiler, compile, export, parse, render};
use serde_json::{Value, json};

const STACK: &str = r##"asset Stack:
    clear = material("#FFFFFF",0.09,transmission=1,ior=1.48,thickness=3mm,
                     tint="#BBEDFF",attenuation_distance=25mm)
    sheet = material("#FFFFFF",0.12,transmission=1)
    lamp = material("#020202",0.35,emissive="#FF1200")
    paint = material("#14151A",0.35,0.4,clearcoat=0.85,clearcoat_roughness=0.15)
    a = box(1,1,3mm).material(clear).offset(z=40mm)
    b = box(0.9,0.9,1mm).material(sheet).offset(y=0.05,z=25mm)
    c = box(0.6,0.6,5mm).material(lamp).offset(y=0.2)
    d = box(1,1,5mm).material(paint).offset(z=-10mm)
"##;

fn glb(bytes: &[u8]) -> Value {
    let len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[20..20 + len]).unwrap()
}

fn center(source: &str, mode: &str) -> [u8; 3] {
    let a = parse(source).unwrap();
    let scene = compile(&a, 0).unwrap();
    let png = render::render(&a, &scene, 64, 0., 0., mode).unwrap();
    let mut image = png::Decoder::new(png.as_slice()).read_info().unwrap();
    let mut pixels = vec![0; image.output_buffer_size()];
    image.next_frame(&mut pixels).unwrap();
    let i = (32 * 64 + 32) * 3;
    pixels[i..i + 3].try_into().unwrap()
}

#[test]
fn emission_survives_two_covers_and_can_be_switched_off() {
    let on = center(STACK, "beauty");
    let off = center(STACK, "beauty-off");
    assert!(on[0] > 170 && on[1] < 100 && off[0] < 100, "{on:?} {off:?}");
    let reversed = STACK
        .replace("    a =", "    z =")
        .replace("    b =", "    y =");
    assert_eq!(on, center(&reversed, "beauty"));
    let fallback = center(STACK, "beauty-opaque");
    assert!(fallback[1] > 120, "{fallback:?}");
    let tinted = STACK.replace("#BBEDFF", "#0011FF");
    assert!(center(&tinted, "beauty")[0] < 100);
    let hidden = STACK.replace("z=-10mm", "z=15mm");
    assert_eq!(center(&hidden, "beauty"), center(&hidden, "beauty-off"));
    let a = parse(STACK).unwrap();
    let s = compile(&a, 0).unwrap();
    let hit = render::pick(&a, &s, [32, 32], 64, 0., 0.).unwrap();
    assert_eq!(hit["id"], "a");
}

#[test]
fn exporter_keeps_core_fallback_and_matches_material_manifest() {
    let asset = parse(STACK).unwrap();
    let compiler = Compiler::new(&asset).unwrap();
    let dir = std::env::temp_dir().join(format!("mw-optics-{}", std::process::id()));
    for lod in 0..=2 {
        let scene = compiler.lod(lod).unwrap();
        let data = export::glb(&asset, &scene).unwrap();
        let doc = glb(&data);
        assert!(doc["extensionsRequired"].is_null());
        assert_eq!(
            doc["extensionsUsed"],
            json!([
                "KHR_materials_clearcoat",
                "KHR_materials_ior",
                "KHR_materials_transmission",
                "KHR_materials_volume"
            ])
        );
        let mats = doc["materials"].as_array().unwrap();
        let mat = |id: &str| mats.iter().find(|m| m["name"] == id).unwrap();
        assert!(mat("clear")["alphaMode"].is_null());
        assert_eq!(
            mat("clear")["pbrMetallicRoughness"]["baseColorFactor"],
            json!([1., 1., 1., 1.])
        );
        let ext = &mat("clear")["extensions"];
        assert_eq!(ext["KHR_materials_transmission"]["transmissionFactor"], 1.);
        assert!((ext["KHR_materials_ior"]["ior"].as_f64().unwrap() - 1.48).abs() < 1e-6);
        let volume = &ext["KHR_materials_volume"];
        assert!((volume["thicknessFactor"].as_f64().unwrap() - 0.003).abs() < 1e-7);
        assert!((volume["attenuationDistance"].as_f64().unwrap() - 0.025).abs() < 1e-7);
        assert!((volume["attenuationColor"][0].as_f64().unwrap() - 0.49693).abs() < 1e-4);
        assert!(mat("sheet")["extensions"]["KHR_materials_volume"].is_null());
        assert!(mat("lamp")["extensions"].is_null());
        let coat = &mat("paint")["extensions"]["KHR_materials_clearcoat"];
        assert!((coat["clearcoatFactor"].as_f64().unwrap() - 0.85).abs() < 1e-6);
        assert!((coat["clearcoatRoughnessFactor"].as_f64().unwrap() - 0.15).abs() < 1e-6);
        export::write_textures(&asset, &scene, &dir).unwrap();
        let manifest: Value =
            serde_json::from_slice(&std::fs::read(dir.join("materials.json")).unwrap()).unwrap();
        for m in mats {
            assert_eq!(
                manifest[m["name"].as_str().unwrap()]["extensions"],
                m["extensions"]
            );
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn json_and_language_have_identical_optical_outputs() {
    let source = r##"asset Disc:
    glass = material("#99AAFF",0.2, transmission=0.8, ior=1.6, clearcoat=0.4,
                     clearcoat_roughness=0.2, thickness=3mm, tint="#AABBCC", attenuation_distance=1)
    cover = box(1,1,0.003).material(glass)
"##;
    let json = json!({"name":"Disc","materials":{"glass":{"color":"#99AAFF","roughness":0.2,
        "transmission":0.8,"ior":1.6,"clearcoat":0.4,"clearcoat_roughness":0.2,
        "thickness":0.003,"tint":"#AABBCC","attenuation_distance":1}},
        "parts":[{"id":"cover","material":"glass","form":{"box":{"width":1,"height":1,"depth":0.003}}}]});
    let materials = |text| {
        let asset = parse(text).unwrap();
        let scene = compile(&asset, 0).unwrap();
        glb(&export::glb(&asset, &scene).unwrap())["materials"].clone()
    };
    assert_eq!(materials(source), materials(&json.to_string()));
    assert_eq!(
        center(source, "beauty"),
        center(&json.to_string(), "beauty")
    );
}

#[test]
fn optical_errors_name_the_material_and_setting() {
    for (field, needle) in [
        ("transmission=1.1", "transmission"),
        ("transmission=1,metallic=0.1", "metallic"),
        ("ior=0.9", "ior"),
        ("thickness=1mm", "transmission"),
        ("transmission=1,thickness=-1mm", "thickness"),
        ("transmission=1,tint=\"#555555\"", "thickness"),
        ("transmission=1,thickness=1mm,tint=\"blue\"", "#RRGGBB"),
        (
            "transmission=1,thickness=1mm,attenuation_distance=0",
            "attenuation_distance",
        ),
        ("clearcoat_roughness=2", "clearcoat_roughness"),
    ] {
        let a = parse(&format!(
            "asset Error:\n    lens = material({field})\n    cover = box(1,1,1).material(lens)"
        ))
        .unwrap();
        let err = compile(&a, 0).err().unwrap();
        assert!(err.contains("lens") && err.contains(needle), "{err}");
    }
}

// Follow actual GLB node, primitive, accessor and texture links. Searching for
// a PNG byte sequence alone would pass if a mask were on the wrong surface.
#[test]
fn corner_glb_retains_lens_and_textured_interior_at_every_lod() {
    let a = meshwright::parse_file("examples/corner.mesh").unwrap();
    let region = a
        .parts
        .iter()
        .flat_map(|p| &p.regions)
        .find(|r| r.cover.is_some() && r.floor.is_some())
        .unwrap();
    let compiler = Compiler::new(&a).unwrap();
    let num = |v: &Value| v.as_u64().unwrap() as usize;
    for lod in 0..=2 {
        let scene = compiler.lod(lod).unwrap();
        let data = export::glb(&a, &scene).unwrap();
        let doc = glb(&data);
        let start = 28 + u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
        let view = |i: &Value| {
            let v = &doc["bufferViews"][num(i)];
            let off = start + num(&v["byteOffset"]);
            &data[off..off + num(&v["byteLength"])]
        };
        let accessor = |i: &Value| view(&doc["accessors"][num(i)]["bufferView"]);
        for suffix in ["cover", "floor"] {
            let id = format!("{}_{suffix}", region.name);
            let instance = &scene.parts[&id];
            let node = doc["nodes"]
                .as_array()
                .unwrap()
                .iter()
                .find(|n| n["name"] == id)
                .unwrap();
            let prim = &doc["meshes"][num(&node["mesh"])]["primitives"][0];
            let mat = &doc["materials"][num(&prim["material"])];
            assert_eq!(mat["name"], instance.material);
            let indices = accessor(&prim["indices"]).as_chunks::<4>().0;
            let uv = accessor(&prim["attributes"]["TEXCOORD_0"])
                .as_chunks::<8>()
                .0;
            let points = accessor(&prim["attributes"]["POSITION"])
                .as_chunks::<12>()
                .0;
            assert_eq!(indices.len(), instance.mesh.triangles.len() * 3);
            for (i, &word) in indices.iter().enumerate() {
                let v = u32::from_le_bytes(word) as usize;
                let [u, w] = *uv[v].as_chunks::<4>().0.first_chunk::<2>().unwrap();
                assert_eq!(
                    [f32::from_le_bytes(u), f32::from_le_bytes(w)],
                    instance.mesh.uv[i / 3][i % 3].to_array()
                );
                let xyz = *points[v].as_chunks::<4>().0.first_chunk::<3>().unwrap();
                let k = instance.mesh.triangles[i / 3][i % 3];
                assert_eq!(
                    xyz.map(f32::from_le_bytes),
                    instance.mesh.points[k].to_array()
                );
            }
            if suffix == "cover" {
                let ext = &mat["extensions"];
                assert!(
                    ext["KHR_materials_transmission"]["transmissionFactor"]
                        .as_f64()
                        .unwrap()
                        > 0.
                );
                let optical = ext["KHR_materials_volume"]["thicknessFactor"]
                    .as_f64()
                    .unwrap() as f32;
                assert!((optical - region.thickness).abs() < 1e-6);
            } else {
                let image = |t: &Value| {
                    let tex = &doc["textures"][num(&t["index"])];
                    let img = &doc["images"][num(&tex["source"])];
                    assert_eq!(img["mimeType"], "image/png");
                    let mut reader = png::Decoder::new(view(&img["bufferView"]))
                        .read_info()
                        .unwrap();
                    let mut pixels = vec![0; reader.output_buffer_size()];
                    let frame = reader.next_frame(&mut pixels).unwrap();
                    assert_eq!(frame.color_type, png::ColorType::Rgba);
                    pixels
                };
                assert!(
                    mat["emissiveFactor"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|v| v.as_f64().unwrap() > 0.)
                );
                let pixels = image(&mat["emissiveTexture"]);
                let mut values = pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|p| *p[..3].iter().max().unwrap());
                assert!(values.clone().max().unwrap() > 128);
                assert!(values.any(|v| v < 64));
            }
        }
    }
}
