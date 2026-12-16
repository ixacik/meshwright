use meshwright::{compile, export, parse};
use serde_json::Value;

fn swatch(finish: &str, seed: u32) -> Vec<u8> {
    let asset = parse(&format!(
        r##"asset Finish:
    paint = material("#48505D", 0.3, 0.18, finish="{finish}", seed={seed}, resolution=128)
    swatch = box(1,0.12,1,0.01).material(paint).uv("box")
"##
    ))
    .unwrap();
    let scene = compile(&asset, 0).unwrap();
    export::glb(&asset, &scene).unwrap()
}

#[test]
fn generated_finishes_embed_repeatable_registered_maps() {
    for name in ["carbon_fiber", "metallic_flake"] {
        let bytes = swatch(name, 7);
        assert_eq!(bytes, swatch(name, 7));
        assert_ne!(bytes, swatch(name, 8));
        let end = 20 + u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let doc: Value = serde_json::from_slice(&bytes[20..end]).unwrap();
        let pixels = |tex: &Value| {
            let index = |v: &Value| v.as_u64().unwrap() as usize;
            let source = &doc["textures"][index(&tex["index"])]["source"];
            let view = &doc["bufferViews"][index(&doc["images"][index(source)]["bufferView"])];
            let begin = end + 8 + index(&view["byteOffset"]);
            let data = &bytes[begin..begin + index(&view["byteLength"])];
            let mut reader = png::Decoder::new(data).read_info().unwrap();
            let mut rgba = vec![0; reader.output_buffer_size()];
            let frame = reader.next_frame(&mut rgba).unwrap();
            assert_eq!((frame.width, frame.height), (128, 128));
            assert_eq!(frame.color_type, png::ColorType::Rgba);
            rgba
        };
        let mat = &doc["materials"][0];
        let pbr = &mat["pbrMetallicRoughness"];
        let albedo = pixels(&pbr["baseColorTexture"]);
        let normal = pixels(&mat["normalTexture"]);
        let orm = pixels(&pbr["metallicRoughnessTexture"]);
        assert_eq!(
            mat["occlusionTexture"]["index"],
            pbr["metallicRoughnessTexture"]["index"]
        );
        for (map, channel) in [
            (&albedo, 0),
            (&normal, 0),
            (&normal, 1),
            (&orm, 1),
            (&orm, 2),
        ] {
            let mut values = map.iter().skip(channel).step_by(4).copied();
            let spread = values.clone().max().unwrap() - values.by_ref().min().unwrap();
            assert!(spread > 3, "{name} channel {channel} is nearly constant");
        }
        for pixel in normal.as_chunks::<4>().0 {
            let length_sq: f32 = pixel[..3]
                .iter()
                .map(|&x| (x as f32 / 127.5 - 1.).powi(2))
                .sum();
            assert!((length_sq - 1.).abs() < 0.02 && pixel[2] > 127);
        }
    }
}

#[test]
fn metric_scratches_are_repeatable_and_target_the_exposed_layer() {
    let source = r##"asset Finish:
    steel = material("#48505D",0.3,1,tile=[80mm,60mm],scratches=[24,8mm,1mm,0.12mm],seed=17,resolution=128)
    plate = box(0.16,0.01,0.12).material(steel).uv("box")"##;
    let make = |text: &str| {
        let asset = parse(text)?;
        let scene = compile(&asset, 0)?;
        export::glb(&asset, &scene)
    };
    let a = make(source).unwrap();
    let b = make(&source.replace("seed=17", "seed=19")).unwrap();
    assert!(a == make(source).unwrap());
    assert!(a != b);
    let material = |bytes: &[u8]| {
        let end = 20 + u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let doc: Value = serde_json::from_slice(&bytes[20..end]).unwrap();
        doc["materials"][0].clone()
    };
    assert!(material(&a)["normalTexture"]["index"].is_number());
    let coat = make(&source.replace("seed=17", "seed=17,clearcoat=1")).unwrap();
    let mat = material(&coat);
    assert!(mat["normalTexture"].is_null());
    assert!(
        mat["extensions"]["KHR_materials_clearcoat"]["clearcoatNormalTexture"]["index"].is_number()
    );
    assert!(make(&source.replace("tile=[80mm,60mm],", "")).is_err());
    assert!(make(&source.replace("0.12mm", "1mm")).is_err());
}
