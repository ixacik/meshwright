use meshwright::{appearance, compile, export, parse, render};
use serde_json::{Value, json};

const SAMPLE: &str = r#"asset Rug:
    fn gradient(x,y,z) = x + 0.5
    fn exclusion(x,y,z) = x
    m = material().paint(gradient,0.3,1,rough=gradient)
        .strands(density=2400,length=6mm,mask=1,flow=[gradient,1,0],avoid=exclusion,seed=10)
    swatch = box(1,.01,1).material(m)
    studio soft(ground=[0.6,0.4,0.3],ambient=0.1).light([1,1,1],[1,1],9)
    shot front([0,1,2],[0,0,0],studio=soft,lens=100,ambient=0.25)
"#;

#[test]
fn guide_and_gray_alias_share_the_same_field_program() {
    let guide = include_str!("../docs/appearance.md")
        .split("```mesh\n")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let a = parse(guide).unwrap();
    compile(&a, 0).unwrap();
    let gray = guide.replace("weave,0.5,0.2", "gray=weave");
    let b = parse(&gray).unwrap();
    let c = parse(&guide.replace("weave,0.5,0.2", "weave,weave,weave")).unwrap();
    assert!(b.materials == c.materials);
}

fn decode(bytes: &[u8]) -> (Value, &[u8]) {
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    (
        serde_json::from_slice(&bytes[20..20 + n]).unwrap(),
        &bytes[28 + n..],
    )
}
fn data<'a>(doc: &Value, bin: &'a [u8], index: &Value) -> &'a [u8] {
    let b = &doc["bufferViews"][index.as_u64().unwrap() as usize];
    let start = b["byteOffset"].as_u64().unwrap() as usize;
    &bin[start..start + b["byteLength"].as_u64().unwrap() as usize]
}
fn scalar(row: &[u8], i: usize) -> f32 {
    f32::from_le_bytes(row[4 * i..4 * i + 4].try_into().unwrap())
}

#[test]
fn same_fields_json_and_mesh_export_and_diagnostics() {
    let a = parse(SAMPLE).unwrap();
    let scene = compile(&a, 0).unwrap();
    let raw = export::glb(&a, &scene).unwrap();
    let (doc, bin) = decode(&raw);
    let p = &doc["meshes"][0]["primitives"][0];
    let values = |key: &str| {
        let accessor = &doc["accessors"][p["attributes"][key].as_u64().unwrap() as usize];
        assert_eq!(accessor["componentType"], 5126);
        data(&doc, bin, &accessor["bufferView"])
    };
    let rgb = values("COLOR_0");
    let rough = values("_MW_ROUGH");
    let pos = values("POSITION");
    for i in 0..rough.len() / 4 {
        let v = scalar(pos, i * 3) + 0.5;
        assert_eq!(v, scalar(rgb, i * 3));
        assert_eq!(v, scalar(rough, i));
    }
    let shot = &doc["extras"]["mw_shots"]["front"];
    assert_eq!(shot["ambient"], 0.25);
    assert_eq!(shot["lights"][0]["power"], 9.);
    let lines = data(&doc, bin, &p["extras"]["mw_strands"]);
    assert!((2000..2800).contains(&(lines.len() / 72)));
    for line in lines.as_chunks::<72>().0 {
        assert!(scalar(line, 0) <= 0. && scalar(line, 9) <= 0.);
    }
    let m = &a.materials["m"];
    let json = json!({"name":"Rug","materials":{"m":{"color":"#ffffff","roughness":0.5,
        "paint":m.paint,"strands":m.strands}},"shots":a.shots,
        "parts":[{"id":"swatch","source":"input:6","material":"m","form":{"box":{"width":1,"height":0.01,"depth":1}}}]});
    let b = parse(&json.to_string()).unwrap();
    let other = compile(&b, 0).unwrap();
    assert!(export::glb(&b, &other).unwrap().as_slice() == raw.as_slice());
    for mode in ["albedo", "roughness"] {
        let base = render::render(&a, &scene, 64, 15., 45., mode).unwrap();
        let changed = parse(&SAMPLE.replace("x + 0.5", "0.5 - x")).unwrap();
        let edited = compile(&changed, 0).unwrap();
        assert_ne!(
            base,
            render::render(&changed, &edited, 64, 15., 45., mode).unwrap()
        );
    }
}

