use meshwright::{compile, parse, review::physical};
use serde_json::{Value, json};

fn scan(text: &str) -> Value {
    let a = parse(text).unwrap();
    let scene = compile(&a, 0).unwrap();
    physical::discover(&a, &scene, &[])
}

fn guard(mount: &str, offset: &str, turn: i32) -> Value {
    scan(&format!(
        r#"asset Test:
    m = material()
    guard = box(40mm,2mm,25mm,.1mm).rotate(z={turn}).material(m)
    head = cylinder(3mm,1.3mm,.08mm).material(m){mount}.offset({offset})
"#
    ))
}

#[test]
fn undeclared_partial_footprint_follows_rotated_host_without_relying_on_part_names() {
    for turn in [0, 37, 90] {
        let good = guard(".attach(guard.top)", "x=14mm", turn);
        assert_eq!(good["bearings"]["measured"], 1, "{good}");
        assert_eq!(good["bearings"]["flagged"], 0);
        let bad = guard(".attach(guard.top)", "x=18mm", turn);
        let top = &bad["findings"][0];
        assert_eq!(top["kind"], "partial_bearing", "{bad}");
        assert_eq!(top["part"], "head");
        assert_eq!(top["other"], "guard");
        assert_eq!(top["state"], "candidate");
        assert_eq!(top["evidence"], "sampled_footprint");
        assert!((0.82..0.97).contains(&top["fraction_supported"].as_f64().unwrap()));
        assert!(top["position"].is_array());
        assert_eq!(bad["crossings"], 0);
    }
}

#[test]
fn authored_bearings_and_insertions_do_not_produce_duplicate_measurements() {
    for mount in [
        ".seat(guard.top,radius=1mm)",
        ".attach(guard.top).joint(guard,.2mm,\"y\")",
    ] {
        let r = guard(mount, "x=18mm", 0);
        assert_eq!(r["bearings"]["declared"], 1, "{r}");
        assert_eq!(r["bearings"]["measured"], 0);
    }
}

#[test]
fn gap_runs_along_the_local_normal_and_respects_contact_tolerance() {
    let r = guard(".attach(guard.top)", "y=.3mm", 31);
    assert_eq!(r["findings"][0]["kind"], "mount_gap", "{r}");
    for i in [0, 1] {
        assert!((r["findings"][0]["gap_range_mm"][i].as_f64().unwrap() - 0.3).abs() < 0.001);
    }
    for y in ["y=.03mm", "y=3mm", "y=-.3mm"] {
        assert_eq!(guard(".attach(guard.top)", y, 31)["bearings"]["flagged"], 0);
    }
}

#[test]
fn annular_material_and_negative_space_are_sampled_in_both_meshes() {
    let s = r#"asset Test:
    m = material()
    ledge = ring(3mm,10mm,2mm).material(m)
    rim = ring(4mm,8mm,1mm).attach(ledge.top).material(m)
"#;
    let r = scan(s);
    assert_eq!(r["bearings"]["measured"], 1, "{r}");
    assert_eq!(r["bearings"]["flagged"], 0);
    let r = scan(&s.replace("ring(4mm,8mm,1mm)", "cylinder(8mm,1mm)"));
    assert_eq!(r["findings"][0]["kind"], "partial_bearing", "{r}");
}

#[test]
fn repeated_pattern_can_reveal_a_complete_miss() {
    let r = scan(
        r#"asset Test:
    m = material()
    wall = box(40mm,25mm,3mm).material(m).rotate(y=-26)
    for x in [-12,0,9,25]:
        tile = box(6mm,1mm,4mm).attach(wall.front).offset(x=x*1mm).material(m)
"#,
    );
    let top = &r["findings"][0];
    assert_eq!(top["kind"], "missed_bearing", "{r}");
    assert_eq!(top["evidence"], "peer_contrast");
    assert_eq!(top["fully_seated_peers"], 3);
    assert!(top["typical"].is_string());
    assert_eq!(top["affected"], 1);
    assert_eq!(top["fraction_supported"], 0.);
}

#[test]
fn json_parent_relationship_uses_identical_evidence() {
    let r=scan(&json!({"name":"A","materials":{"m":{"color":"#ffffff","roughness":0.4}},"parts":[
        {"id":"base","material":"m","form":{"box":{"width":2,"height":1,"depth":2}}},
        {"id":"cap","material":"m","form":{"box":{"width":0.5,"height":0.3,"depth":1}},"on":"base.top","offset":[1.0,0.0,0.0]}
    ]}).to_string());
    assert_eq!(r["findings"][0]["kind"], "partial_bearing", "{r}");
}

#[test]
fn gap_evidence_replaces_the_bounds_hint_without_masking_isolation() {
    for (mount, expect_gap) in [
        (".attach(guard.top)", true),
        (".seat(guard.top,radius=2mm,gap=.3mm)", false),
    ] {
        let r = guard(mount, "y=.2mm", 0);
        let rows = r["findings"].as_array().unwrap();
        assert_eq!(rows.iter().any(|f| f["kind"] == "mount_gap"), expect_gap);
        assert!(rows.iter().all(|f| f["kind"] != "near_gap"));
        assert!(rows.iter().any(|f| f["kind"] == "isolated_group"));
    }
}
