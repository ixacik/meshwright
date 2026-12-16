use meshwright::{camera::View, compile, parse, review};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn out(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mw-bends-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

const CABINET: &str = r#"asset Cabinet:
    paint=material()
    cabinet=box(0.3,0.12,0.04).material(paint)
    pull=sweep([[-0.06,0,0],[0,0,0.03],[0.06,0,0]],0.005,0.015).attach(cabinet.origin).material(paint)
    reflected=reflect(pull,"z").material(paint)
"#;

fn test_bend(part: &str) -> Value {
    json!({"name":part,"frame":"cabinet","points":[format!("{part}.start"),
      format!("{part}.waypoint(1)"),format!("{part}.end")],"toward":"+z","min_rise":0.028})
}

fn plan_file(dir: &Path, bends: Value) -> PathBuf {
    let plan = dir.join("cabinet.review.json");
    fs::write(
        &plan,
        json!({"bends":bends,"scan_geometry":false,
       "zones":[{"name":"Look","view":{"position":[0.25,0.5,1.],"target":[0,0,0],"width":64,
        "projection":"orthographic","span":1.0}}]})
        .to_string(),
    )
    .unwrap();
    plan
}

#[test]
fn signed_rise_follows_the_assembly_at_every_lod_and_exposes_a_mirrored_curve() {
    let out = out("direction");
    let file = plan_file(&out, json!([test_bend("pull"), test_bend("reflected")]));
    let asset = parse(CABINET).unwrap();
    for lod in 0..=2 {
        let mut scene = compile(&asset, lod).unwrap();
        let rotation = glam::Quat::from_euler(
            glam::EulerRot::XYZ,
            0.31 * lod as f32,
            1.97 * lod as f32,
            -0.75 * lod as f32,
        );
        for p in scene.parts.values_mut() {
            p.frame.p = rotation * p.frame.p + glam::Vec3::new(0.13, 0.2, 0.07);
            p.frame.q = rotation * p.frame.q;
        }
        let brief = review::run(&asset, &scene, lod, Some(&file), &out).unwrap();
        assert_eq!(brief["failures"], 1);
        assert_eq!(brief["unchecked"], 0);
        assert_eq!(brief["state"], "failed");
        assert_eq!(brief["failed_bends"][0]["reason"], "reversed bend");
        assert_eq!(brief["coverage"]["bends"]["tested"], 2);
        let full: Value =
            serde_json::from_slice(&fs::read(out.join("review.json")).unwrap()).unwrap();
        for (i, sign) in [1., -1.].into_iter().enumerate() {
            let row = &full["bends"][i];
            assert_eq!(row["ok"], sign > 0.);
            assert!((row["rise_mm"].as_f64().unwrap() - 30. * sign).abs() < 0.0001);
            let dir = |a: &Value| {
                let [from, to]: [glam::Vec3; 2] = serde_json::from_value(a.clone()).unwrap();
                (to - from).normalize()
            };
            assert!(dir(&row["expected"]).dot(dir(&row["observed"])) * sign as f32 > 0.999);
            let view = View::read(row["view"].as_str().unwrap()).unwrap();
            let png = fs::read(row["crop"].as_str().unwrap()).unwrap();
            let mut reader = png::Decoder::new(png.as_slice()).read_info().unwrap();
            let mut rgb = vec![0; reader.output_buffer_size()];
            let image = reader.next_frame(&mut rgb).unwrap();
            assert_eq!(view.width, image.width as usize);
            for color in [[0, 224, 255], [255, 168, 0]] {
                assert!(rgb.as_chunks::<3>().0.contains(&color));
            }
        }
    }
    fs::remove_dir_all(out).unwrap();
}

#[test]
fn missing_or_parallel_evidence_is_unchecked_and_blocks_delivery() {
    let out = out("unchecked");
    let asset = parse(CABINET).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let mut parallel = test_bend("pull");
    parallel["toward"] = json!("+x");
    let file = plan_file(&out, json!([parallel, test_bend("absent")]));
    let brief = review::run(&asset, &scene, 0, Some(&file), &out).unwrap();
    assert_eq!(brief["ok"], false);
    assert_eq!(brief["failures"], 0);
    assert_eq!(brief["state"], "unchecked");
    assert_eq!(brief["blockers"], 2);
    assert_eq!(brief["unchecked_bends"].as_array().unwrap().len(), 2);
    assert_eq!(brief["coverage"]["bends"]["tested"], 0);
    for invalid in [
        json!({"toward":"front"}),
        json!({"min_rise":-0.1}),
        json!({"points":["pull.start","pull.waypoint(8)","pull.end"]}),
    ] {
        let mut bend = test_bend("pull");
        bend.as_object_mut()
            .unwrap()
            .extend(invalid.as_object().unwrap().clone());
        let file = plan_file(&out, json!([bend]));
        assert!(review::run(&asset, &scene, 0, Some(&file), &out).is_err());
    }
    fs::remove_dir_all(out).unwrap();
}

#[test]
fn flat_and_shallow_bends_fail_independently_of_material() {
    let out = out("threshold");
    let asset = parse(CABINET).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let mut flat = test_bend("pull");
    flat["points"] = json!(["pull.start", "cabinet.origin", "pull.end"]);
    flat["min_rise"] = json!(0);
    let mut shallow = test_bend("pull");
    shallow["name"] = json!("shallow");
    shallow["min_rise"] = json!(0.045);
    let file = plan_file(&out, json!([flat, shallow]));
    let brief = review::run(&asset, &scene, 0, Some(&file), &out).unwrap();
    assert_eq!(brief["failures"], 2);
    assert_eq!(brief["failed_bends"][0]["rise_mm"], 0.);
    assert_eq!(brief["failed_bends"][1]["reason"], "rise below minimum");
    fs::remove_dir_all(out).unwrap();
}

#[test]
fn aggregate_preserves_failed_and_unchecked_evidence_separately() {
    let dir = out("mixed");
    let asset = parse(CABINET).unwrap();
    let scene = compile(&asset, 0).unwrap();
    let plan = plan_file(
        &dir,
        json!([test_bend("pull"), test_bend("reflected"), test_bend("gone")]),
    );
    let mut inputs: Value = serde_json::from_slice(&fs::read(&plan).unwrap()).unwrap();
    inputs["reference_plan"] = json!("missing.match.json");
    fs::write(&plan, inputs.to_string()).unwrap();
    let brief = review::run(&asset, &scene, 0, Some(&plan), &dir).unwrap();
    assert_eq!(brief["state"], "failed");
    assert_eq!(brief["failures"], 1);
    assert_eq!(brief["unchecked"], 2);
    assert_eq!(brief["blockers"], 3);
    assert_eq!(
        brief["coverage"]["bends"],
        json!({"tested":2, "failed":1, "unchecked":1, "state":"failed"})
    );
    assert_eq!(
        brief["coverage"]["references"],
        json!({"tested":0, "failed":0, "unchecked":1, "state":"unchecked"})
    );
    assert_eq!(brief["unchecked_references"][0]["state"], "unchecked");
    assert_eq!(brief["unchecked_bends"][0]["name"], "gone");
    assert_eq!(brief["failed_bends"][0]["name"], "reflected");
    fs::remove_dir_all(dir).unwrap();
}