#[test]
fn packed_curves_are_seeded_and_stable_across_unrelated_edits() {
    fn packed(source: &str) -> Vec<u8> {
        let a = parse(source).unwrap();
        let scene = compile(&a, 0).unwrap();
        let dir = std::env::temp_dir().join(format!("mw-groom-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let report = appearance::write_grooms(&a, &scene, &dir, 1.).unwrap();
        let buf = std::fs::read(dir.join("groom-0.bin")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(report[0]["count"], buf.len() / 80);
        for line in buf.as_chunks::<80>().0 {
            assert!((0..4).all(|i| scalar(line, 3 * i) <= 0.));
            assert!(scalar(line, 15) < scalar(line, 13));
        }
        buf
    }
    let first = packed(SAMPLE);
    assert!(
        first
            == packed(&format!(
                "{SAMPLE}    blue = material()\n    a = box(1,1,1).material(blue).offset(x=2)\n"
            ))
    );
    assert!(first != packed(&SAMPLE.replace("seed=10", "seed=11")));
    assert!(packed(&SAMPLE.replace("mask=1", "mask=0")).is_empty());
}

#[test]
fn invalid_shots_and_fields_fail_early() {
    for (from, to, expected) in [
        ("studio=soft", "studio=missing", "unknown studio"),
        ("studio=soft", "studio=soft,focus=swatch", "f_stop"),
        ("lens=100", "lens=0", "optics"),
        ("density=2400", "density=2400,count=5", "either count"),
        ("length=6mm", "length=-6mm", "length"),
        ("seed=10", "seed=10,curl=9", "curl"),
        ("x + 0.5", "sqrt(-1)", "nonfinite"),
        ("rough=gradient", "rough=missing", "missing"),
        ("[0,1,2]", "[0,1,0]", "nonparallel"),
    ] {
        let error = parse(&SAMPLE.replace(from, to))
            .and_then(|a| compile(&a, 0))
            .err()
            .unwrap();
        assert!(error.contains(expected), "{from} -> {to}: {error}");
    }
}

#[test]
fn shared_stripe_controls_rug_pile_and_printed_panel_through_retessellation() {
    const TEXT: &str = r##"asset FinishStudy:
    fn stripe(x,y,z) = .5 + .4*cos(1800*x)
    fn nap(x,y,z) = 2mm + stripe(x,y,z)*6mm
    fn underside(x,y,z) = -y-1mm
    wool = material().paint(stripe,0.2,0.05)
        .strands(density=2400,length=nap,avoid=underside,jitter=0,seed=8)
    steel = material("#c8d0d2",0.4,metallic=.7,size=[1,.5],density=128)
        .paint(stripe,0.4,0.2,rough=stripe)
        .mask("print",path=[[0.1,0.5],[0.9,0.5]],width=8mm,color="#234567")
    plane = [[[-.5,0,.25],[.5,0,.25]],[[-.5,0,-.25],[.5,0,-.25]]]
    pile = patch(plane,[0,-5mm,0],resolution=[40,8]).material(wool)
    sign = patch(plane,[0,-5mm,0],resolution=[40,8]).material(steel).offset(x=1.5)
"##;
    let mut roots = vec![];
    for res in ["[40,8]", "[80,16]"] {
        let asset = parse(&TEXT.replace("[40,8]", res)).unwrap();
        let scene = compile(&asset, 0).unwrap();
        let raw = export::glb(&asset, &scene).unwrap();
        let (doc, bin) = decode(&raw);
        let mut lines = None;
        for node in doc["nodes"].as_array().unwrap() {
            let p = &doc["meshes"][node["mesh"].as_u64().unwrap() as usize]["primitives"][0];
            let samples = |key: &str| {
                let a = &doc["accessors"][p["attributes"][key].as_u64().unwrap() as usize];
                data(&doc, bin, &a["bufferView"])
            };
            let pos = samples("POSITION");
            let color = samples("COLOR_0");
            for i in 0..pos.len() / 12 {
                let x = scalar(pos, i * 3);
                let shade = scalar(color, i * 3);
                assert!((shade - (0.5 + 0.4 * (1800. * x).to_radians().cos())).abs() < 1e-5);
                if node["name"] == "sign" {
                    assert_eq!(scalar(samples("_MW_ROUGH"), i), shade);
                }
            }
            if node["name"] == "sign" {
                assert!(doc["materials"][p["material"].as_u64().unwrap() as usize]["pbrMetallicRoughness"]["baseColorTexture"].is_object());
            } else {
                lines = Some(data(&doc, bin, &p["extras"]["mw_strands"]));
            }
        }
        let mut coords = vec![];
        for line in lines.unwrap().as_chunks::<72>().0 {
            if scalar(line, 4) < 0.99 {
                continue;
            }
            let height = scalar(line, 10) - scalar(line, 1);
            let expected = 0.002 + scalar(line, 6) * 0.006;
            assert!((height - expected).abs() < 0.00001);
            coords.push([scalar(line, 0), scalar(line, 2)].map(|v| (v * 10000.).round() as i32));
        }
        assert!((1000..1400).contains(&coords.len()));
        coords.sort_unstable();
        roots.push(coords);
    }
    assert!(roots[0] == roots[1]);
}
