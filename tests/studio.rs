use meshwright::{compile, parse, render::studio::render};
use std::fs;

const ASSET: &str = r##"asset Lamp:
    black = material("#050505",0.35)
    lens = material("#FFFFFF",0.07,transmission=1,ior=1.5)
    red = material("#050505",0.35,emissive="#FF0A01")
    bezel = box(1,1,0.12,0.04).material(black)
    light = box(0.7,0.7,0.05).offset(y=0.15,z=0.082).material(red)
    glass = box(0.8,0.8,0.05).offset(y=0.1,z=0.135).material(lens)
"##;

fn shot(src: &str, options: &str) -> Vec<u8> {
    let a = parse(src).unwrap();
    let scene = compile(&a, 0).unwrap();
    let args: Vec<_> = options.split_whitespace().map(str::to_owned).collect();
    render(&a, &scene, &args).unwrap()
}

fn decode(data: &[u8]) -> (usize, usize, Vec<u8>) {
    let mut reader = png::Decoder::new(data).read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).unwrap();
    (info.width as usize, info.height as usize, pixels)
}

#[test]
fn preset_image_has_repeatable_coverage_and_emits_through_lens() {
    let options = "product --angle 0 0 --width 80 --samples 3 --transparent";
    let image = shot(ASSET, options);
    assert_eq!(image, shot(ASSET, options));
    let (w, h, bytes) = decode(&image);
    assert_eq!((w, h, bytes.len()), (80, 64, 80 * 64 * 4));
    assert_eq!(&bytes[..4], &[0, 0, 0, 0]);
    assert!(
        bytes
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[3] > 0 && p[3] < 255)
    );
    let i = (h / 2 * w + w / 2) * 4;
    assert!(
        bytes[i] > 180 && bytes[i + 1] < 90 && bytes[i + 3] == 255,
        "{:?}",
        &bytes[i..i + 4]
    );
    let hidden = ASSET.replace("transmission=1", "transmission=0");
    let (_, _, off) = decode(&shot(&hidden, options));
    assert!(off[i + 1] > 120);
}

#[test]
fn same_rays_for_both_source_formats() {
    let json = r##"{"name":"Object","materials":{"mat":{"color":"#9AF0BC","roughness":0.4}},"parts":[{"id":"case","material":"mat","form":{"box":{"width":1,"depth":1,"height":1}}}]}"##;
    let mesh =
        "asset Object:\n    mat = material(\"#9AF0BC\",0.4)\n    case = box(1,1,1).material(mat)\n";
    for rig in ["softbox", "automotive", "outdoor"] {
        let options = format!("{rig} --width 64 --angle 30 90 --samples 1 --aperture 0.02");
        assert_eq!(shot(mesh, &options), shot(json, &options));
    }
}

#[test]
fn rescale_saved_crop_and_validate_options() {
    let a = parse(ASSET).unwrap();
    let scene = compile(&a, 0).unwrap();
    let path = std::env::temp_dir().join(format!("mw-shot-{}.json", std::process::id()));
    let mut view = meshwright::render::capture_view(&scene, 96, 0., 0.).unwrap();
    view.crop = Some([24, 32, 48, 32]);
    view.save(path.to_str().unwrap()).unwrap();
    let mut args = vec![
        "outdoor".to_string(),
        "--samples".into(),
        "1".into(),
        "--view".into(),
        path.display().to_string(),
        "--width".into(),
        "192".into(),
    ];
    let (w, h, bytes) = decode(&render(&a, &scene, &args).unwrap());
    assert_eq!((w, h, bytes.len()), (96, 64, 96 * 64 * 3));
    args.extend(["--angle".into(), "0".into(), "0".into()]);
    assert!(render(&a, &scene, &args).is_err());
    fs::remove_file(path).unwrap();
    for invalid in [
        "",
        "strange",
        "product --width 0",
        "product --samples 0",
        "softbox --angle 0",
        "outdoor --angle 0 128",
        "automotive --aperture NaN",
        "product --unknown",
    ] {
        let args: Vec<_> = invalid.split_whitespace().map(str::to_owned).collect();
        assert!(render(&a, &scene, &args).is_err(), "{invalid}");
    }
}

