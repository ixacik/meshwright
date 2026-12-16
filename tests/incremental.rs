use meshwright::{CompileCache, compile, export, parse, parse_file};
use std::sync::Arc;

#[test]
fn attachments_follow_edits_and_unrelated_meshes_stay_resident() {
    let source = r##"asset Live:
    steel = material("#778899",0.22,0.87)
    base = box(100mm,50mm,80mm,4mm).material(steel)
    cap = cylinder(29mm,4mm).attach(base.top).material(steel)
    screws = cylinder(3mm,3mm).attach(cap.top).radial(4,22mm).material(steel)
    spare = ring(3mm,6mm,2mm).material(steel).offset(x=100mm)
"##;
    let mut cache = CompileCache::default();
    let a = parse(source).unwrap();
    let first = cache.compile(&a, 0).unwrap();
    let b = parse(
        &source
            .replace("50mm", "75mm")
            .replace("    spare", "    # shifted\n    spare"),
    )
    .unwrap();
    let next = cache.compile(&b, 0).unwrap();
    assert_eq!(cache.reused(), 1);
    assert!(Arc::ptr_eq(
        &first.parts["spare"].mesh,
        &next.parts["spare"].mesh
    ));
    assert_ne!(first.parts["spare"].source, next.parts["spare"].source);
    assert_ne!(
        first.parts["screws[1]"].frame.p,
        next.parts["screws[1]"].frame.p
    );
    let fresh = compile(&b, 0).unwrap();
    assert_eq!(fresh.report(), next.report());
    assert_eq!(
        export::glb(&b, &fresh).unwrap(),
        export::glb(&b, &next).unwrap()
    );
    let broken = parse(&source.replace("50mm", "-1mm")).unwrap();
    assert!(cache.compile(&broken, 0).is_err());
    let recovered = cache.compile(&a, 0).unwrap();
    assert_eq!(first.report(), recovered.report());
}

#[test]
fn trims_materials_and_levels_agree_with_clean_builds() {
    let source = include_str!("../examples/coachwork.mesh");
    let mut cache = CompileCache::default();
    let mut live = export::LiveEncoder::default();
    for (i, s) in [
        source.to_owned(),
        source.replace("60mm", "65mm"),
        source.replace("#262529", "#555555"),
    ]
    .iter()
    .enumerate()
    {
        let a = parse(s).unwrap();
        for lod in 0..=2 {
            let fresh = compile(&a, lod).unwrap();
            let cold = cache.compile(&a, lod).unwrap();
            let full = live.frame(&a, &cold).unwrap();
            let hit = cache.compile(&a, lod).unwrap();
            assert_eq!(cache.reused(), fresh.parts.len());
            assert_eq!(hit.report(), fresh.report(), "revision {i}");
            assert_eq!(
                export::glb(&a, &hit).unwrap(),
                export::glb(&a, &fresh).unwrap()
            );
            assert!(live.frame(&a, &hit).unwrap().len() < full.len() / 2);
        }
    }
}

#[test]
fn map_contents_invalidate_even_with_an_unchanged_spec() {
    let root = std::env::temp_dir().join(format!("mw-live-map-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let file = root.join("live.mesh");
    std::fs::write(&file,"asset Map:\n    paint = material(albedo_map=\"a.png\")\n    cube = box(1,1,1).material(paint)\n").unwrap();
    let a = parse_file(&file).unwrap();
    let mut cache = CompileCache::default();
    let mut prior = None;
    for color in [0, 255] {
        std::fs::write(root.join("a.png"), export::png(4, 4, &[color; 48]).unwrap()).unwrap();
        let current = cache.compile(&a, 0).unwrap();
        let bytes = export::glb(&a, &current).unwrap();
        assert_eq!(bytes, export::glb(&a, &compile(&a, 0).unwrap()).unwrap());
        assert_ne!(prior.as_ref(), Some(&bytes));
        prior = Some(bytes);
    }
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn fused_solids_reuse_geometry_but_consume_all_current_pattern_members() {
    let source = r#"asset Hub:
    paint = material()
    root = cylinder(80mm,20mm).material(paint)
    arms = box(80mm,20mm,16mm).radial(4,100mm).material(paint)
    casting = blend([root,arms],resolution=48).material(paint)
    spare = box(18mm,3mm,2mm).material(paint).offset(x=200mm)"#;
    let mut cache = CompileCache::default();
    let first = cache.compile(&parse(source).unwrap(), 0).unwrap();
    for change in [
        source.replace("18mm", "22mm"),
        source.replace("radial(4", "radial(3"),
        source.replace("80mm", "83mm"),
    ] {
        let asset = parse(&change).unwrap();
        let warm = cache.compile(&asset, 0).unwrap();
        let fresh = compile(&asset, 0).unwrap();
        assert_eq!(warm.parts.len(), 2);
        assert_eq!(
            Arc::ptr_eq(&first.parts["casting"].mesh, &warm.parts["casting"].mesh),
            change.contains("22mm")
        );
        assert_eq!(warm.report(), fresh.report());
        assert_eq!(
            export::glb(&asset, &warm).unwrap(),
            export::glb(&asset, &fresh).unwrap()
        );
    }
}
