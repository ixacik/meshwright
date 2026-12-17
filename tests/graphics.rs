use glam::Vec2;
use meshwright::{compile, export, masks, parse};
use serde_json::json;

fn swatch(args: &str) -> String {
    format!(
        "asset Test:\n  mat = material(resolution=256,padding=0).mask(\"motif\",{args},roughness=0.1)\n  a = box(1,1,1).material(mat)"
    )
}

fn hit(args: &str, x: f32, y: f32) -> bool {
    let a = parse(&swatch(args)).unwrap();
    let hits = masks::pick(&a.materials["mat"], Vec2::new(x, y)).unwrap();
    hits[0]["weight"].as_f64().unwrap_or_default() > 0.5
}

#[test]
fn vector_text_places_rotates_and_preserves_counters() {
    let i = r#"text="I",font_size=0.6,at=[0.3,0.5],align="left""#;
    assert!(hit(i, 0.33, 0.32));
    assert!(!hit(i, 0.28, 0.5));
    assert!(hit(&i.replace("left", "right"), 0.27, 0.5));
    let rotated = format!("{i},rotate=90deg");
    assert!(hit(&rotated, 0.12, 0.53));
    assert!(!hit(&rotated, 0.33, 0.32));
    let o = r#"text="O",font_size=0.6"#;
    assert!(!hit(o, 0.5, 0.5));
    assert!(hit(o, 0.68, 0.5));
    assert!(!hit(o, 0.73, 0.5));
    assert!(hit(&format!("{o},ink=0.04"), 0.73, 0.5));
    let tracked = r#"text="II",font_size=0.6,tracking=0.16"#;
    assert!(hit(tracked, 0.33, 0.5));
    assert!(!hit(tracked, 0.5, 0.5));
}

#[test]
fn hex_perforations_and_offset_rows_are_metric() {
    let hex = "perforation=0.125,pitch=0.25";
    let dy = 0.25 * (0.75f32).sqrt();
    assert!(hit(hex, 0.125, 0.5));
    assert!(!hit(hex, 0.125, 0.5 - dy));
    assert!(hit(hex, 0.25, 0.5 - dy));
    assert!(!hit(hex, 0.012, 0.5 - dy));
    let square = format!("{hex},stagger=0");
    assert!(hit(&square, 0.125, 0.125));
    assert!(!hit(&square, 0.25, 0.125));
    let narrow = "perforation=0.5,pitch=0.6";
    assert!(hit(narrow, 0.5, 0.5));
    let motif = "rect=[[0.1,0.1],[0.9,0.9]],repeat=[2,2],radius=0.10,stagger=0.5";
    assert!(hit(motif, 0.25, 0.25));
    assert!(!hit(motif, 0.25, 0.75));
    assert!(hit(motif, 0.5, 0.75));
    assert!(!hit(motif, 0.06, 0.06));
    assert!(hit(motif, 0.06, 0.25));
}

#[test]
fn svg_outline_drives_polygon_masks() {
    let heart = r#"polygon=svg_path("M 50 90 Q 0 42 5 25 Q 20 0 50 25 Q 80 0 95 25 Q 100 42 50 90 Z",scale=0.01,steps=8)"#;
    assert!(hit(heart, 0.5, 0.5));
    assert!(!hit(heart, 0.5, 0.06));
}

#[test]
fn legends_and_grille_export_identical_pbr_maps_from_both_frontends() {
    let source = r##"asset Test:
    mat = material("#303031",0.5,size=[100mm,50mm],resolution=256)
        .mask("speaker",perforation=1mm,pitch=2mm,stagger=0.5,ao=0.2,height=-0.15mm)
        .mask("caption",text="⌘ K → Ctrl ± 2°",font_size=10mm,tracking=0.1mm,at=[0.5,0.5],align="center",color="#EEEEEE",emissive="#CCCCCC",height=0.1mm)
    part = box(1,1,1).material(mat).uv("fit")
"##;
    let data = json!({
        "name":"Test","materials":{"mat":{"color":"#303031","roughness":0.5,"size":[0.1,0.05],"resolution":256,
            "masks":[{"id":"speaker","perforation":0.001,"pitch":0.002,"stagger":0.5,"ao":0.2,"height":-0.00015},
                {"id":"caption","text":"⌘ K → Ctrl ± 2°","font_size":0.01,"tracking":0.0001,"at":[0.5,0.5],"align":"center",
                  "color":"#EEEEEE","emissive":"#CCCCCC","height":0.0001}]}},
        "parts":[{"id":"part","source":"input:5","form":{"box":{"width":1,"height":1,"depth":1}},
            "material":"mat","uv":{"mapping":"fit"}}]
    });
    let glb = |s: &str| {
        let asset = parse(s).unwrap();
        let scene = compile(&asset, 0).unwrap();
        export::glb(&asset, &scene).unwrap()
    };
    let bytes = glb(source);
    assert!(bytes == glb(&data.to_string()));
    let end = 20 + u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let doc: serde_json::Value = serde_json::from_slice(&bytes[20..end]).unwrap();
    assert_eq!(doc["images"].as_array().unwrap().len(), 4);
}

