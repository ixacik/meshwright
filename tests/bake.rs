use meshwright::{Compiler, compile, export, parse};
use std::fs;

const SOURCE: &str = r##"asset TestBake:
    face = material("#C4C4C4",0.24)
    floor = material("#061524",0.5,resolution=128)
        .mask("edge",rect=[[0.05,0.12],[0.93,0.17]],emissive="#00FF00")
    blue = material("#0000F0",0.8,0.35)
    red = material("#F00000",0.1,0.7,emissive="#AA0022")
    glass = material("#FFFFFF",0.09,transmission=1)
    body = patch([
        [[-200mm,-120mm,-12mm],[0,-120mm,0],[200mm,-120mm,-12mm]],
        [[-200mm,120mm,-12mm],[0,120mm,0],[200mm,120mm,-12mm]]],
        [0,0,-2mm],resolution=[24,16])
        .region("port",[[0.1,0.1],[0.9,0.1],[0.9,0.9],[0.1,0.9]],
                depth=50mm,thickness=2mm,cover=glass,floor=floor)
        .material(face).rotate(x=20deg,y=38deg).offset(x=130mm)
    focus = [0.5,0.5]
    jewel = ellipsoid([23mm,9mm,23mm]).material(red)
        .behind(port_cover,focus,6mm,bake=true).detail()
    socket = cylinder(41mm,10mm).material(blue)
        .behind(port_cover,focus,30mm,bake=true).detail()
"##;

