use meshwright::{compile, export, parse};
use serde_json::{Value, json};

fn report(input: &str) -> Value {
    let a = parse(input).unwrap();
    let scene = compile(&a, 0).unwrap();
    export::inspect_finish(&a, &scene, "steel").unwrap()
}

const TEST: &str = r##"asset Sample:
    check_units()
    spacing = 80um
    steel = material("#BBBBBB", 0.25, 0.95).brushing(spacing=spacing,depth=1.5um,direction=30deg,variation=0.018)
    wall = box(55mm,55mm,4mm).material(steel)
    studio soft(ambient=.1).finish("steel",coat=.2,grain=0.3mm,relief=1um,roughness_variation=.01)
    shot front([0,27mm,120mm],[0,27mm,0],width=160,height=128,studio=soft)
"##;

#[test]
fn metric_brush_agrees_across_inputs_and_records_shader_recipe() {
    let r = report(TEST);
    assert_eq!(r["brush"]["spacing_um"], 80.);
    assert_eq!(r["brush"]["depth_um"], 1.5);
    assert_eq!(r["orientation_deg"], -30.);
    let slope = r["peak_slope"].as_f64().unwrap();
    assert!((slope - std::f64::consts::PI * 1.5 / 80.).abs() < 0.005);
    assert!(r["warnings"].as_array().unwrap().is_empty());
    let json = json!({"name":"Sample","materials":{"steel":{"color":"#BBBBBB","roughness":0.25,"metallic":0.95,
        "brushing":{"spacing":0.00008,"depth":0.0000015,"direction":30,"variation":0.018}}},
        "parts":[{"id":"wall","material":"steel","form":{"box":{"width":0.055,"height":0.055,"depth":0.004}}}]});
    assert_eq!(r, report(&json.to_string()));
    let a = parse(TEST).unwrap();
    let scene = compile(&a, 0).unwrap();
    let glb = export::glb(&a, &scene).unwrap();
    let len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&glb[20..20 + len]).unwrap();
    assert_eq!(doc["materials"][0]["extras"]["meshwright"]["finish"], r);
    assert!(doc["extras"]["mw_shots"]["front"]["materials"]["steel"]["grain"].is_number());
}

#[test]
fn preserve_custom_tile_and_detect_excessive_noise() {
    let report_for = |settings: &str| {
        report(&format!(
            "asset Test:\n    steel = material({settings})\n    wall = box(1,1,1).material(steel)"
        ))
    };
    let legacy = report_for("finish=\"brushed\",grain=.05");
    assert_eq!(legacy["brush"]["implicit"], true);
    let explicit = report_for("finish=\"brushed\",grain=.05,tile=[1,1]");
    assert_eq!(explicit["tile_m"], json!([1., 1.]));
    assert!(
        explicit["warnings"]
            .as_array()
            .unwrap()
            .contains(&json!("coarse_brush_pitch"))
    );
    let noisy = report(&TEST.replace("variation=0.018", "variation=0.4"));
    assert!(
        noisy["warnings"]
            .as_array()
            .unwrap()
            .contains(&json!("wide_roughness_range"))
    );
    for (from, to) in [
        ("1.5um", "25um"),
        ("80um", "0um"),
        ("coat=.2", "coat=2"),
        ("finish(\"steel\"", "finish(\"missing\""),
    ] {
        let asset = parse(&TEST.replace(from, to)).unwrap();
        assert!(compile(&asset, 0).is_err());
    }
}
