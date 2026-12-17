use meshwright::{compile, parse, review, world};
use serde_json::{Value, json};
use std::fs;

fn shell() -> &'static str {
    r#"asset Test:
    clay=material()
    base=box(1,1,1).material(clay)
    ringlet=ring(.2,.3,.2).material(clay).offset(x=2)
    topology(base)
    topology(ringlet,genus=1)
    visible("front",base,[0,.5,2],[0,.5,0],.25)
    review(separate=[[base,ringlet]])
    review(zones=[record(name="side",allow=[base],view=record(position=[-2,.5,0],target=[0,.5,0],projection="orthographic",span=.25,width=65))])"#
}

#[test]
fn inline_intent_and_json_sidecar_share_review() {
    let a = parse(shell()).unwrap();
    let scene = compile(&a, 0).unwrap();
    assert_eq!(scene.checks[0]["euler"], 2);
    assert_eq!(scene.checks[1]["euler"], 0);
    let out = std::env::temp_dir().join(format!("mw-inline-{}", std::process::id()));
    fs::create_dir_all(&out).unwrap();
    let plan = out.join("tests.json");
    fs::write(&plan, r#"{"no_self_intersections":["base"]}"#).unwrap();
    let result = review::run(&a, &scene, 0, Some(&plan), &out).unwrap();
    assert_eq!(result["ok"], true, "{result}");
    for (name, n) in [
        ("visibility", 2),
        ("separate", 1),
        ("no_self_intersections", 1),
    ] {
        assert_eq!(result["coverage"][name]["tested"], n, "{name}");
    }
    let b = parse(&shell().replace("front\",base", "front\",ringlet")).unwrap();
    assert_eq!(review::run(&b, &scene, 0, None, &out).unwrap()["ok"], false);
    let conflict = format!(
        "{}\n    review(scan_geometry=false)\n    review(scan_geometry=true)",
        shell()
    );
    assert!(parse(&conflict).is_err());
    let bad = parse(&shell().replace("genus=1", "genus=0")).unwrap();
    assert!(compile(&bad, 0).err().unwrap().contains("genus 1"));
    fs::remove_dir_all(out).unwrap();
}

#[test]
fn sector_cache_survives_neighbor_edit() {
    let text = include_str!("../examples/FieldStudio.mesh");
    let dir = std::env::temp_dir().join(format!("mw-stream-{}", std::process::id()));
    let run = |s: &str| {
        let a = parse(s).unwrap();
        let args =
            ["0", "0", "0", "1", "125000", "--out", dir.to_str().unwrap()].map(str::to_owned);
        world::run(&a, &args).unwrap()
    };
    let first = run(text);
    let changed = run(&text.replace("lean = 18deg", "lean = 56deg"));
    let regions = changed["selected"].as_array().unwrap();
    assert_eq!(regions.len(), 4);
    for (i, r) in regions.iter().enumerate() {
        let kept = r["name"] != "west";
        assert_eq!(r["glb"]["reused"], kept, "{r}");
        assert_eq!(
            r["glb"]["path"] == first["selected"][i]["glb"]["path"],
            kept
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn stream_skips_distant_geometry_and_checks_declared_bounds() {
    let mut scene = json!({"name":"Terrain","materials":{"m":{"color":"#000000","roughness":0.4}},
      "parts":[],"sectors":[],"topology":[{"part":"tile0"}],"review":{"no_self_intersections":["tile0"]}});
    for i in 0..512 {
        let x = i * 3;
        let id = format!("tile{i}");
        scene["parts"].as_array_mut().unwrap().push(json!({"id":id,"material":"m","offset":[x,0,0],"form":{"box":{"width":1,"height":1,"depth":1}}}));
        scene["sectors"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name":id,"lo":[x-1,-1,-1],"hi":[x+1,2,1],"parts":[id],"triangles":16}));
    }
    let args = ["0", "0", "0", "6", "32"].map(str::to_owned);
    let read = |v: &Value| parse(&v.to_string()).unwrap();
    let plan = world::run(&read(&scene), &args).unwrap();
    assert_eq!(plan["selected"].as_array().unwrap().len(), 2);
    assert_eq!(plan["skipped"], json!(["tile2"]));
    assert_eq!(compile(&read(&scene), 0).unwrap().triangles, 8192);
    scene["sectors"][3]["hi"][1] = json!(0.65);
    assert!(
        compile(&read(&scene), 0)
            .err()
            .unwrap()
            .contains("outside sector")
    );
}
