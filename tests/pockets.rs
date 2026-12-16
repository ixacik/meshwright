use glam::Vec3;
use meshwright::{CompileCache, compile, export, parse};
const HOUSING: &str = r##"
asset Housing:
    alloy = material("#A7A7A9",0.4,0.68)
    glass = material("#999999",0.48)
    seal = material("#17161A",0.64)
    body = box(355.7mm,12.5mm,248.1mm)
        .fillet(plan=15.5mm,top=0.25mm,bottom=3.1mm)
        .inlay("pad",[160.7mm,99.2mm,6.35mm],1.05mm,at=[0,65.8mm],
            lip=0.21mm,gap=0.3mm,liner=seal,lining=0.06mm,cover=glass,clearance=0.05mm)
        .pocket("keys",[277.4mm,115.4mm,4.7mm],1.05mm,at=[0,-47.6mm],bevel=0.2mm)
        .pocket("usb",[3.54mm,9.25mm,1.77mm],3mm,at=[2mm,-72.9mm],face="left",liner=seal,bevel=0.15mm)
        .cut("audio",[4.08mm,4.08mm],at=[2mm,-34.4mm],face="left",bevel=0.15mm)
        .rotate(7,15,12).material(alloy)
    contact = cylinder(0.5mm,0.5mm).attach(body_usb_liner.top).material(alloy)
"##;

#[test]
fn compound_housing_and_generated_parts_follow_parent_and_lod() {
    let asset = parse(HOUSING).unwrap();
    for lod in 0..=2 {
        let scene = compile(&asset, lod).unwrap();
        let m = &scene.parts["body"].mesh;
        assert_eq!(m.triangles.len(), m.points.len() * 2);
        assert_eq!(scene.parts.len(), 5);
        for name in ["body_pad_cover", "body_pad_liner", "body_usb_liner"] {
            assert_eq!(scene.parts[name].parent.as_deref(), Some("body"));
        }
        let top = scene.anchor("body.top").unwrap();
        assert!(
            scene
                .anchor("body_pad_cover.top")
                .unwrap()
                .p
                .distance(top.point(Vec3::new(0., 0., 0.0658)))
                < 1e-6
        );
        let left = scene.anchor("body.left").unwrap();
        assert!(
            scene
                .anchor("contact.origin")
                .unwrap()
                .p
                .distance(left.point(Vec3::new(0.002, -0.00015, -0.0729)))
                < 1e-6
        );
        assert_eq!(scene.parts["body_pad_liner"].material, "seal");
        assert_eq!(scene.parts["body_pad_cover"].material, "glass");
        let check = scene.checks.iter().find(|c| c["pocket"] == "pad").unwrap();
        assert!((check["clearance_mm"].as_f64().unwrap() - 0.05).abs() < 0.00001);
        assert_eq!(&export::glb(&asset, &scene).unwrap()[..4], b"glTF");
    }
}

#[test]
fn solid_pocket_cache_and_rejection() {
    let mut cache = CompileCache::default();
    let asset = parse(HOUSING).unwrap();
    cache.compile(&asset, 0).unwrap();
    cache.compile(&asset, 0).unwrap();
    assert_eq!(cache.reused(), 5);
    for (a, b, msg) in [
        ("0.3mm", "0mm", "positive gap"),
        ("1.05mm", "0.1mm", "bevel"),
        ("65.8mm", "96mm", "edge"),
        ("0.05mm", "1.2mm", "thickness"),
        ("face=\"left\"", "face=\"bad\"", "face"),
    ] {
        let err = compile(&parse(&HOUSING.replace(a, b)).unwrap(), 0)
            .err()
            .unwrap();
        assert!(err.contains(msg), "{err}");
    }
}

#[test]
fn all_face_directions_and_stock_hosts() {
    for host in [
        "box(5,4,6)",
        "plate([5,6,0.5],4)",
        "box(5,4,6,0.15)",
        "extrude([[-2,-3],[2,-3],[2,3],[-2,3]],4)",
        "cylinder(3,4)",
    ] {
        for face in ["top", "bottom", "left", "right", "front", "back"] {
            if host.starts_with("cylinder") && !matches!(face, "top" | "bottom") {
                continue;
            }
            let src = format!(
                "asset Demo:\n    m=material()\n    a={host}.cut(\"hole\",[1,1,0],face=\"{face}\").material(m)"
            );
            let m = compile(&parse(&src).unwrap(), 0).unwrap_or_else(|e| panic!("{src}: {e}"));
            let shell = &m.parts["a"].mesh;
            assert_eq!(shell.triangles.len(), shell.points.len() * 2);
        }
    }
}