#[test]
fn actual_volume_moves_a_marker_and_filters_transmission() {
    // A red strip behind a parallel sheet shifts laterally under oblique
    // viewing. Its center stays in place under a face-on view.
    let src = r##"asset Marker:
    lens = material("#FFFFFF",0.02,transmission=1,ior=1.5)
    red = material("#010101",0.4,emissive="#FF0101")
    ink = material("#010101",0.9)
    backing = box(1,1,0.02).offset(z=-0.08).material(ink)
    line = box(0.08,0.72,0.02).offset(y=0.14,z=-0.04).material(red)
    pane = box(1.0,1.0,0.21).offset(z=0.12).material(lens)"##;
    let solid = src.replace("ior=1.5", "ior=1.5,thickness=0.21");
    let sample = |text: &str, angle: &str| {
        let opts =
            format!("product --width 144 --angle {angle} 0 --samples 3 --bounces 0 --indirect 0");
        let (w, h, bytes) = decode(&shot(text, &opts));
        let row = &bytes[(h / 2 * w) * 3..(h / 2 * w + w) * 3];
        let mut sum = 0.;
        let mut center = 0.;
        for (x, rgb) in row.as_chunks::<3>().0.iter().enumerate() {
            let v = rgb[0].saturating_sub(rgb[1]).saturating_sub(32) as f32;
            center += x as f32 * v;
            sum += v;
        }
        (center / sum.max(1.), sum)
    };
    let front = sample(src, "0");
    assert!(front.1 > 200.);
    assert!((sample(&solid, "0").0 - front.0).abs() < 0.5);
    let shifted = sample(&solid, "45");
    assert!(shifted.1 > 200.);
    assert!((shifted.0 - sample(src, "45").0).abs() > 3.);
    let tinted = solid.replace(
        "thickness=0.21",
        r##"thickness=0.21,tint="#00CCFF",attenuation_distance=0.1"##,
    );
    assert!(sample(&tinted, "45").1 < 0.2 * shifted.1);
}

#[test]
fn repeated_reflections_and_indirect_color_change_the_image() {
    // Two polished surfaces meeting at a right angle.
    let src = r##"asset Mirrors:
    silver = material("#F0F0F0",0.04,0.82)
    red = material("#DD1100",0.5,emissive="#FF1000")
    floor = box(1,0.02,1).material(silver)
    wall = box(1,1,0.02).offset(y=0.02,z=-0.49).material(silver)
    insert = box(0.2,0.3,0.2).offset(y=0.021,z=-0.32).material(red)"##;
    let draw = |bounces: usize, indirect: f32| {
        shot(
            src,
            &format!(
                "softbox --width 72 --angle 20 24 --samples 2 --bounces {bounces} --indirect {indirect}"
            ),
        )
    };
    let first = draw(1, 0.);
    let second = draw(2, 0.);
    assert!(first != second);
    assert_eq!(second, draw(2, 0.));
    assert!(draw(2, 1.) != second);
    let asset = parse(src).unwrap();
    let scene = compile(&asset, 0).unwrap();
    for invalid in [
        "product --bounces 7",
        "product --indirect NaN",
        "product --indirect -0.5",
    ] {
        let args = invalid
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        assert!(render(&asset, &scene, &args).is_err());
    }
}

#[test]
fn studio_controls_are_separate_from_authored_materials_and_camera() {
    let source = r##"asset Surface:
    plastic = material("#947C66",0.48,finish="molded",grain=0.25,resolution=64)
    housing = box(1,1,1,0.12).material(plastic)
"##;
    let asset = parse(source).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let photograph = |options: &str| {
        let args = format!("product --angle 20 12 --width 72 --samples 3 {options}")
            .split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        render(&asset, &scene, &args).unwrap()
    };
    let original = photograph("");
    let backdrop = photograph("--backdrop #27457A");
    assert_eq!(&decode(&backdrop).2[..3], &[0x27, 0x45, 0x7a]);
    for option in [
        "--exposure 1",
        "--light 1 1 0",
        "--light-size 0",
        "--light-power 0",
        "--grain 0",
    ] {
        assert_ne!(original, photograph(option), "{option}");
    }
    let lights = "--softbox 0 0 1 0.3 0.6";
    assert_ne!(original, photograph(lights));
    assert_ne!(
        photograph(lights),
        photograph(&format!("{lights} --softbox 1 0 0 0.5 0.5"))
    );
    assert_eq!(
        original,
        photograph("--grain 1 --light-power 1 --light-size 0.5 --exposure 0")
    );
    let motor = meshwright::parse_file("examples/motor.mesh").unwrap();
    let assembly = compile(&motor, 0).unwrap();
    let view = |focus: &str| {
        let args = format!("product --view examples/views/motor.json --aperture 0.04 --samples 3 --width 80 {focus}")
            .split_whitespace().map(str::to_owned).collect::<Vec<_>>();
        render(&motor, &assembly, &args).unwrap()
    };
    assert_ne!(view("--focus 1.05"), view("--focus 0.3"));
}

#[test]
fn studio_rejects_bad_lens_light_and_background_values() {
    let asset = parse(ASSET).unwrap();
    let scene = compile(&asset, 0).unwrap();
    for invalid in [
        "--grain -0.5",
        "--grain NaN",
        "--light 0 0 0",
        "--softbox 0 1 0 1",
        "--softbox 1 0 1 NaN 0.6",
        "--softbox 0 1 0 1 -2",
        "--light-size 5",
        "--light-power inf",
        "--exposure 17",
        "--focus 2",
        "--aperture 0.01 --focus 0",
        "--backdrop #abcdef --transparent",
        "--backdrop #zxcvbn",
        "--backdrop #123",
    ] {
        let args: Vec<_> = format!("product --samples 1 --width 64 {invalid}")
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        assert!(render(&asset, &scene, &args).is_err(), "{invalid}");
    }
}
