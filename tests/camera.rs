use glam::Vec3;
use meshwright::{camera::View, compile, parse, render};
use serde_json::{Value, json};
use std::{fs, process::Command};

const MODEL: &str = r##"asset Test:
    paint = material("#709797",0.3)
    block = box(1,1,1).material(paint)
    neighbor = cylinder(0.1,0.5).offset(x=0.8).material(paint)
"##;

fn view() -> View {
    serde_json::from_value(json!({"position":[0,0.5,2],"target":[0,0.5,0],"width":128,"fov":60}))
        .unwrap()
}
fn pixels(input: Vec<u8>) -> Vec<u8> {
    let mut reader = png::Decoder::new(input.as_slice()).read_info().unwrap();
    let mut data = vec![0; reader.output_buffer_size()];
    reader.next_frame(&mut data).unwrap();
    data
}
#[test]
fn crop_preserves_neighbours_depth_and_pixel_coordinates() {
    let asset = parse(MODEL).unwrap();
    let mut scene = compile(&asset, 0).unwrap();
    let mut v = view();
    let full = pixels(render::render_view(&asset, &scene, &v, "beauty").unwrap());
    v.crop = Some([41, 39, 80, 40]);
    let crop = pixels(render::render_view(&asset, &scene, &v, "beauty").unwrap());
    assert_eq!(crop.len(), 80 * 40 * 3);
    for row in 0..40 {
        let start = 3 * ((39 + row) * 128 + 41);
        assert_eq!(&crop[row * 240..(row + 1) * 240], &full[start..start + 240]);
    }
    let hit = render::pick_view(&asset, &scene, [33, 25], &v).unwrap();
    assert_eq!(hit["id"], "block");
    let xyz: Vec3 = serde_json::from_value(hit["position"].clone()).unwrap();
    assert!((xyz.z - 0.5).abs() < 0.00001);
    let expected = 10.5 * 1.5 * (30f32.to_radians().tan()) / 64.;
    assert!((xyz.x - expected).abs() < 0.00001);
    assert!(render::pick_view(&asset, &scene, [80, 4], &v).is_err());
    let isolated = render::pick_view(&asset, &scene, [67, 34], &v).unwrap();
    assert_eq!(isolated["id"], "neighbor");
    scene.parts.remove("block");
    assert_eq!(
        render::pick_view(&asset, &scene, [67, 34], &v).unwrap()["position"],
        isolated["position"]
    );
    v.exposure = 2.;
    assert_ne!(
        pixels(render::render_view(&asset, &scene, &v, "beauty").unwrap()),
        pixels(
            render::render_view(
                &asset,
                &scene,
                &View {
                    exposure: 0.,
                    ..v.clone()
                },
                "beauty"
            )
            .unwrap()
        )
    );
}

#[test]
fn perspective_interpolates_in_world_space_and_preserves_a_fixed_camera() {
    let asset = parse(MODEL).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let v = View {
        position: Vec3::new(0.9, 1.3, 1.9),
        ..view()
    };
    let hit = render::pick_view(&asset, &scene, [60, 62], &v).unwrap();
    assert_eq!(hit["id"], "block");
    let p: Vec3 = serde_json::from_value(hit["position"].clone()).unwrap();
    assert!((p.z - 0.5).abs() < 1e-5, "{p:?}");
    let captured = render::capture_view(&scene, 128, 34., 15.).unwrap();
    let hit = render::pick(&asset, &scene, [64, 64], 128, 34., 15.).unwrap();
    let replay = render::pick_view(&asset, &scene, [64, 64], &captured).unwrap();
    let a: Vec3 = serde_json::from_value(hit["position"].clone()).unwrap();
    let b: Vec3 = serde_json::from_value(replay["position"].clone()).unwrap();
    assert!(a.distance(b) < 1e-5);
    for pass in ["section", "silhouette", "zebra:30", "studio-reflections:90"] {
        let data = pixels(render::render_view(&asset, &scene, &v, pass).unwrap());
        assert_ne!(data.iter().min(), data.iter().max());
    }
}

