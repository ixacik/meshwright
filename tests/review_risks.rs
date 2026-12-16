use meshwright::{camera::View, compile, parse, parse_file, render::risks};
use std::{fs, path::Path};

#[test]
fn classic_inspection_views_include_four_independent_angles() {
    let a = parse_file("examples/MacintoshClassic.mesh").unwrap();
    let scene = compile(&a, 0).unwrap();
    let output = std::env::temp_dir().join(format!("mw-risk-{}-classic", std::process::id()));
    let result = risks::run(&a, &scene, &output).unwrap();
    let views = result.as_array().unwrap();
    let find = |kind: &str, id: &str| {
        views
            .iter()
            .find(|row| row["kind"] == kind && row["part"].as_str().unwrap().contains(id))
            .unwrap_or_else(|| panic!("missing {kind} / {id}: {result}"))
    };
    for row in views {
        let v: View =
            serde_json::from_slice(&fs::read(row["view"].as_str().unwrap()).unwrap()).unwrap();
        v.validate().unwrap();
        let [_, _, w, h] = v.region();
        let bytes = fs::read(row["crop"].as_str().unwrap()).unwrap();
        assert_eq!(&bytes[16..20], &(w as u32).to_be_bytes());
        assert_eq!(&bytes[20..24], &(h as u32).to_be_bytes());
        if let Some(path) = row["isolated"].as_str() {
            assert!(Path::new(path).exists());
        }
    }
    assert_eq!(find("repeat_front", "_crown")["members"], 80);
    assert_eq!(find("repeat_side", "_crown")["members"], 80);
    assert_eq!(
        find("repeat_side", "_crown")["stations"]["flat_with_tilt"],
        true
    );
    find("graphic", "computer_mask");
    let ports = find("pocket", "plinth_shell");
    assert_eq!(ports["pocket"], "ports");
    assert!((0.0..=1.0).contains(&ports["masked_fraction"].as_f64().unwrap()));
    fs::remove_dir_all(output).unwrap();
}

#[test]
fn pocket_mask_compares_the_same_rays_before_and_after_covering_half_the_insert() {
    let src = r#"asset Assembly:
    m=material()
    host=box(0.1,0.02,0.1).pocket("slot",[0.03,0.02,0.001],0.01).material(m)
    insert=box(0.025,0.005,0.015).material(m).offset(y=0.012)
"#;
    let a = parse(src).unwrap();
    let scene = compile(&a, 0).unwrap();
    let output = std::env::temp_dir().join(format!("mw-risk-{}-slot", std::process::id()));
    let result = risks::run(&a, &scene, &output).unwrap();
    assert_eq!(result.as_array().unwrap().len(), 1);
    assert_eq!(result[0]["masked_fraction"], 0.);
    assert!(result[0]["occluder"].is_null());
    let a = parse(&format!(
        "{src}    lip=box(0.05,0.006,0.02).offset(0.025,0.022,0).material(m)\n"
    ))
    .unwrap();
    let covered = risks::run(&a, &compile(&a, 0).unwrap(), &output).unwrap();
    assert_eq!(covered[0]["occluder"], "lip");
    let draft = Path::new(covered[0]["draft"].as_str().unwrap());
    let check =
        meshwright::review::run(&a, &compile(&a, 0).unwrap(), 0, Some(draft), &output).unwrap();
    assert_eq!(check["coverage"]["visibility"]["failed"], 1);
    assert_eq!(covered[0]["isolated_px"], result[0]["isolated_px"]);
    assert!((covered[0]["masked_fraction"].as_f64().unwrap() - 0.5).abs() < 0.01);
    let a = parse("asset Test:\n    m=material()\n    host=box(1,1,1).material(m)\n").unwrap();
    assert!(
        risks::run(&a, &compile(&a, 0).unwrap(), &output)
            .unwrap()
            .as_array()
            .unwrap()
            .is_empty()
    );
    fs::remove_dir_all(output).unwrap();
}