#[test]
fn invalid_graphics_report_the_mask_name() {
    for (args, msg) in [
        ("text=\"X\"", "font_size"),
        ("text=\"   \",font_size=1", "visible"),
        ("text=\"🎯\",font_size=1", "U+1F3AF"),
        ("text=\"M\",font_size=1,ink=0.15", "ink"),
        ("text=\"M\",font_size=1,width=-1", "width"),
        ("perforation=0.5", "pitch"),
        ("perforation=0.7,pitch=0.6", "diameter"),
        ("perforation=0.1,pitch=0.5,repeat=[3,3]", "repeat"),
        ("circle=[0.5,0.5],radius=0.1,stagger=0.5", "stagger"),
        ("rect=[[0,0],[1,1]],radius=0.51", "rect radius"),
    ] {
        let err = compile(&parse(&swatch(args)).unwrap(), 0).err().unwrap();
        assert!(err.contains("motif") && err.contains(msg), "{err}");
    }
}

#[test]
fn guide_examples_compile() {
    for block in include_str!("../docs/graphics.md")
        .split("```python\n")
        .skip(1)
    {
        let code = block.split("```").next().unwrap();
        if !code.starts_with("asset ") {
            continue;
        }
        // File-backed examples resolve component includes from the project root.
        let (asset, _) = meshwright::parse_for_pick(code, Some("guide.mesh".as_ref())).unwrap();
        let scene = compile(&asset, 0).unwrap();
        if asset.name == "CurvedPad" {
            assert_eq!(scene.parts.len(), 6);
            assert_eq!(scene.parts["key_1_crown"].material, "atlas");
        }
        if asset.name == "FunctionRow" {
            assert_eq!(scene.parts.len(), 4);
            assert!(scene.parts.values().all(|p| p.material == "keys"));
        }
    }
}

#[test]
fn part_graphics_private_top_only_and_local_units() {
    let source = r##"asset Test:
    mat = material("#303031",0.5,resolution=128)
    bright = material("#66FFFF",0.12,0.3)
    key = box(16mm,2mm,16mm).material(mat)
        .label("A",size=5mm,id="legend")
        .engrave("fn",2mm,depth=0.1mm,at=[0.7,0.82])
        .decal(svg_path("M 0.1 0.1 H 0.2 V 0.2 H 0.1 Z"),material=bright)
    plain = box(16mm,2mm,16mm).material(mat).offset(x=30mm)
"##;
    let a = parse(source).unwrap();
    let scene = compile(&a, 0).unwrap();
    assert!(a.materials["mat"].masks.is_empty());
    let m = &a.materials[&scene.parts["key"].material];
    assert_eq!(m.masks.len(), 3);
    assert_eq!(m.masks[0].id, "legend");
    assert_eq!(m.size, Some(Vec2::splat(0.016)));
    let mesh = &scene.parts["key"].mesh;
    for (tri, uv) in mesh.triangles.iter().zip(&mesh.uv) {
        let [a, b, c] = tri.map(|i| mesh.points[i]);
        let top = (b - a).cross(c - a).y > 0.;
        let maxi = uv.iter().map(|p| p.max_element()).fold(0., f32::max);
        assert!(if top { maxi > 0.95 } else { maxi < 0.02 });
    }
    assert!(mesh.tangents.iter().flatten().all(|t| t.is_finite()));
}

