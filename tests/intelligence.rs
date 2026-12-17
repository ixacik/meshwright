use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Command, Stdio},
};
const BIN: &str = env!("CARGO_BIN_EXE_meshwright");
fn run(args: &[&str], ok: bool) -> Value {
    let out = Command::new(BIN).args(args).output().unwrap();
    let data = if out.stdout.is_empty() {
        &out.stderr
    } else {
        &out.stdout
    };
    let value: Value = serde_json::from_slice(data)
        .unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(data)));
    assert_eq!(out.status.success(), ok, "{args:?} {value}");
    value
}
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "mw-intelligence-{name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    dir
}
const MOTOR: &str = "examples/motor.mesh";
#[test]
fn motor_measurements_change_in_source_units_and_protect_placement() {
    let result = run(&["solve", MOTOR, "examples/motor.solve.json"], true);
    assert!(result["goals"][0]["error"].as_f64().unwrap().abs() < 0.05);
    assert_eq!(result["controls"][0]["unit"], "mm");
    let result = run(
        &[
            "nudge",
            MOTOR,
            "body.top",
            "3",
            "0",
            "length=300,340",
            "--view",
            "front",
            "--protect",
            "rail",
        ],
        true,
    );
    assert!(result["rms_px"].as_f64().unwrap() < 0.25);
    let result = run(
        &[
            "influence",
            MOTOR,
            "body.top",
            "length=2",
            "--protect",
            "body",
        ],
        false,
    );
    assert!(
        result["effects"][0]["rejected"]
            .as_str()
            .unwrap()
            .contains("protected part")
    );
    let result = run(
        &[
            "influence",
            "examples/motor.json",
            "core.top",
            "/parts/0/form/cylinder/height=0.1",
        ],
        true,
    );
    assert!(
        (result["effects"][0]["effect"]["world_mm"][0]
            .as_f64()
            .unwrap()
            - 100.)
            .abs()
            < 0.01
    );
}
#[test]
fn compiled_snapshots_keep_before_after_and_reject_out_of_date_source() {
    let d = scratch("snap");
    let path = d.join("chair.mesh");
    let src = fs::read_to_string("examples/ribbon-chair.mesh").unwrap();
    fs::write(&path, &src).unwrap();
    let mut child = Command::new(BIN)
        .arg("agent")
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut call = |op: Value| {
        writeln!(child.stdin.as_mut().unwrap(), "{op}").unwrap();
        let mut line = String::new();
        stdout.read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };
    let load = call(json!({"op":"reload"}));
    assert_eq!(load["ok"], true, "{load}");
    let id = load["changed"][0].as_str().unwrap();
    let results = call(
        json!({"op":"batch","revision":1,"requests":[{"op":"understand","limit":2},{"op":"explain","part":id},{"op":"space","part":id},{"op":"neighbors","part":id,"limit":1}]}),
    );
    assert_eq!(results["results"][2]["rays"].as_array().unwrap().len(), 6);
    assert_eq!(
        results["results"][3]["neighbors"].as_array().unwrap().len(),
        1
    );
    fs::write(&path, src.replace("580mm", "588mm")).unwrap();
    let response =
        call(json!({"op":"influence","part":id,"controls":[{"name":"seat_width","step":1}]}));
    assert!(
        response["error"].as_str().unwrap().contains("reload"),
        "{response}"
    );
    assert_eq!(call(json!({"op":"reload"}))["revision"], 2);
    let change = call(json!({"op":"compare","revision":2,"part":id}));
    assert!(change["change"]["count"].as_u64().unwrap() > 0);
    assert!(change["before"].is_object() && change["after"].is_object());
    child.stdin.take();
    assert!(child.wait().unwrap().success());
    fs::remove_dir_all(d).unwrap()
}
#[test]
fn trials_preserve_failures_and_sibling_edits_never_overwrite() {
    let d = scratch("trials");
    let file = "examples/CoachworkStudy.mesh";
    let out = d.join("grid");
    let result = run(
        &[
            "explore",
            file,
            "vent=.08,.17,.19",
            "--width",
            "128",
            "--out",
            out.to_str().unwrap(),
        ],
        true,
    );
    assert!(result["variants"][0]["image"].is_string());
    assert!(
        result["variants"][1]["rejected"]
            .as_str()
            .unwrap()
            .contains("badge")
    );
    assert!(result["variants"][2]["rejected"].is_string());
    assert!(out.join("index.html").is_file());
    let src = d.join("chair.mesh");
    let original = fs::read_to_string("examples/ribbon-chair.mesh").unwrap();
    fs::write(&src, &original).unwrap();
    let path = d.join("new.mesh");
    let args = [
        "apply",
        src.to_str().unwrap(),
        "seat_width=588",
        "--out",
        path.to_str().unwrap(),
    ];
    run(&args, true);
    run(&args, false);
    assert_eq!(fs::read_to_string(src).unwrap(), original);
    assert!(
        fs::read_to_string(path)
            .unwrap()
            .contains("seat_width = 588mm")
    );
    fs::remove_dir_all(d).unwrap();
}
#[test]
fn trace_keeps_holes_and_returns_scaled_points() {
    let d = scratch("trace");
    let path = d.join("mask.png");
    let mut png = png::Encoder::new(fs::File::create(&path).unwrap(), 16, 12);
    png.set_color(png::ColorType::Grayscale);
    let pixels = (0..192)
        .map(|p| {
            let (x, y) = (p % 16, p / 16);
            if (2..14).contains(&x)
                && (2..10).contains(&y)
                && !((6..10).contains(&x) && (4..8).contains(&y))
            {
                0u8
            } else {
                255
            }
        })
        .collect::<Vec<_>>();
    png.write_header()
        .unwrap()
        .write_image_data(&pixels)
        .unwrap();
    let reply = run(&["trace", path.to_str().unwrap(), "--width-mm", "24"], true);
    assert_eq!(reply["contour_count"], 2);
    assert_eq!(reply["pixels"].as_array().unwrap().len(), 4);
    assert_eq!(reply["largest"][1]["hole"], true);
    assert_eq!(reply["mm_per_pixel"], 2.0);
    assert!(reply["mesh"].as_str().unwrap().contains("12.000000mm"));
    fs::remove_dir_all(d).unwrap()
}
#[test]
fn discovery_and_shortest_authored_chain() {
    let text = Command::new(BIN)
        .args(["how", "fit a car windshield"])
        .output()
        .unwrap()
        .stdout;
    assert!(String::from_utf8(text).unwrap().contains(".pane"));
    let row = run(&["explain", MOTOR, "fins[0]"], true);
    let path = &row["design"]["authored"]["path"][0];
    assert!(
        path["operations"]
            .as_array()
            .unwrap()
            .contains(&json!("radial"))
    );
    let control = row["design"]["authored"]["controls"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["name"] == "radius")
        .unwrap();
    assert!(control["via"].is_array());
    for (file, part) in [(MOTOR, "body.top"), ("examples/motor.json", "core.top")] {
        let auto = run(&["influence", file, part], true);
        assert_eq!(auto["automatic"], true);
        assert!(auto["effects"].as_array().unwrap().len() >= 2);
    }
    run(&["space", MOTOR, "body", "0", "0", "0"], false);
}
