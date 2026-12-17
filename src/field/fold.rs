//! Native acceptance fixture. Protect actual surface samples, since a local
//! edit can renumber every triangle following the eyelid.
use crate::{Scene, compile, parse_for_pick, render};
use glam::Vec3;
use serde_json::Value;

fn rgb(png: &[u8]) -> Vec<u8> {
    let mut reader = png::Decoder::new(png).read_info().unwrap();
    let mut bytes = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut bytes).unwrap();
    assert_eq!(info.color_type, png::ColorType::Rgb);
    bytes
}
fn id(scene: &Scene, name: &str) -> [u8; 3] {
    let hex = render::id_hex(scene.parts.keys().position(|k| k == name).unwrap());
    std::array::from_fn(|i| u8::from_str_radix(&hex[1 + 2 * i..3 + 2 * i], 16).unwrap())
}
fn check_control(hit: &Value, name: &str, unit: &str) {
    assert_eq!(hit["id"], "skin");
    let best = &hit["design"]["authored"]["controls"][0];
    assert_eq!(best["name"], name, "{}", hit["design"]);
    assert_eq!(hit["design"]["field"]["active_controls"][0], name);
    assert!(best["expression"].as_str().unwrap().ends_with(unit));
    assert!(
        best["source"]
            .as_str()
            .unwrap()
            .contains("ScottishFoldNative.mesh")
    );
}

// Zero the entire face pigment operator, leaving the mapping and all other
// coat expressions untouched. Test actual sampled vertices on both surfaces.
fn check_face_mask(src: &str, scene: &Scene) {
    let mute = src.replace(
        "    fn mask(x,y,z):",
        "    fn mask(x,y,z)=0\n    fn original_mask(x,y,z):",
    );
    let asset = crate::parse(&mute).unwrap();
    let paint = asset.materials["silver"].paint.as_ref().unwrap();
    let crate::appearance::Channel::Field(program) = &paint.r else {
        panic!("expected a spatial coat")
    };
    let mesh = &scene.parts["skin"].mesh;
    let (sn, cs) = 15f32.to_radians().sin_cos();
    let (mut rear, mut front) = (0, 0);
    for (&p, base) in mesh.points.iter().zip(&mesh.fields.paint) {
        if p.y < 0.28 {
            continue;
        }
        let w = p.x * sn + (p.z - 0.085) * cs;
        let changed = (program.eval(p.x as f64, p.y as f64, p.z as f64) as f32).clamp(0., 1.);
        if w < 0. {
            rear += 1;
            assert_eq!(base.x, changed, "face mask leaked at {p}");
        } else if w > 0.04 && (base.x - changed).abs() > 0.05 {
            front += 1;
        }
    }
    eprintln!("Face pigment muted, rear unchanged {rear}, front changed {front}");
    assert!(rear > 500 && front > 500);
}

#[test]
fn fold_one_mm_lid_edit_preserves_distant_geometry_appearance_and_picks() {
    let file =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/ScottishFoldNative.mesh");
    let src = std::fs::read_to_string(&file).unwrap();
    let (a, t) = parse_for_pick(&src, Some(&file)).unwrap();
    let (b, _) = parse_for_pick(
        &src.replace("upper_left = 0mm", "upper_left = 1mm"),
        Some(&file),
    )
    .unwrap();
    let old = compile(&a, 0).unwrap();
    let new = compile(&b, 0).unwrap();
    check_face_mask(&src, &old);
    let mut face = render::capture_view(&old, 640, 15., 0.).unwrap();
    face.target = Vec3::new(0., 0.304, 0.085);
    face.position = face.target + Vec3::new(15f32.to_radians().sin(), 0., 15f32.to_radians().cos());
    face.span = 0.1;
    let before = rgb(&render::render_view(&a, &old, &face, "ids").unwrap());
    let after = rgb(&render::render_view(&b, &new, &face, "ids").unwrap());
    let mask = |image: &[u8], name: &str| {
        let color = id(&old, name);
        image
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (*p == color).then_some(i))
            .collect::<Vec<_>>()
    };
    let left = mask(&before, "eye_L");
    let edited = mask(&after, "eye_L");
    let right = mask(&before, "eye_R");
    eprintln!(
        "Matched IDs at 640px: left {} -> {}, right {}",
        left.len(),
        edited.len(),
        right.len()
    );
    assert!(edited.len() > 500 && edited.len() < left.len());
    assert!(right.len() > 500 && right == mask(&after, "eye_R"));
    let x = left.iter().map(|i| i % face.width).sum::<usize>() / left.len();
    let y = left.iter().find(|i| **i % face.width == x).unwrap() / face.width - 3;
    let mut lid = render::pick_view(&a, &old, [x, y], &face).unwrap();
    t.annotate(&old, &mut lid);
    eprintln!("Upper pick [{x},{y}] at {}", lid["position"]);
    check_control(&lid, "upper_left", "mm");
    for name in ["eye_L", "eye_R"] {
        let first = &old.parts[name].mesh;
        let second = &new.parts[name].mesh;
        assert!(
            first.points == second.points
                && first.triangles == second.triangles
                && first.fields.paint == second.fields.paint
        );
    }
    let protected = |scene: &Scene, region: fn(Vec3) -> bool| {
        let m = &scene.parts["skin"].mesh;
        m.points
            .iter()
            .copied()
            .zip(m.fields.paint.iter().copied())
            .filter(|(p, _)| region(*p))
            .collect::<Vec<_>>()
    };
    for (name, region) in [
        (
            "lower left lid",
            (|p: Vec3| p.x > 0.02 && p.x < 0.06 && p.z > 0.12 && p.y > 0.29 && p.y < 0.3)
                as fn(Vec3) -> bool,
        ),
        ("right eye", |p| p.x < 0. && p.z > 0.12 && p.y > 0.28),
        ("tail", |p| p.z < -0.16 || p.x > 0.1 && p.y < 0.05),
        ("paws", |p| p.y < 0.05 && p.x.abs() < 0.08 && p.z > 0.),
    ] {
        let baseline = protected(&old, region);
        let candidate = protected(&new, region);
        eprintln!("{name}: {} protected samples", baseline.len());
        assert!(!baseline.is_empty());
        assert_eq!(baseline.len(), candidate.len());
        if name == "lower left lid" {
            // Fairing spans two lattice rings. Adjacent vertices must stay
            // within 0.1 micrometre, even at the edge of the edit mask.
            let mut distance = 0f32;
            let mut paint = 0f32;
            for ((p, a), (q, b)) in baseline.iter().zip(&candidate) {
                distance = distance.max(p.distance(*q));
                paint = paint.max(a.distance(*b));
            }
            eprintln!("Lower lid peak motion {distance}m, peak paint delta {paint}");
            assert!(distance <= 1e-7 && paint <= 1e-5);
        } else {
            assert!(baseline == candidate, "{name} moved or changed colour");
        }
    }
    let mut tail = render::capture_view(&old, 320, 0., 0.).unwrap();
    tail.target = Vec3::new(0.091, 0.014, 0.076);
    tail.position = tail.target + Vec3::Z;
    tail.span = 0.1;
    let mut tip = render::pick_view(&a, &old, [160, 160], &tail).unwrap();
    t.annotate(&old, &mut tip);
    eprintln!("Tip pick at {}", tip["position"]);
    check_control(&tip, "tail_tip", "mm");
    for mode in ["albedo", "clay"] {
        let base = render::render_view(&a, &old, &tail, mode).unwrap();
        let change = render::render_view(&b, &new, &tail, mode).unwrap();
        assert!(base == change, "tail {mode} PNG changed");
    }
}
