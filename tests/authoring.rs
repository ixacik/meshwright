use glam::{Quat, Vec3};
use meshwright::{Compiler, compile, export, parse, parse_file, render};
use serde_json::Value;
use std::{fs, path::Path};

const MINI: &str = r##"asset Test:
    segments = 32
    lightmap = 256
    paint = material("#808080", roughness=0.4)
    r = 3cm + 4mm * 2
    component post(radius, length) = cylinder(radius, length).fillet(1mm).material(paint)
    cap = ellipsoid([r,r/2,r]).material(paint).attach(body.top)
    body = post(r, 2 * r)
        .rotate(x=30deg).uv("wrap", [2,-1], [0.2,0.3], 90deg).collision("cylinder")
    screws = cylinder(2mm,4mm,sides=6).attach(body.top).radial(4,r-3mm).detail().material(paint)
    check(body.top, cap.origin)
    check(screws[1].origin,body.top,r-3mm)
"##;

#[test]
fn language_units_components_references_and_lods() {
    let a = parse(MINI).unwrap();
    let compiler = Compiler::new(&a).unwrap();
    let s = compiler.lod(0).unwrap();
    assert_eq!(s.parts.len(), 6);
    assert_eq!(s.parts["body"].source.as_deref(), Some("input:8"));
    assert_eq!(s.checks.len(), 2);
    assert!((s.colliders()[0]["radius"].as_f64().unwrap() - 0.038).abs() < 1e-6);
    assert!((s.anchor("body.top").unwrap().p.length() - 0.076).abs() < 1e-6);
    assert!(compiler.lod(2).err().unwrap().contains("missing part"));
    let a = parse(
        MINI.lines()
            .take(11)
            .collect::<Vec<_>>()
            .join("\n")
            .as_str(),
    )
    .unwrap();
    assert_eq!(compile(&a, 2).unwrap().parts.len(), 2);
    for p in s.parts.values() {
        for (i, t) in p.mesh.tangents.iter().enumerate() {
            for (j, t) in t.iter().enumerate() {
                assert!(t.is_finite() && t.w.abs() == 1.);
                assert!((t.truncate().length() - 1.).abs() < 1e-5);
                assert!(t.truncate().dot(p.mesh.normals[i][j]).abs() < 1e-5);
            }
        }
        let mut area = 0.;
        for &[a, b, c] in &p.mesh.lightmap {
            for uv in [a, b, c] {
                assert!(uv.min_element() > 0. && uv.max_element() < 1.)
            }
            let det = (b - a).perp_dot(c - a).abs();
            assert!(det > 0.);
            area += det * 0.5;
        }
        assert!(area <= 1.);
    }
}

#[test]
fn syntax_and_texture_errors_give_actionable_diagnostics() {
    for (line, needle) in [
        ("v = 1/0", "division by zero"),
        ("v = 10ft", "unit"),
        ("a = cylinder(1,2,heigt=3)", "heigt"),
        ("a = cylinder(1,2,radius=3)", "duplicate"),
        ("a = cylinder(1,2).bogus()", "bogus"),
        ("a = cylinder(1,2).fillet(1)", "material"),
        ("a = box(1,2,3).material(m).uv(\"lunar\")", "lunar"),
        ("a = cylinder(1,2).material(m).uv(scale=[1,0])", "E310"),
        ("a = cylinder(1,2).material(m).spin(0)", "spin speed"),
    ] {
        let text = format!("asset Demo:\n    m = material()\n    {line}");
        let e = parse(&text).and_then(|a| compile(&a, 0)).err().unwrap();
        assert!(e.contains(needle) && e.contains("input:3"), "{e}");
    }
    for (maps, needle) in [
        ("normal_map=\"a.png\",height_map=\"b.png\"", "choose"),
        ("orm_map=\"a.png\",ao_map=\"b.png\"", "separate"),
        ("finish=\"cast\",albedo_map=\"b.png\"", "procedural"),
        ("albedo_map=\"nonexistent-241.png\"", "nonexistent-241.png"),
        ("resolution=63", "resolution"),
    ] {
        let a = parse(&format!(
            "asset Test:\n  m = material({maps})\n  a = box(1,2,3).material(m)"
        ))
        .unwrap();
        assert!(compile(&a, 0).err().unwrap().contains(needle))
    }
}
fn u32_at(data: &[u8], start: usize) -> usize {
    u32::from_le_bytes(data[start..start + 4].try_into().unwrap()) as usize
}
fn glb(data: &[u8]) -> (Value, &[u8]) {
    assert_eq!(u32_at(data, 8), data.len());
    let end = 20 + u32_at(data, 12);
    let doc = serde_json::from_slice(&data[20..end]).unwrap();
    (doc, &data[end + 8..])
}
fn num(v: &Value) -> usize {
    v.as_u64().unwrap() as usize
}
fn view<'a>(doc: &Value, data: &'a [u8], id: &Value) -> &'a [u8] {
    let b = &doc["bufferViews"][num(id)];
    let offset = num(&b["byteOffset"]);
    &data[offset..offset + num(&b["byteLength"])]
}
fn image(doc: &Value, data: &[u8], tex: &Value) -> Vec<u8> {
    let source = &doc["textures"][num(&tex["index"])]["source"];
    let stream = view(doc, data, &doc["images"][num(source)]["bufferView"]);
    let mut reader = png::Decoder::new(stream).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut pixels).unwrap();
    pixels
}
#[test]
fn map_packing_color_space_mask_emission_and_preview() {
    let dir = std::env::temp_dir().join(format!("mw-texture-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for (name, rgb) in [
        ("o", [33, 0, 0]),
        ("r", [95, 0, 0]),
        ("m", [207, 0, 0]),
        ("n", [124, 139, 255]),
        ("c", [128, 64, 32]),
    ] {
        fs::write(
            dir.join(format!("{name}.png")),
            export::png(1, 1, &rgb).unwrap(),
        )
        .unwrap();
    }
    let file = dir.join("part.mesh");
    fs::write(
        &file,
        r#"asset Map:
    m = material(albedo_map="c.png", normal_map="n.png", ao_map="o.png",
                 roughness_map="r.png", metallic_map="m.png", flip_green=true,
                 emissive_map="c.png", normal_scale=0.7, ao_strength=0.4,
                 alpha_cutoff=0.5,double_sided=true)
    face = box(1,1,1).material(m).uv("fit")
"#,
    )
    .unwrap();
    let a = parse_file(&file).unwrap();
    let s = compile(&a, 0).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    let data = export::glb(&a, &s).unwrap();
    let (doc, bin) = glb(&data);
    let mat = &doc["materials"][0];
    let pbr = &mat["pbrMetallicRoughness"];
    assert_eq!(pbr["roughnessFactor"], 1.0);
    assert_eq!(pbr["metallicFactor"], 1.0);
    assert_eq!(mat["alphaMode"], "MASK");
    assert_eq!(mat["doubleSided"], true);
    assert_eq!(
        mat["occlusionTexture"]["index"],
        pbr["metallicRoughnessTexture"]["index"]
    );
    assert_eq!(
        image(&doc, bin, &mat["occlusionTexture"]),
        [33, 95, 207, 255]
    );
    assert_eq!(
        image(&doc, bin, &mat["normalTexture"]),
        [124, 116, 255, 255]
    );
    assert_eq!(
        image(&doc, bin, &mat["emissiveTexture"]),
        [128, 64, 32, 255]
    );
    for (pass, rgb) in [
        ("albedo", [128, 64, 32]),
        ("roughness", [95; 3]),
        ("metallic", [207; 3]),
        ("emissive", [128, 64, 32]),
    ] {
        let data = render::render(&a, &s, 64, 0., 0., pass).unwrap();
        let mut reader = png::Decoder::new(data.as_slice()).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size()];
        reader.next_frame(&mut pixels).unwrap();
        let center = (32 * 64 + 32) * 3;
        assert_eq!(&pixels[center..center + 3], &rgb, "{pass}");
    }
}