#[test]
fn automatic_grille_replaces_close_holes_with_registered_mask() {
    let a = parse(
        r##"asset Test:
    mat = material("#303031",0.5,resolution=128)
    grille = plate([12mm,12mm,0.5mm],1mm).material(mat)
        .perforate(1.5mm,pitch=4mm,stagger=0)
    dense = plate([80mm,60mm,1mm],0.5mm).material(mat)
        .perforate(0.4mm,pitch=0.65mm).offset(x=60mm)
"##,
    )
    .unwrap();
    let near = compile(&a, 0).unwrap();
    let mid = compile(&a, 1).unwrap();
    let far = compile(&a, 2).unwrap();
    assert_eq!(near.parts["grille"].material, "mat");
    assert!(
        near.parts["grille"].mesh.triangles.len() > mid.parts["grille"].mesh.triangles.len() + 200
    );
    assert_eq!(mid.parts["grille"].material, far.parts["grille"].material);
    let far_mat = &a.materials[&far.parts["grille"].material];
    assert_eq!(
        masks::pick(far_mat, Vec2::splat(0.5)).unwrap()[0]["id"],
        "perforate_0"
    );
    assert!(
        masks::pick(far_mat, Vec2::splat(0.65))
            .unwrap()
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(near.parts["dense"].material, far.parts["dense"].material);
    assert_eq!(a.materials[&near.parts["dense"].material].masks.len(), 1);
}

#[test]
fn custom_font_resolves_relative_to_source_and_invalidates_live_cache() {
    let dir = std::env::temp_dir().join(format!("mw-graphics-font-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("type.mesh");
    let font = dir.join("face.ttf");
    std::fs::write(&font, include_bytes!("../src/masks/DejaVuSans-subset.ttf")).unwrap();
    std::fs::write(
        &file,
        r#"asset Typeface:
    mat = material(resolution=64)
    key = box(16mm,2mm,16mm).material(mat).label("K",size=5mm,font="face.ttf")
"#,
    )
    .unwrap();
    let mut files = vec![];
    let a = meshwright::parse_tracked(&file, &mut files).unwrap();
    assert!(files.contains(&font));
    let mut cache = meshwright::CompileCache::default();
    cache.compile(&a, 0).unwrap();
    std::fs::write(&font, b"invalid").unwrap();
    assert!(cache.compile(&a, 0).err().unwrap().contains("font"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn atlas_selects_one_legend_per_cell() {
    let labels = r#"text=[["I",""],["O","I"]],font_size=0.36"#;
    assert!(hit(labels, 0.25, 0.25));
    assert!(!hit(labels, 0.75, 0.25));
    assert!(!hit(labels, 0.25, 0.75));
    assert!(hit(labels, 0.36, 0.75));
    assert!(hit(labels, 0.75, 0.75));
    let uneven = r#"text=[["I"],["O","I"]],font_size=0.36"#;
    assert!(
        compile(&parse(&swatch(uneven)).unwrap(), 0)
            .err()
            .unwrap()
            .contains("row lengths")
    );
}

#[test]
fn identical_decals_share_one_bake_across_an_array() {
    let source = r##"asset Test:
    mat = material("#303031",0.5,resolution=128)
    caps = box(16mm,2mm,16mm).material(mat).label("K",size=5mm).array(12,step=[19mm,0,0])
    other = box(16mm,2mm,16mm).material(mat).label("P",size=5mm).offset(x=-19mm)
"##;
    let a = parse(source).unwrap();
    assert_eq!(a.materials.len(), 3);
    let scene = compile(&a, 0).unwrap();
    assert_eq!(scene.parts.len(), 13);
    assert_eq!(
        scene.parts["caps_0"].material,
        scene.parts["caps_11"].material
    );
    assert_ne!(
        scene.parts["caps_0"].material,
        scene.parts["other"].material
    );
}

#[test]
fn metric_text_offsets_keep_their_size_on_parts_and_in_cells() {
    let source = r#"asset Test:
    mat = material(resolution=256,padding=0)
    key = plate([20mm,10mm,1mm],1mm).material(mat)
        .label("I",4mm,offset=[-5mm,0])
        .engrave("I",4mm,offset=[5mm,0])
"#;
    let asset = parse(source).unwrap();
    let scene = compile(&asset, 0).unwrap();
    assert_eq!(scene.parts.len(), 1);
    let mat = &asset.materials[&scene.parts["key"].material];
    for (x, id) in [(0.25, "label_0"), (0.75, "engrave_1")] {
        let hits = masks::pick(mat, Vec2::new(x, 0.5)).unwrap();
        assert_eq!(hits[0]["id"], id);
        assert!(hits[0]["weight"].as_f64().unwrap() > 0.9);
    }
    let atlas = r#"text=["I","I"],font_size=0.15,repeat=[1,2],at=[0.25,0.5],offset=[0.125,-0.05]"#;
    assert!(hit(atlas, 0.25, 0.2));
    assert!(hit(atlas, 0.75, 0.7));
    assert!(!hit(atlas, 0.125, 0.2));
    for args in [
        "text=\"I\",font_size=0.2,offset=[0.51,0]",
        "circle=[0.5,0.5],radius=0.1,offset=[0,0]",
    ] {
        assert!(compile(&parse(&swatch(args)).unwrap(), 0).is_err());
    }
}