#[test]
fn fitted_perspective_recovers_pose_and_optional_field_of_view() {
    let asset = parse(MODEL).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let mut points = vec![json!({"name":"center","anchor":"block.center","pixel":[64,64]})];
    for x in [-0.5, 0.5] {
        for y in [0., 1.] {
            for z in [-0.5, 0.5] {
                let s = 64. * 3f64.sqrt() / (2. - z);
                points.push(json!({"name":format!("{x},{y},{z}"),"world":[x,y,z],"pixel":[64.+x*s,64.+(0.5-y)*s]}))
            }
        }
    }
    let mut v = View {
        position: Vec3::new(0.22, 0.65, 2.1),
        target: Vec3::new(0.1, 0.6, 0.0),
        up: Vec3::new(0.1, 1., 0.),
        landmarks: serde_json::from_value(json!(points)).unwrap(),
        ..view()
    };
    for fit_fov in [false, true] {
        v.fit_fov = fit_fov;
        v.fov = if fit_fov { 48. } else { 60. };
        let (fitted, report) = v.fit(&scene).unwrap();
        assert!(report["fit"]["initial_rms_px"].as_f64().unwrap() > 3.);
        assert!(report["rms_px"].as_f64().unwrap() < 0.001, "{report}");
        assert!((fitted.fov - 60.).abs() < 0.001);
        assert!(fitted.position.distance(view().position) < 1e-5);
        assert!(report["fit"]["confidence"].is_string());
    }
    v.landmarks = vec![v.landmarks[0].clone(); 10];
    assert!(v.fit(&scene).err().unwrap().contains("ambiguous"));
    v.landmarks.clear();
    assert!(v.fit(&scene).is_err());
    v.position = v.target;
    assert!(v.validate().is_err());
    v = view();
    v.crop = Some([100, 0, 29, 1]);
    assert!(v.validate().is_err());
    v = view();
    v.position.z = 0.1;
    assert!(
        render::render_view(&asset, &scene, &v, "clay")
            .unwrap_err()
            .contains("camera plane")
    );
}

#[test]
fn cli_fits_saved_motor_view_and_compares_lods() {
    let dir = std::env::temp_dir().join(format!("mw-view-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let run = |cmd: &str, args: &[&str]| -> Value {
        let out = Command::new(env!("CARGO_BIN_EXE_meshwright"))
            .arg(cmd)
            .arg("examples/motor.mesh")
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let path = dir.join("fitted.json");
    let fitted = path.to_str().unwrap();
    let report = run("fit-camera", &["examples/views/motor.json", fitted]);
    assert!(report["rms_px"].as_f64().unwrap() < 0.1, "{report}");
    let mut camera = View::read(fitted).unwrap();
    camera.width = 128;
    camera.landmarks.clear();
    camera.save(fitted).unwrap();
    let png = dir.join("mask.png");
    let mask = png.to_str().unwrap();
    run("render", &[mask, "--view", fitted, "silhouette"]);
    let same = run("compare", &[fitted, mask]);
    assert_eq!(same["silhouette"]["iou"], 1.);
    assert_eq!(same["silhouette"]["rms_px"], 0.);
    let coarse = run("compare", &[fitted, mask, "--lod", "2"]);
    assert_eq!(coarse["lod"], 2);
    assert!(coarse["silhouette"]["iou"].as_f64().unwrap() > 0.9);
    assert_eq!(
        run("pick", &["64", "64", "--view", fitted, "--lod", "1"])["hit"],
        true
    );
    camera.target.x += 0.08;
    camera.save(fitted).unwrap();
    let changed = run("compare", &[fitted, mask]);
    assert!(changed["silhouette"]["rms_px"].as_f64().unwrap() > 1.);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn interior_orthographic_pick_excludes_geometry_behind_the_eye_when_requested() {
    let source = format!("{MODEL}    behind = box(1,1,1).offset(z=3).material(paint)\n");
    let asset = parse(&source).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let mut camera = view();
    camera.projection = meshwright::camera::Projection::Orthographic;
    let hit = |v: &View| render::pick_view(&asset, &scene, [64, 64], v).unwrap();
    assert_eq!(hit(&camera)["id"], "behind");
    camera.clip_at_eye = true;
    assert_eq!(hit(&camera)["id"], "block");
}