#[test]
fn motor_is_self_contained_and_export_preserves_assemblies() {
    let asset =
        parse_file(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/motor.mesh")).unwrap();
    let c = Compiler::new(&asset).unwrap();
    for level in 0..=2 {
        let s = c.lod(level).unwrap();
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
        assert!(s.colliders().len() >= 5);
        let bytes = export::glb(&asset, &s).unwrap();
        let (doc, bin) = glb(&bytes);
        let nodes = doc["nodes"].as_array().unwrap();
        let mut pending = doc["scenes"][0]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| (num(id), Vec3::ZERO, Quat::IDENTITY))
            .collect::<Vec<_>>();
        let mut visited = std::collections::BTreeSet::new();
        while let Some((id, pos, rot)) = pending.pop() {
            assert!(visited.insert(id));
            let node = &nodes[id];
            let p = &s.parts[node["name"].as_str().unwrap()];
            let pos =
                pos + rot * serde_json::from_value::<Vec3>(node["translation"].clone()).unwrap();
            let rot = rot * serde_json::from_value::<Quat>(node["rotation"].clone()).unwrap();
            assert!(p.frame.p.distance(pos) < 1e-5 && p.frame.q.dot(rot).abs() > 0.99999);
            if let Some(children) = node["children"].as_array() {
                pending.extend(children.iter().map(|id| (num(id), pos, rot)))
            }
            let attrs = &doc["meshes"][num(&node["mesh"])]["primitives"][0]["attributes"];
            for key in ["TANGENT", "TEXCOORD_1"] {
                let acc = &doc["accessors"][num(&attrs[key])];
                let data = view(&doc, bin, &acc["bufferView"]);
                assert_eq!(
                    data.len(),
                    num(&acc["count"]) * if key == "TANGENT" { 16 } else { 8 }
                );
                assert!(
                    data.as_chunks::<4>()
                        .0
                        .iter()
                        .all(|p| f32::from_le_bytes(*p).is_finite())
                );
            }
        }
        assert_eq!(visited.len(), nodes.len());
        let anim = &doc["animations"][0];
        let target = num(&anim["channels"][0]["target"]["node"]);
        assert_eq!(nodes[target]["name"], "shaft");
        let times = &doc["accessors"][num(&anim["samplers"][0]["input"])];
        assert_eq!(times["componentType"], 5126);
        assert_eq!(times["count"], 5);
        assert!(
            doc["images"]
                .as_array()
                .unwrap()
                .iter()
                .all(|i| i["uri"].is_null() && i["bufferView"].is_number())
        );
        if level == 0 {
            assert_eq!(bytes, export::glb(&asset, &s).unwrap());
            let hit = render::pick(&asset, &s, [380, 270], 900, 33., 19.).unwrap();
            assert_eq!(hit["id"], "nameplate");
            assert!(hit["source"].as_str().unwrap().starts_with("motor.mesh:"));
        }
    }
}
