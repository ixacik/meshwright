use meshwright::{CompileCache, Scene, compile, parse, parse_file, warnings};
use serde_json::json;

fn build(text: &str) -> Result<Scene, String> {
    compile(&parse(text)?, 0)
}

fn fixture() -> String {
    let component = include_str!("../examples/components/coachwork.mesh");
    include_str!("../examples/CoachworkStudy.mesh").replace(
        "include \"components/coachwork.mesh\"",
        &component.replace('\n', "\n    "),
    )
}

#[test]
fn mounting_a_rigid_part_passes_but_distorting_a_landmark_fails() {
    let source = r#"asset Rigid:
    m=material()
    badge=box(20mm,6mm,10mm).rotate(z=77deg).offset(x=12mm).material(m)
        .rigid(.01mm,landmarks=[[-10mm,0,-5mm],[10mm,0,-5mm],[10mm,6mm,5mm]])"#;
    let mut cache = CompileCache::default();
    let scene = cache.compile(&parse(source).unwrap(), 0).unwrap();
    let check = &scene.checks[0];
    assert_eq!(check["rigid"], "badge");
    assert_eq!(check["samples"], 3);
    assert_eq!(check["max_change_mm"], 0.);
    let bent = source.replace(".rotate", r#".refine(2).bend(30deg,"x").rotate"#);
    let error = cache.compile(&parse(&bent).unwrap(), 0).err().unwrap();
    assert!(
        error.contains("E429") && error.contains("worst_pair_local_m"),
        "{error}"
    );
    let duplicate = source.replace("[10mm,0,-5mm]", "[-10mm,0,-5mm]");
    assert!(
        build(&duplicate)
            .err()
            .unwrap()
            .contains("distinct vertices")
    );
}

#[test]
fn automatic_guard_catches_even_a_local_conform_after_refinement() {
    // All eight original box corners rest on the same flat support.
    let text = r#"asset Fit:
    m=material()
    trim=box(.8,.02,.3).refine(3).conform([low,high],smooth=.1,clearance=3mm).material(m).rigid()
    low=box(1,.1,1).material(m)
    high=box(.35,.16,1).material(m)"#;
    assert!(build(text).err().unwrap().contains("E429"));
    build(&text.replace(".16,1", ".1,1")).unwrap();
}

fn check_lamp(scene: &Scene) {
    for (name, part) in &scene.parts {
        if name.starts_with("rear_") {
            for id in ["lamp_cover", "lamp_wall", "lamp_floor"] {
                assert!(
                    !meshwright::surfaces_touch(part, &scene.parts[id]),
                    "{name} hits {id}"
                );
            }
        }
    }
}

#[test]
fn roof_and_haunch_edits_keep_the_quadratic_glass_and_lamp_pitch() {
    let original = parse_file("examples/CoachworkStudy.mesh").unwrap();
    let mut cache = CompileCache::default();
    let rest = cache.compile(&original, 0).unwrap();
    check_lamp(&rest);
    for (from, to) in [
        ("roof = 14mm", "roof = 23mm"),
        ("haunch = 24mm", "haunch = 36mm"),
        ("vent = .08", "vent = .14"),
    ] {
        let text = fixture().replace(from, to);
        let asset = parse(&text).unwrap();
        let s = cache.compile(&asset, 0).unwrap();
        check_lamp(&s);
        let report = warnings::audit(&asset, &s, 0, false);
        assert_eq!(report["ok"], true, "{report}");
        assert_ne!(s.parts["body"].mesh.points, rest.parts["body"].mesh.points);
        for id in ["window_cover", "window_seal", "window_wall"] {
            assert_eq!(s.parts[id].frame.p, rest.parts[id].frame.p, "{from}: {id}");
            assert_eq!(s.parts[id].frame.q, rest.parts[id].frame.q, "{from}: {id}");
            assert_eq!(
                s.parts[id].mesh.points, rest.parts[id].mesh.points,
                "{from}: {id}"
            );
        }
        // Compare the measured gap between glass and seal after retessellation.
        // Matching control points alone would miss a displaced mounting frame.
        let window = s.checks.iter().find(|c| c["region"] == "window").unwrap();
        let original_window = rest
            .checks
            .iter()
            .find(|c| c["region"] == "window")
            .unwrap();
        let gap = window["seal_clearance_mm"].as_f64().unwrap();
        assert!(
            (gap - window["target_clearance_mm"].as_f64().unwrap()).abs() < 0.05,
            "{window}"
        );
        for field in ["seal_clearance_mm", "min_thickness_mm", "signed_flush_mm"] {
            assert_eq!(window[field], original_window[field], "{from}: {field}");
        }
        let pane = &window["pane"];
        assert!(pane["max_outline_knot_error_mm"].as_f64().unwrap() < 0.001);
        assert!(
            pane["max_facet_reflection_error_deg"]
                .as_f64()
                .unwrap()
                .is_finite()
        );
        assert!(
            (pane["center_section_curvature_per_m"][0].as_f64().unwrap()
                - 0.018 / 0.282f64.powi(2))
            .abs()
                < 0.001
        );
        assert!(!s.parts["outlet_wall"].mesh.triangles.is_empty());
        let a = s.anchor("rear_led_0.center").unwrap().p;
        let b = s.anchor("rear_led_2.center").unwrap().p;
        assert!((a.distance(b) - 0.152).abs() < 1e-6);
        if from.starts_with("haunch") {
            assert!(a.distance(rest.anchor("rear_led_0.center").unwrap().p) > 0.001);
        }
    }
    let shifted = parse(&fixture().replace("vent = .08", "vent = .17")).unwrap();
    let seat = warnings::audit(&shifted, &compile(&shifted, 0).unwrap(), 0, false);
    assert_eq!(seat["failed_fits"], 1, "{seat}");
    let cut = fixture().replace("vent = .08", "vent = .19");
    let err = build(&cut).err().unwrap();
    assert!(
        err.contains("badge") && err.contains("opening") && err.contains("body.surface("),
        "{err}"
    );
}

#[test]
fn a_bad_pane_cannot_silently_fold_the_transition() {
    for (from, to) in [
        ("282mm", "-282mm"),
        ("282mm", "500mm"),
        (".14,.15", ".01,.01"),
    ] {
        let error = build(&fixture().replace(from, to)).err().unwrap();
        assert!(error.contains("E430"), "{error}");
    }
}

#[test]
fn polish_smooths_a_peak_without_touching_a_protected_strip_or_boundary() {
    let text = r#"asset Polish:
    m=material()
    p=patch([[[0,0,0],[1,0,0]],[[0,1,0],[1,1,0]]],[0,0,-.01],resolution=[20,20])
        .inflate([.5,.5],[.13,.13],.025)
        .inflate([.7,.5],[.12,.12],.02)
        .material(m)"#;
    let old = build(text).unwrap();
    let new = build(&format!(
        "{text}.polish([.5,.5],[.7,.7],protect=[[[.65,.4],[.75,.6]]])"
    ))
    .unwrap();
    for q in ["0,.5", ".05,.5", ".7,.5"] {
        let id = format!("p.surface({q})");
        assert_eq!(old.anchor(&id).unwrap().p, new.anchor(&id).unwrap().p);
    }
    assert!(
        new.anchor("p.surface(.5,.5)").unwrap().p.z < old.anchor("p.surface(.5,.5)").unwrap().p.z
    );
}

#[test]
fn json_describes_the_same_three_operations() {
    let model = json!({"name":"Pane","materials":{"m":{"color":"#333333","roughness":0.2}},
        "parts":[{"id":"panel","material":"m","form":{"patch":{
            "rows":[[[0,0,0],[1,0,0]],[[0,1,0],[1,1,0]]],"back":[0,0,-0.002],"resolution":[40,40],
            "features":[{"polish":{"center":[0.5,0.5],"radii":[0.2,0.2]}}]}},
            "regions":[{"name":"glass","outline":[[0.3,0.3],[0.7,0.3],[0.7,0.7],[0.3,0.7]],
                "depth":0.04,"thickness":0.003,"cover":"m","wall":"m","floor":"m","lip":0.01,"rim":"m",
                "pane":{"center":[0.5,0.5,0.01],"half_u":[0.2,0,0],"half_v":[0,0.2,0],"transition":[0.2,0.2]}}]},
            {"id":"badge","material":"m","form":{"box":{"width":0.1,"depth":0.1,"height":0.01}},
             "rigid":{"tolerance":0.00005}}]});
    let scene = build(&model.to_string()).unwrap();
    assert!(scene.checks.iter().any(|c| c["pane"].is_object()));
    assert!(scene.checks.iter().any(|c| c["rigid"] == "badge"));
}
