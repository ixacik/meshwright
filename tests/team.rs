use meshwright::team::check;
use serde_json::json;
use std::fs;
#[test]
fn independent_sources_failures_and_contracts() {
    let dir = std::env::temp_dir().join(format!("mw-team-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("car.mesh");
    let file = dir.join("car.team.json");
    fs::write(&path,"asset Car:\n    white = material()\n    include \"a.mesh\"\n    include \"b.mesh\"\n    include \"c.mesh\"").unwrap();
    fs::write(dir.join("a.mesh"), "body=box(1,1,1).material(white)").unwrap();
    fs::write(
        dir.join("b.mesh"),
        "top=cylinder(0.1,0.2).attach(body.top).material(white)",
    )
    .unwrap();
    fs::write(dir.join("c.mesh"), "unfinished = (").unwrap();
    let plan = json!({"sections":[{"name":"base","files":["a.mesh"],"triangles":50,"exports":["body.top"]},
        {"name":"lid","files":["b.mesh"],"needs":["base"],"triangles":10000},
        {"name":"rear","files":["c.mesh"],"triangles":200}]});
    fs::write(&file, plan.to_string()).unwrap();
    let out = dir.join("view.glb");
    let a = check(&path, Some("lid"), Some(&out)).unwrap();
    assert_eq!(&fs::read(out).unwrap()[..4], b"glTF");
    assert_eq!(a["sections"].as_array().unwrap().len(), 2);
    assert_eq!(a["sections"][0]["frames"]["body.top"]["origin"][1], 1.0);
    assert!(check(&path, None, None).is_err());
    fs::write(dir.join("c.mesh"), "tail=box(1,1,1).material(white)").unwrap();
    assert_eq!(
        check(&path, None, None).unwrap()["sections"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    for (field, val, err) in [
        ("files", json!(["a.mesh"]), "multiple owners"),
        ("triangles", json!(1), "triangles"),
        (
            "bounds",
            json!([[0, 0, 0], [1, 1, 1]]),
            "exceeds world bounds",
        ),
        ("exports", json!(["body.top"]), "cannot export"),
        ("needs", json!(["rear"]), "dependencies first"),
    ] {
        let mut b = plan.clone();
        b["sections"][2][field] = val;
        fs::write(&file, b.to_string()).unwrap();
        let e = check(&path, None, None).unwrap_err();
        assert!(e.contains(err), "{e}");
    }
    fs::remove_dir_all(&dir).unwrap();
}