#[test]
fn fitted_covers_from_json_and_extract() {
    let json = r##"{"name":"Sample","materials":{"m":{"color":"#999999","roughness":0.5}},
        "parts":[{"id":"a","material":"m","form":{"box":{"width":4,"height":3,"depth":4}},
        "edge_fillet":{"plan":0.5,"top":0.2,"bottom":0.3},
        "pockets":[{"name":"pad","outline":[2,1,0.2],"depth":1,"gap":0.01,"cover":"m"}]}]}"##;
    let src = "asset Sample:\n    m=material()\n    a=box(4,3,4).fillet(plan=0.5,top=0.2,bottom=0.3).extract(\"pad\",[2,1,0.2],1,gap=0.01).material(m)";
    let a = compile(&parse(json).unwrap(), 0).unwrap();
    let b = compile(&parse(src).unwrap(), 0).unwrap();
    for name in ["a", "a_pad_cover"] {
        assert_eq!(a.parts[name].mesh.points, b.parts[name].mesh.points);
    }
}

#[test]
fn rejects_hidden_breakout_and_cross_face_collisions() {
    for (ops, reason) in [
        (
            r#".fillet(plan=1,bottom=0.8).pocket("pad",[0.4,1,0],1.99,at=[4.65,0])"#,
            "breaks out",
        ),
        (
            r#".pocket("a",[1,1,0],1.1).pocket("b",[1,1,0],1.1,face="bottom")"#,
            "overlaps",
        ),
    ] {
        let src = format!("asset Demo:\n    m=material()\n    a=box(10,2,10){ops}.material(m)");
        let err = compile(&parse(&src).unwrap(), 0).err().unwrap();
        assert!(err.contains(reason), "{err}");
    }
}

#[test]
fn named_and_anonymous_plates_can_coexist() {
    let src = r#"
asset Plate:
    m=material()
    a=plate([10,8,2],2,[[[3,0],[1,1],0,0.15]])
        .fillet(top=0.1,bottom=0.2)
        .cut("port",[1,1,0.5],at=[-3,0]).material(m)
"#;
    let scene = compile(&parse(src).unwrap(), 0).unwrap();
    let m = &scene.parts["a"].mesh;
    assert_eq!(m.triangles.len(), m.points.len() * 2 + 4);
}

#[test]
fn plate_detail_cuts_follow_requested_lod() {
    let src = r##"{"name":"Sample","materials":{"m":{"color":"#999999","roughness":0.5}},
        "parts":[{"id":"a","material":"m","form":{"plate":{"outline":[4,4,0],"height":2,
        "detail_cuts":[[[0,0],[2,1,0.2],0,0]],"detail_until_lod":1}}}]}"##;
    let asset = parse(src).unwrap();
    for lod in 0..=2 {
        let scene = compile(&asset, lod).unwrap();
        let m = &scene.parts["a"].mesh;
        assert_eq!(
            m.points.len() * 2 - m.triangles.len(),
            if lod == 2 { 4 } else { 0 }
        );
    }
}

#[test]
fn guide_examples_compile_at_every_lod() {
    let source = include_str!("../docs/plate.md");
    let mut count = 0;
    for block in source.split("```python\n").skip(1) {
        let snippet = block.split("```").next().unwrap();
        let asset = parse(snippet).unwrap();
        for lod in 0..=2 {
            compile(&asset, lod).unwrap();
        }
        count += 1;
    }
    assert!(count >= 4);
}

#[test]
fn detail_cuts_language_matches_json_lod_behavior() {
    let src = r#"
asset Sample:
    m=material()
    a=plate([4,4,0],2,detail_cuts=[[[0,0],[2,1,0.2],0,0]],detail_until_lod=1).material(m)
"#;
    let asset = parse(src).unwrap();
    for lod in 0..=2 {
        let scene = compile(&asset, lod).unwrap();
        let m = &scene.parts["a"].mesh;
        assert_eq!(
            m.points.len() * 2 - m.triangles.len(),
            if lod == 2 { 4 } else { 0 }
        );
    }
}
