use meshwright::{compile, parse, review};
use serde_json::{Value, json};
use std::fs;

#[test]
fn profiles_link_grouped_bounded_section_plots_in_local_coordinates() {
    let source = r#"asset Rake:
    m=material()
    board=box(0.1,0.005,0.1).material(m).rotate(14,32,8)
    key_a=box(18mm,9mm,16mm).dish(0.5mm).material(m).attach(board.top).offset(0,2mm,-20mm)
    key_b=box(18mm,9mm,16mm).dish(-0.5mm).material(m).attach(board.top)
    key_c=box(18mm,9mm,16mm).dish(0.5mm).material(m).attach(board.top).offset(0,2mm,20mm)"#;
    let a = parse(source).unwrap();
    let scene = compile(&a, 0).unwrap();
    let dir = std::env::temp_dir().join(format!("mw-section-plots-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("plan.json");
    let mut profiles=(0..12).map(|i|json!({"name":format!("Pass {i}"),"parts":["key_a"],"half_span":0.007,"max_roll_deg":0.2})).collect::<Vec<_>>();
    profiles.push(json!({"name":"Check <script> & crown","parts":["key_*"],"half_span":0.007,"sag":[0.0002,0.0004]}));
    profiles.push(
        json!({"name":"Missing samples","parts":["key_c"],"half_span":0.012,"max_roll_deg":0.2}),
    );
    let plan = json!({"zones":[{"name":"View","view":{"position":[0.05,0.12,0.25],"target":[0,0,0],"width":96,"span":0.1,"projection":"orthographic"}}],
        "profiles":profiles,
        "row_profiles":[{"name":"Typing arc","frame":"board","parts":["key_*"],"axis":"z","sag":[0.0019,0.0021],"max_tangent_deg":0.1}]});
    fs::write(&file, plan.to_string()).unwrap();
    review::run(&a, &scene, 0, Some(&file), &dir).unwrap();
    let report: Value =
        serde_json::from_slice(&fs::read(dir.join("review.json")).unwrap()).unwrap();
    let checks = report["geometry_checks"].as_array().unwrap();
    let plots = fs::read_dir(&dir)
        .unwrap()
        .filter_map(|p| p.ok())
        .filter(|p| p.path().extension().is_some_and(|ext| ext == "svg"))
        .count();
    assert_eq!(plots, 12);
    let load = |c: &Value| fs::read_to_string(c["section_plot"]["path"].as_str().unwrap()).unwrap();
    let group = checks
        .iter()
        .filter(|v| v["name"] == "Check <script> & crown")
        .collect::<Vec<_>>();
    assert_eq!(group.len(), 3);
    for c in group {
        assert_eq!(c["section_plot"]["representative"], "key_b");
        assert_eq!(c["section_plot"]["failed"], 1);
        let svg = load(c);
        assert!(svg.contains("Check &lt;script&gt; &amp; crown"));
        assert!(svg.contains("target 0.200 to 0.400 mm"));
        assert!(svg.contains("Chord tilt"));
        assert!(svg.contains("Before bend or dish"));
    }
    let missing = checks
        .iter()
        .find(|c| c["name"] == "Missing samples")
        .unwrap();
    let svg = load(missing);
    assert!(svg.contains("MISSED") && !svg.contains("NaN") && !svg.contains("inf"));
    let row = checks.iter().find(|c| c["kind"] == "row_profile").unwrap();
    assert!(load(row).contains("Tangents"));
    assert_eq!(row["stations"].as_array().unwrap().len(), 3);
    assert!((row["stations"][0]["height_mm"].as_f64().unwrap() - 7.).abs() < 1e-4);
    for issue in report["issues"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["kind"] == "row_profile" || c["kind"] == "profile")
    {
        assert!(load(&issue["measurement"]).contains("Endpoint heights"));
    }
    fs::remove_dir_all(&dir).unwrap();
}