#[test]
fn rigid_detail_bakes_once_on_a_curved_material_without_mutating_other_lods() {
    let asset = parse(SOURCE).unwrap();
    let compiler = Compiler::new(&asset).unwrap();
    let near = compiler.lod(0).unwrap();
    let original = export::glb(&asset, &near).unwrap();
    let far = compiler.lod(2).unwrap();
    assert!(
        near.parts.contains_key("jewel") && compiler.lod(1).unwrap().parts.contains_key("socket")
    );
    assert!(!far.parts.contains_key("jewel") && !far.parts.contains_key("socket"));
    let bake = far
        .checks
        .iter()
        .find(|c| c["baked_into"] == "port_floor")
        .unwrap();
    assert!(bake["covered_texels"].as_u64().unwrap() > 500);
    for id in ["jewel", "socket"] {
        assert_eq!(
            bake["source_triangles"][id],
            near.parts[id].mesh.triangles.len()
        );
    }
    assert!(original == export::glb(&asset, &compiler.lod(0).unwrap()).unwrap());
    assert!(
        export::glb(&asset, &far).unwrap()
            == export::glb(&asset, &compiler.lod(2).unwrap()).unwrap()
    );

    let dir = std::env::temp_dir().join(format!("mw-bake-{}", std::process::id()));
    export::write_textures(&asset, &far, &dir).unwrap();
    let pixel = |map: &str, x: usize, y: usize| {
        let data = fs::read(dir.join(format!("floor_{map}.png"))).unwrap();
        let mut reader = png::Decoder::new(&data[..]).read_info().unwrap();
        let mut v = vec![0; reader.output_buffer_size()];
        let frame = reader.next_frame(&mut v).unwrap();
        assert_eq!((frame.width, frame.height), (132, 132));
        let i = 4 * (y * 132 + x);
        [v[i], v[i + 1], v[i + 2]]
    };
    assert_eq!(pixel("basecolor", 66, 66), [240, 0, 0]);
    assert_eq!(pixel("basecolor", 80, 66), [0, 0, 240]);
    assert_eq!(pixel("basecolor", 90, 66), [6, 21, 36]);
    assert_eq!(pixel("emissive", 66, 66), [170, 0, 34]);
    assert_eq!(pixel("emissive", 66, 20), [0, 255, 0]);
    assert_eq!(pixel("orm", 80, 66), [255, 204, 89]);
    assert!(pixel("normal", 72, 66)[0] > 140);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ambiguous_receiver_and_inappropriate_mount_fail_with_feedback() {
    for (from, to, needle) in [
        ("material(face)", "material(floor)", "shared"),
        (",floor=floor", "", "generated floor"),
        ("material(red)", "material(glass)", "transmissive"),
        (".detail()", "", "detail"),
    ] {
        let asset = parse(&SOURCE.replace(from, to)).unwrap();
        let error = compile(&asset, 2).err().unwrap();
        assert!(error.contains("E423") && error.contains(needle), "{error}");
    }
}

#[test]
fn pocket_too_shallow_is_rejected_before_baking() {
    let asset = parse(&SOURCE.replace("30mm,bake", "55mm,bake")).unwrap();
    let compiler = Compiler::new(&asset).unwrap();
    for lod in 0..=2 {
        let e = compiler.lod(lod).err().unwrap();
        assert!(
            e.contains("E424") && e.contains("socket") && e.contains("port_floor"),
            "{e}"
        );
    }
}

#[test]
fn supersampled_overlapping_details_filter_in_linear_light_and_cast_local_ao() {
    let source = SOURCE.replacen("bake=true", "bake=true,samples=4,ao_radius=28mm", 1);
    let asset = parse(&source).unwrap();
    let far = compile(&asset, 2).unwrap();
    let bake = far
        .checks
        .iter()
        .find(|c| c["baked_into"] == "port_floor")
        .unwrap();
    assert_eq!(bake["samples_per_texel"], 4);
    assert_eq!(bake["ao_rays_per_sample"], 16);
    assert_eq!(bake["ao_radius_mm"], 28.);
    let dir = std::env::temp_dir().join(format!("mw-bake-sampled-{}", std::process::id()));
    export::write_textures(&asset, &far, &dir).unwrap();
    let read = |map: &str| {
        let data = fs::read(dir.join(format!("floor_{map}.png"))).unwrap();
        let mut reader = png::Decoder::new(&data[..]).read_info().unwrap();
        let mut v = vec![0; reader.output_buffer_size()];
        reader.next_frame(&mut v).unwrap();
        v
    };
    let color = read("basecolor");
    let orm = read("orm");
    // Pure red and blue pixels agree with the baseline. At the overlap a
    // half-covered red jewel over blue resolves to ~176, not a byte average.
    assert_eq!(&color[4 * (66 * 132 + 66)..][..3], &[240, 0, 0]);
    assert!(
        color
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| (175..=178).contains(&p[0]) && (175..=178).contains(&p[2]) && p[1] == 0)
    );
    // AO also reaches the exposed floor near the base, without changing
    // the packed roughness and metallic of unaffected texels.
    assert!(
        color
            .as_chunks::<4>()
            .0
            .iter()
            .zip(orm.as_chunks::<4>().0.iter())
            .any(|(c, p)| c[..3] == [6, 21, 36] && p[0] < 250 && p[1] == 128 && p[2] == 0)
    );
    assert_eq!(&orm[4 * (66 * 132 + 114)..][..3], &[255, 128, 0]);
    assert!(
        export::glb(&asset, &far).unwrap()
            == export::glb(&asset, &compile(&asset, 2).unwrap()).unwrap()
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_or_conflicting_bake_options_are_rejected() {
    for opt in [
        "bake=true,samples=3",
        "bake=true,ao_radius=-2mm",
        "bake=false,samples=4",
    ] {
        let asset = parse(&SOURCE.replace("bake=true", opt)).unwrap();
        let error = compile(&asset, 0).err().unwrap();
        assert!(error.contains("E423"), "{error}");
    }
    let source = SOURCE
        .replace("6mm,bake=true", "6mm,bake=true,samples=4")
        .replace("30mm,bake=true", "30mm,bake=true,samples=16");
    let asset = parse(&source).unwrap();
    let error = compile(&asset, 2).err().unwrap();
    assert!(error.contains("per receiver"), "{error}");
}

#[test]
fn rotated_tiled_receivers_are_unwrapped_once_at_the_baked_lod() {
    let source = SOURCE
        .replace(
            "resolution=128",
            "resolution=128,tile=[210mm,135mm],orientation=32deg",
        )
        .replace("bake=true", "bake=true,samples=16");
    let asset = parse(&source).unwrap();
    let scene = compile(&asset, 2).unwrap();
    let floor = &scene.parts["port_floor"].mesh;
    assert!(
        floor
            .uv
            .iter()
            .flatten()
            .all(|v| v.min_element() >= -1e-6 && v.max_element() <= 1. + 1e-6)
    );
    let bake = scene
        .checks
        .iter()
        .find(|c| c["baked_into"] == "port_floor")
        .unwrap();
    assert!(bake["covered_texels"].as_u64().unwrap() > 200, "{bake}");
}

#[test]
fn warm_bake_reuses_maps_and_final_chart_and_invalidates_changed_sources() {
    let source = SOURCE
        .replace(
            "resolution=128",
            "resolution=128,tile=[210mm,135mm],orientation=32deg",
        )
        .replace("bake=true", "bake=true,samples=4,ao_radius=18mm");
    let asset = parse(&source).unwrap();
    let mut cache = meshwright::CompileCache::default();
    let cold = cache.compile(&asset, 2).unwrap();
    let original = export::glb(&asset, &cold).unwrap();
    assert_eq!(cache.reused_bakes(), 0);
    for _ in 0..2 {
        let warm = cache.compile(&asset, 2).unwrap();
        assert_eq!(cache.reused_bakes(), 1);
        assert!(std::sync::Arc::ptr_eq(
            &cold.parts["port_floor"].mesh,
            &warm.parts["port_floor"].mesh
        ));
        assert_eq!(warm.checks, cold.checks);
        assert!(original == export::glb(&asset, &warm).unwrap());
    }
    let edited = parse(&source.replace("23mm,9mm,23mm", "27mm,9mm,27mm")).unwrap();
    let updated = cache.compile(&edited, 2).unwrap();
    assert_eq!(cache.reused_bakes(), 0);
    let bytes = export::glb(&edited, &updated).unwrap();
    assert!(original != bytes);
    assert!(export::glb(&edited, &compile(&edited, 2).unwrap()).unwrap() == bytes);
    let repainted = parse(&source.replace("#F00000", "#11DF72")).unwrap();
    let _ = cache.compile(&asset, 2).unwrap();
    let recolored = cache.compile(&repainted, 2).unwrap();
    assert_eq!(cache.reused_bakes(), 0);
    assert!(original != export::glb(&repainted, &recolored).unwrap());
    // Removing a contributor leaves all remaining IDs clean.
    let reduced = parse(source.split("    socket =").next().unwrap()).unwrap();
    let _ = cache.compile(&asset, 2).unwrap();
    let one = cache.compile(&reduced, 2).unwrap();
    assert_eq!(cache.reused_bakes(), 0);
    assert!(
        export::glb(&reduced, &one).unwrap()
            == export::glb(&reduced, &compile(&reduced, 2).unwrap()).unwrap()
    );
}

#[test]
fn cached_mounts_revalidate_receiver_ownership_and_floor_clearance() {
    let asset = parse(SOURCE).unwrap();
    let mut cache = meshwright::CompileCache::default();
    for (text, code) in [
        (
            format!("{SOURCE}    extra = box(1,1,1).material(floor)\n"),
            "E423",
        ),
        (SOURCE.replace("depth=50mm", "depth=40mm"), "E424"),
    ] {
        cache.compile(&asset, 2).unwrap();
        cache.compile(&asset, 2).unwrap();
        assert_eq!(cache.reused_bakes(), 1);
        let invalid = parse(&text).unwrap();
        let err = cache.compile(&invalid, 2).err().unwrap();
        assert!(err.contains(code), "{err}");
    }
}
