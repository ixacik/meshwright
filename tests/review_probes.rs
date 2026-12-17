use meshwright::{compile, parse, review};
use serde_json::{Value, json};
use std::fs;

fn probe(label: &str, src: &str, mut plan: Value, lod: u8) -> Result<Value, String> {
    let output = std::env::temp_dir().join(format!("mw-probe-{}-{label}", std::process::id()));
    fs::create_dir_all(&output).unwrap();
    let file = output.join("review-plan.json");
    if plan["zones"].is_null() {
        plan["zones"] = json!([{"name":"View","view":{"position":[0.05,0.12,0.25],"target":[0,0,0],"width":96,"span":0.1,"projection":"orthographic"}}]);
    }
    fs::write(&file, plan.to_string()).unwrap();
    let asset = parse(src)?;
    let scene = compile(&asset, lod)?;
    let summary = review::run(&asset, &scene, lod, Some(&file), &output);
    let result = summary.map(|short| {
        let report: Value =
            serde_json::from_slice(&fs::read(output.join("review.json")).unwrap()).unwrap();
        assert_eq!(report["coverage"], short["coverage"]);
        assert_eq!(report["ok"], short["ok"]);
        report
    });
    fs::remove_dir_all(&output).unwrap();
    result
}

const CAPS: &str = r#"asset Rake:
    m=material()
    cap=box(18mm,9mm,16mm).refine(2).bend(14,axis="x").material(m).rotate(x=14).array(3,step=[0,0,25mm])
"#;

