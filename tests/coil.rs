use glam::Vec3;
use meshwright::{
    compile, export, parse,
    spec::{Asset, Form},
};

fn source(args: &str) -> String {
    format!(
        r#"asset Cable:
    segments = 16
    plastic = material()
    turns = coil({args})
    cable = profile_sweep(turns, [[0,[2mm,2mm]],[1,[2mm,2mm]]]).material(plastic)"#
    )
}
fn path(asset: &Asset) -> &[Vec3] {
    let Form::ProfileSweep(s) = &asset.parts[0].form else {
        unreachable!()
    };
    &s.path
}
#[test]
fn forty_four_turns_are_one_solid_at_every_lod() {
    let a = parse(&source(
        "[[0,0,0],[0,0,237.6mm]],6.65mm,5.4mm,leads=[15mm,24mm],tolerance=0.06mm",
    ))
    .unwrap();
    let pts = path(&a);
    assert!(pts.len() > 1000 && pts.len() < 1400);
    let helix = &pts[3..pts.len() - 3];
    assert!(helix[0].distance(Vec3::X * 0.00665) < 1e-7);
    assert!(
        helix
            .last()
            .unwrap()
            .distance(Vec3::new(0.00665, 0., 0.2376))
            < 1e-6
    );
    assert!((pts[0].distance(helix[0]) - 0.015).abs() < 1e-7);
    assert!((pts.last().unwrap().distance(*helix.last().unwrap()) - 0.024).abs() < 1e-7);
    for pair in helix.windows(2) {
        let q = (pair[0] + pair[1]) * 0.5;
        let error = 0.00665 - q.truncate().length();
        assert!((0. ..=0.00006001).contains(&error), "{error}");
        assert!(pair[0].z < pair[1].z);
    }
    let json: Asset = serde_json::from_value(serde_json::json!({
        "name":"Cable","segments":16,"materials":{"plastic":{"color":"#999999","roughness":0.5}},
        "parts":[{"id":"cable","material":"plastic","form":{"profile_sweep":{
            "path":pts, "sections":[[0,[0.002,0.002]],[1,[0.002,0.002]]]
        }}}]
    }))
    .unwrap();
    for lod in 0..=2 {
        let scene = compile(&a, lod).unwrap();
        export::glb(&a, &scene).unwrap();
        assert_eq!(
            scene.parts["cable"].mesh.points,
            compile(&json, lod).unwrap().parts["cable"].mesh.points
        );
    }
}
#[test]
fn bends_phase_and_handedness_follow_the_guide() {
    let a = parse(&source(
        "[[0,0,0],[0,0,25mm],[0,6mm,55mm],[0,22mm,80mm]],4mm,-8mm,phase=90deg,up=[1,0,0]",
    ))
    .unwrap();
    let pts = path(&a);
    assert!(pts[0].distance(Vec3::Y * 0.004) < 1e-7 && pts[1].x > 0.);
    let last = *pts.last().unwrap();
    let radial = last - Vec3::new(0., 0.022, 0.080);
    assert!((radial.length() - 0.004).abs() < 1e-7);
    assert!(radial.dot(Vec3::new(0., 16., 25.).normalize()).abs() < 1e-7);
    compile(&a, 0).unwrap();
}
#[test]
fn coils_reject_bad_guides_and_excess_samples() {
    for (args, message) in [
        ("[[0,0,0],[0,0,0]],1mm,1mm", "coincident"),
        ("[[0,0,0],[0,0,1]],1mm,0", "nonzero pitch"),
        ("[[0,0,0],[0,0,1]],1mm,1mm", "4096"),
        ("[[0,0,0],[0,0,1]],1mm,1mm,leads=[0,-1]", "nonnegative"),
        ("[[0,0,0],[0,0,1]],1mm,1mm,up=[0,0,1]", "nonparallel"),
    ] {
        let e = parse(&source(args)).err().unwrap();
        assert!(e.contains(message), "{e}");
    }
}

#[test]
fn curved_cable_in_the_guide_is_a_valid_solid() {
    let source = include_str!("../docs/profiles.md")
        .split("### Winding a cable")
        .nth(1)
        .unwrap()
        .split("```python")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let a = parse(source).unwrap();
    compile(&a, 0).unwrap();
}
