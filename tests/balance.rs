use meshwright::{compile, parse, review::physical};
use serde_json::Value;

fn report(overhang: i32, yaw: i32) -> Value {
    let a = parse(&format!(
        r#"asset Stand:
    m=material()
    foot=box(20mm,2mm,20mm).rotate(y={yaw}).material(m)
    slab=box(60mm,20mm,15mm).attach(foot.top).offset(x={overhang}mm).material(m)
"#
    ))
    .unwrap();
    let s = compile(&a, 0).unwrap();
    physical::discover(&a, &s, &[])
}

#[test]
fn overhang_outside_support_under_yaw() {
    for yaw in [0, 27, 90] {
        let good = report(0, yaw);
        assert_eq!(good["balance"]["flagged"], 0, "{good}");
        assert!((good["balance"]["worst"]["margin_mm"].as_f64().unwrap() - 10.).abs() < 0.001);
        let risk = report(15, yaw);
        assert_eq!(risk["balance"]["flagged"], 1, "{risk}");
        let witness = &risk["balance"]["worst"];
        assert!(
            (witness["margin_mm"].as_f64().unwrap() - (10. - 15. * 18000. / 18800.)).abs() < 0.001
        );
        assert!(
            risk["findings"]
                .as_array()
                .unwrap()
                .iter()
                .any(|f| f["kind"] == "possible_tipping" && f["state"] == "candidate")
        );
    }
}
