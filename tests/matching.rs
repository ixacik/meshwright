use meshwright::{camera::View, compile, matching, parse, render};
use serde_json::{Value, json};
use std::{fs, path::PathBuf, process::Command};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mw-match-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn camera() -> Value {
    json!({"projection":"orthographic","position":[0,0.5,2],"target":[0,0.5,0],"width":128,"span":2})
}

#[test]
fn internal_curve_recovers_even_with_identical_silhouette_and_biased_holdout() {
    let input = r##"asset Test:
    paint = material("#709797",0.3)
    crown = 250mm # keep this marker
    block = box(1,1,1).material(paint)
    line = panel([[[-0.4,crown,0.51],[0.4,crown,0.51]],[[-0.4,crown+0.02,0.51],[0.4,crown+0.02,0.51]]],[0,0,-0.01]).material(paint)
"##;
    let dir = scratch("internal");
    let file = dir.join("car.mesh");
    let output = dir.join("fitted.mesh");
    fs::write(&file, input).unwrap();
    let asset = parse(input).unwrap();
    let view: View = serde_json::from_value(camera()).unwrap();
    let mask =
        render::render_view(&asset, &compile(&asset, 0).unwrap(), &view, "silhouette").unwrap();
    fs::write(dir.join("mask.png"), mask).unwrap();
    view.save(dir.join("fixed.json").to_str().unwrap()).unwrap();
    let curve = json!({"name":"ridge","anchors":["line.surface(0,0)","line.surface(1,0)"],"pixels":[[89.6,64],[64,64],[38.4,64]]});
    let mut biased = curve.clone();
    biased["pixels"] = json!([[38.4, 80], [89.6, 80]]);
    let plan = json!({"controls":[{"name":"crown","min":0,"max":1000}],"views":[
        {"name":"front","camera":"fixed.json","curves":[curve],"mask":"mask.png"},
        {"name":"held","camera":camera(),"holdout":true,"weight":100,"curves":[biased]}
    ]});
    let path = dir.join("match.json");
    fs::write(&path, plan.to_string()).unwrap();
    let inspection = dir.join("inspect");
    let result = Command::new(env!("CARGO_BIN_EXE_meshwright"))
        .arg("fit-shape")
        .arg(&file)
        .arg(&path)
        .arg(&output)
        .arg("--inspect")
        .arg(&inspection)
        .args(["--lod", "1"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let report: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(report["initial_views"][0]["silhouette"]["iou"], 1.);
    assert_eq!(report["views"][0]["silhouette"]["iou"], 1.);
    assert!(report["initial_rms_px"].as_f64().unwrap() > 10.);
    assert!(report["rms_px"].as_f64().unwrap() < 0.001);
    assert_eq!(report["controls"][0]["value"], 500.);
    assert_eq!(report["controls"][0]["affected"], json!(["front/ridge"]));
    assert_eq!(report["target_met"], true);
    assert_eq!(report["all_views_pass"], false);
    assert_eq!(report["views"][1]["target_met"], false);
    assert_eq!(fs::read_to_string(&file).unwrap(), input);
    assert_eq!(
        fs::read_to_string(&output).unwrap(),
        input.replace("250mm", "500mm")
    );
    assert!(inspection.join("held-after.png").is_file());
    assert!(inspection.join("front-before.png").is_file());
    View::read(inspection.join("front.json").to_str().unwrap()).unwrap();
    assert!(matching::fit(&file, &path, Some(&file), None, 0).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn json_pointers_move_landmarks_and_invalid_trials_are_discarded() {
    let dir = scratch("pointers");
    let file = dir.join("start.json");
    let path = dir.join("fit.json");
    let output = dir.join("fitted.json");
    let source = json!({"name":"Test","materials":{"paint":{"color":"#AAAAAA","roughness":0.5}},
        "parts":[{"id":"tube","material":"paint","form":{"cylinder":{"radius":0.125,"height":0.25}}}]});
    fs::write(&file, source.to_string()).unwrap();
    let mut view = camera();
    view["landmarks"] = json!([{"name":"tip","anchor":"tube.top","pixel":[64,64]}]);
    let mut plan = json!({"views":[{"name":"front","camera":view}],
        "controls":[{"name":"/parts/0/form/cylinder/height","min":0,"max":1}]});
    fs::write(&path, plan.to_string()).unwrap();
    let report = matching::fit(&file, &path, Some(&output), None, 0).unwrap();
    assert_eq!(report["rms_px"], 0.);
    assert_eq!(report["invalid_trials"], 1);
    let fitted: Value = serde_json::from_str(&fs::read_to_string(output).unwrap()).unwrap();
    assert_eq!(fitted["parts"][0]["form"]["cylinder"]["height"], 0.5);
    plan["views"][0]["holdout"] = json!(true);
    fs::write(&path, plan.to_string()).unwrap();
    assert!(
        matching::fit(&file, &path, None, None, 0)
            .unwrap_err()
            .contains("non-holdout")
    );
    plan["controls"][0]["name"] = json!("/bad");
    fs::write(&path, plan.to_string()).unwrap();
    assert!(
        matching::fit(&file, &path, None, None, 0)
            .unwrap_err()
            .contains("point to a number")
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn fits_camera_once_and_guards_against_an_unconstrained_plan() {
    let dir = scratch("calibration");
    let path = dir.join("calibrate.json");
    let asset = std::path::Path::new("examples/motor.mesh");
    let camera = fs::canonicalize("examples/views/motor.json").unwrap();
    let mut plan = json!({"views":[{"name":"motor","fit_camera":true,"camera":camera}]});
    fs::write(&path, plan.to_string()).unwrap();
    let report = matching::fit(asset, &path, None, None, 0).unwrap();
    assert_eq!(report["trials"], 0);
    assert!(
        report["views"][0]["calibration"]["accepted_steps"]
            .as_u64()
            .unwrap()
            > 0
    );
    assert!(report["rms_px"].as_f64().unwrap() < 0.1);
    plan["views"][0]["camera"] = json!({"position":[0,0,1],"target":[0,0,0],"landmarks":[{"name":"datum","world":[0,0,0],"pixel":[450,450]}]});
    plan["views"][0]["fit_camera"] = json!(false);
    fs::write(&path, plan.to_string()).unwrap();
    assert!(
        matching::fit(asset, &path, None, None, 0)
            .unwrap_err()
            .contains("anchor landmark")
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cabinet_window_can_fail_a_peak_limit_while_outline_and_average_pass() {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let root = scratch("window");
    let file = root.join("Cabinet.mesh");
    let source = "asset Cabinet:\n    m=material()\n    body=box(1,1,1).material(m)\n    window=box(0.25,0.25,0.01).offset(0,0.375,0.505).material(m)";
    let asset = parse(source).unwrap();
    let mut view = camera();
    let mask = render::render_view(
        &asset,
        &compile(&asset, 0).unwrap(),
        &serde_json::from_value(view.clone()).unwrap(),
        "silhouette",
    )
    .unwrap();
    fs::write(root.join("mask.png"), &mask).unwrap();
    view["landmarks"] = json!([
        {"name":"Case","anchor":"body.center","pixel":[64,64]},
        {"name":"Window","anchor":"window.center","pixel":[64,64]}
    ]);
    let plan = json!({"target_px":5,"max_landmark_px":6,"views":[
        {"name":"Front","camera":view,"mask":"mask.png","photo_png":STANDARD.encode(&mask)}
    ]});
    fs::write(file.with_extension("match.json"), plan.to_string()).unwrap();
    fs::write(&file, source.replace("offset(0,", "offset(0.125,")).unwrap();
    let build = || {
        Command::new(env!("CARGO_BIN_EXE_meshwright"))
            .arg("build")
            .arg(&file)
            .arg(root.join("proof"))
            .args(["--strict", "--all-lods"])
            .output()
            .unwrap()
    };
    let result = build();
    assert!(!result.status.success());
    let brief: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(brief["failed_reviews"].as_array().unwrap().len(), 3);
    for lod in 0..3 {
        let path = root.join(format!("proof/review-lod{lod}/review.json"));
        let report: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
        let row = &report["reference_views"][0];
        assert_eq!(row["silhouette"]["iou"], 1.);
        assert!(row["rms_px"].as_f64().unwrap() < 5.);
        assert_eq!(row["worst"]["anchor"], "window.center");
        assert_eq!(row["worst"]["error_px"], 8.);
        assert_eq!(row["state"], "failed");
        assert!(PathBuf::from(row["overlay"].as_str().unwrap()).is_file());
    }
    fs::write(&file, source).unwrap();
    let pass = build();
    assert!(
        pass.status.success(),
        "{}",
        String::from_utf8_lossy(&pass.stderr)
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn missing_references_and_required_holdouts_block_approval_as_unchecked() {
    let dir = scratch("missing");
    let asset = parse("asset Test:\n    m=material()\n    body=box(1,1,1).material(m)").unwrap();
    let scene = compile(&asset, 0).unwrap();
    let review = dir.join("plan.json");
    fs::write(&review, r#"{"reference_plan":"fixed.json"}"#).unwrap();
    let check = || meshwright::review::run(&asset, &scene, 0, Some(&review), &dir).unwrap();
    let absent = check();
    assert_eq!(absent["state"], "unchecked");
    assert_eq!(absent["ok"], false);
    assert_eq!(absent["failures"], 0);
    let mut view = camera();
    view["landmarks"] = json!([{"name":"Case","anchor":"body.center","pixel":[64,64]}]);
    let fixed = json!({"require_holdout":true,"views":[{"name":"Front","camera":view},{"name":"Missing","camera":view,"photo":"missing.png"}]});
    fs::write(dir.join("fixed.json"), fixed.to_string()).unwrap();
    let partial = check();
    assert_eq!(
        partial["coverage"]["references"],
        json!({"tested":1,"failed":0,"unchecked":2,"state":"unchecked"})
    );
    assert_eq!(partial["ok"], false);
    fs::remove_dir_all(dir).unwrap();
}