#[test]
fn repeated_roll_is_a_single_lead_until_a_rule_requires_symmetry() {
    let auto = probe("roll", CAPS, json!({}), 0).unwrap();
    assert_eq!(auto["ok"], true);
    let empty = review::empty_coverage();
    assert_eq!(
        auto["coverage"].as_object().unwrap().len(),
        empty.as_object().unwrap().len()
    );
    for (key, row) in empty.as_object().unwrap() {
        assert_eq!(row, &json!({"tested":0,"failed":0,"state":"untested"}));
        assert_eq!(auto["coverage"][key]["state"], "untested");
    }
    assert_eq!(auto["coverage"]["profiles"]["tested"], 0);
    assert_eq!(auto["coverage"]["visibility"]["tested"], 0);
    let leads = auto["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|v| v["kind"] == "possible_roll")
        .collect::<Vec<_>>();
    assert_eq!(leads.len(), 1);
    assert_eq!(leads[0]["measurement"]["affected"], 3);
    let explicit = json!({"profiles":[{"name":"Flat shoulders","parts":["cap_*"],"exclude":["cap_2"],"half_span":0.005,"max_roll_deg":0.5}]});
    for lod in 0..=2 {
        let r = probe("roll", CAPS, explicit.clone(), lod).unwrap();
        assert_eq!(r["ok"], false);
        assert_eq!(
            r["coverage"]["profiles"],
            json!({"tested":2,"failed":2,"state":"failed"})
        );
        assert!(r["geometry_checks"][0]["roll_deg"].as_f64().unwrap() > 5.);
    }
    let flat = CAPS.replace(".bend(14,axis=\"x\")", "");
    let r = probe("roll", &flat, explicit, 0).unwrap();
    assert_eq!(r["ok"], true);
    let invalid = json!({"profiles":[{"name":"Short","parts":["cap_*"],"fraction":0.5,"half_span":0.005,"sag":[0.0,0.1]}]});
    assert!(probe("roll", &flat, invalid, 0).is_err());
    let miss = json!({"profiles":[{"name":"Miss","parts":["cap_*"],"half_span":0.05,"max_asymmetry":0.001}]});
    let r = probe("roll", &flat, miss, 0).unwrap();
    assert_eq!(r["geometry_checks"][0]["measured"], false);
    assert_eq!(r["ok"], false);
}

#[test]
fn concavity_and_symmetry_are_independent_requirements() {
    let src = CAPS.replace(".refine(2).bend(14,axis=\"x\")", ".dish(0.5mm,axis=\"z\")");
    let plan = json!({"profiles":[{"name":"Dish","parts":["cap_*"],"axis":"z","fraction":0.5,"max_asymmetry":0.00001,"max_roll_deg":0.1,"sag":[0.0001,0.00015]}]});
    for lod in 0..=2 {
        let r = probe("dish", &src, plan.clone(), lod).unwrap();
        assert_eq!(
            r["coverage"]["profiles"],
            json!({"tested":3,"failed":0,"state":"passed"})
        );
    }
    let r = probe("dish", &src.replace("0.5mm", "-0.5mm"), plan, 0).unwrap();
    assert_eq!(r["coverage"]["profiles"]["failed"], 3);
}

#[test]
fn curved_mount_measures_both_pitch_and_position_in_named_frame() {
    let src = r#"asset Deck:
    m=material()
    component row():
        base=box(0.1,0.005,0.1).material(m)
        key_a=box(0.01,0.01,0.01).offset(0,0.012,-0.02).rotate(x=11.31).material(m)
        key_b=box(0.01,0.01,0.01).offset(0,0.010,0).material(m)
        key_c=box(0.01,0.01,0.01).offset(0,0.012,0.02).rotate(x=-11.31).material(m)
    deck=row().rotate(36,18,24)
"#;
    let plan = json!({"row_profiles":[{"name":"Arc","frame":"deck_base","parts":["deck_key_*"],"axis":"z","sag":[0.0019,0.0021],"max_tangent_deg":0.1}]});
    let r = probe("mount", src, plan.clone(), 0).unwrap();
    assert_eq!(
        r["coverage"]["row_profiles"],
        json!({"tested":1,"failed":0,"state":"passed"})
    );
    let r = probe("mount", &src.replace("x=11.31", "x=0"), plan.clone(), 0).unwrap();
    assert_eq!(r["ok"], false);
    assert_eq!(r["issues"][0]["part"], "deck_key_a");
    let r = probe("mount", &src.replace("0.012", "0.010"), plan, 0).unwrap();
    assert_eq!(r["ok"], false);
    assert!(r["geometry_checks"][0]["sag_mm"].as_f64().unwrap().abs() < 0.0001);
}

#[test]
fn access_catches_thin_edges_buried_ports_and_obstructions_beyond_a_plug() {
    let src = r#"asset Port:
    m=material()
    component bank():
        socket=box(14mm,4mm,14mm).material(m)
        lip=box(100mm,0.2mm,4mm).offset(0,12mm,6.99mm).material(m)
        wall=box(100mm,1mm,100mm).offset(y=40mm).material(m)
    tilted=bank().rotate(-75,180,4)
"#;
    let mut rule =
        json!({"name":"Plug","parts":["tilted_socket"],"size":[0.01,0.01],"depth":0.025});
    let run =
        |asset: &str, rule: &Value| probe("port", asset, json!({"access":[rule]}), 0).unwrap();
    let r = run(src, &rule);
    assert_eq!(r["ok"], false);
    assert_eq!(
        r["coverage"]["access"],
        json!({"tested":1,"failed":1,"state":"failed"})
    );
    assert_eq!(r["issues"][0]["part"], "tilted_lip");
    assert!(r["issues"][0]["measurement"]["section_plot"]["path"].is_string());
    assert_eq!(r["issues"][0]["related"][0]["part"], "tilted_socket");
    assert!((r["geometry_checks"][0]["clear_depth_mm"].as_f64().unwrap() - 8.).abs() < 0.001);
    let free = src.replace("6.99mm", "7mm");
    assert_eq!(run(&free, &rule)["ok"], true);
    rule["visible"] = json!(true);
    let sight = run(&free, &rule);
    assert_eq!(sight["geometry_checks"][0]["blocker"], "tilted_wall");
    assert_eq!(sight["geometry_checks"][0]["inside_depth"], false);
    rule["exclude"] = json!(["tilted_wall"]);
    assert_eq!(run(&free, &rule)["ok"], true);
    let buried = src
        .replace("0.2mm,4mm", "90mm,100mm")
        .replace("0,12mm,6.99mm", "0,-15mm,0");
    let r = run(&buried, &rule);
    assert_eq!(r["geometry_checks"][0]["clear_depth_mm"], 0.);
    assert!(r["geometry_checks"][0]["triangle"].is_null());
}

#[test]
fn visibility_and_quality_count_once_each_when_the_same_part_fails_both() {
    let source = CAPS.replace(".material(m)", ".material(m).quality(\"blockout\")");
    let r=probe("coverage",&source,json!({"zones":[{"name":"Front","deny":["cap_*"],
        "view":{"position":[0.05,0.12,0.25],"target":[0,0,0],"width":96,"span":0.1,"projection":"orthographic"}}],
        "profiles":[{"name":"Symmetry","parts":["cap_*"],"half_span":0.005,"max_roll_deg":0.5}]}),0).unwrap();
    for category in ["visibility", "quality"] {
        assert_eq!(
            r["coverage"][category],
            json!({"tested":1,"failed":1,"state":"failed"})
        );
    }
    assert_eq!(
        r["coverage"]["profiles"],
        json!({"tested":3,"failed":3,"state":"failed"})
    );
    // Three repeated caps shouldn't consume the entire summary.
    assert_ne!(r["issues"][0]["kind"], r["issues"][1]["kind"]);
}

#[test]
fn separate_endpoints_and_reference_sections_follow_the_local_frame() {
    let source = r#"asset Handle:
    china=material()
    wall=[[22mm,0],[28mm,15mm],[31mm,25mm],[33.5mm,49mm]]
    bowl=revolve_section(wall,4mm,rim=2mm).material(china).rotate(y=33)
    ear=fitted_handle(wall,4mm,start=38mm,end=15mm,reach=18mm,section=[7mm,8mm],flare=1.5mm,embed=1mm).material(china).rotate(y=33)
"#;
    let plan = json!({"region_contacts":(["start","end"].map(|anchor|json!({
        "part":"ear","host":"bowl","anchor":anchor,"max_gap_mm":0.1,"max_embed_mm":0.15}))),
        "silhouettes":[{"part":"bowl","axis":"x","stations_mm":[[15,-28,28],[25,-31,31]],"tolerance_mm":0.1}]});
    let good = probe("joined", source, plan.clone(), 0).unwrap();
    assert_eq!(good["coverage"]["region_contacts"]["tested"], 2);
    assert_eq!(
        good["coverage"]["region_contacts"]["failed"], 0,
        "{}",
        good["geometry_checks"]
    );
    assert_eq!(good["coverage"]["silhouettes"]["failed"], 0);
    let fail = probe(
        "not-joined",
        &format!("{}.offset(x=12mm)", source.trim_end()),
        plan,
        0,
    )
    .unwrap();
    assert_eq!(fail["coverage"]["region_contacts"]["failed"], 2);
    assert_eq!(fail["ok"], false);
}

#[test]
fn finish_limits_distinguish_intentional_physical_tiles_from_uv_stretch() {
    let src = r##"asset Finish:
    steel=material("#dadada",0.26,0.93).brushing(spacing=80um,depth=1.5um,variation=0.018)
    panel=box(0.3,0.1,0.01).material(steel)
"##;
    let rules = json!({"finish_limits":[{"part":"panel","max_ratio":2.,"max_fraction":0.03,"max_roughness_span":0.1,"max_repeat_mm":50,"max_peak_slope":0.15}]});
    for (label, src, failed) in [
        ("metric", src.to_owned(), 0),
        (
            "distorted",
            format!("{}.uv(\"box\",[4,1])", src.trim_end()),
            1,
        ),
        ("noisy", src.replace("0.018", "0.35"), 1),
        ("steep", src.replace("1.5um", "10um"), 1),
        (
            "oversized",
            format!("{}.uv(\"box\",[0.1,0.1])", src.trim_end()),
            1,
        ),
    ] {
        let r = probe(label, &src, rules.clone(), 0).unwrap();
        assert_eq!(
            r["coverage"]["finish_limits"]["failed"], failed,
            "{}",
            r["geometry_checks"]
        );
    }
}

#[test]
fn sampling_is_local_and_compatible_with_json() {
    let source = r#"asset Test:
    segments=64
    m=material()
    bead=ellipsoid([1mm,1.3mm,1mm]).sampling(error_px=0.15,px_per_m=4000).material(m)
    hero=ellipsoid([1mm,1.3mm,1mm]).material(m).offset(x=3mm)
"#;
    let scene = compile(&parse(source).unwrap(), 0).unwrap();
    assert_eq!(scene.parts["hero"].mesh.triangles.len(), 3968);
    assert_eq!(scene.parts["bead"].mesh.triangles.len(), 224);
    let raw = json!({"name":"Test","materials":{"m":{"color":"#ffffff","roughness":0.5}},"parts":[{
        "id":"bead","material":"m","form":{"ellipsoid":{"radii":[0.001,0.0013,0.001]}},"sampling":[0.15,4000]}]});
    let other = compile(&parse(&raw.to_string()).unwrap(), 0).unwrap();
    assert_eq!(
        other.parts["bead"].mesh.points,
        scene.parts["bead"].mesh.points
    );
    assert!(compile(&parse(&source.replace("0.15", "-1")).unwrap(), 0).is_err());
}
