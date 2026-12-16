use glam::Vec3;
use meshwright::{CompileCache, compile, parse};
use serde_json::json;

const BANK: &str = r#"asset Vent:
    paint = material()
    ink = material()
    count = 3
    surface_a = [[-0.3,-0.2,0],[0,-0.2,0.06],[0.3,-0.2,0]]
    surface_b = [[-0.3,0.2,0],[0,0.2,0.06],[0.3,0.2,0]]
    vent = patch([surface_a,surface_b],[0,0,-0.005],resolution=[24,24])
        .region("inlet",[[0.12,0.15],[0.43,0.22],[0.86,0.31],[0.83,0.86],[0.15,0.72]],depth=32mm,
                lip=4mm,wall=ink,rim=paint,floor=ink)
        .louvers("inlet",count,ink,span=[0.06,0.94],corners=[0,2,3,4],overlap=-0.27,
                 thickness=4mm,drop=17mm,rise=19mm,camber=18mm,crown=13mm,sweep=5mm,margin=4mm,mounts=paint)
        .material(paint)
    screw = cylinder(2mm,5mm).material(paint).attach(inlet_blade_2.surface(0.5,0.5))
"#;

#[test]
fn one_count_drives_a_curved_bank_anchors_supports_and_lods() {
    let initial = parse(BANK).unwrap();
    let edited = parse(&BANK.replace("count = 3", "count = 4")).unwrap();
    let mut previous = usize::MAX;
    let mut cache = CompileCache::default();
    for lod in 0..=2 {
        let a = cache.compile(&initial, lod).unwrap();
        let b = cache.compile(&edited, lod).unwrap();
        let c = compile(&edited, lod).unwrap();
        assert_eq!(b.parts.len(), a.parts.len() + 3);
        assert!(b.triangles < previous);
        previous = b.triangles;
        assert!(b.warnings.is_empty(), "{:?}", b.warnings);
        assert_eq!(b.checks[0]["louvers"]["count"], 4);
        assert!(
            b.checks[0]["louvers"]["pitch_mm"][0].as_f64().unwrap()
                < a.checks[0]["louvers"]["pitch_mm"][0].as_f64().unwrap()
        );
        assert_eq!(
            b.parts["inlet_blade_3_right"].parent.as_deref(),
            Some("vent")
        );
        assert_ne!(a.parts["screw"].frame.p, b.parts["screw"].frame.p);
        assert_eq!(b.parts["screw"].frame.p, c.parts["screw"].frame.p);
        for id in b.parts.keys() {
            assert_eq!(b.parts[id].mesh.points, c.parts[id].mesh.points);
        }
    }
}

#[test]
fn winding_and_json_share_the_same_blade_geometry() {
    let source = r#"asset Fan:
    ink = material()
    host = panel([[[0,0,0],[0.3,0,0]],[[0,0.3,0],[0.3,0.3,0]]],[0,0,-0.004])
        .region("fan",[[0.1,0.1],[0.1,0.9],[0.9,0.9],[0.9,0.1]],30mm,lip=3mm,wall=ink)
        .louvers("fan",6,ink,3mm,19mm,16mm,span=[0.1,0.9],margin=3mm,overlap=0.1,clearance=1mm)
        .material(ink)"#;
    let spec = json!({"name":"Fan","materials":{"ink":{"color":"#ffffff","roughness":0.5}},"parts":[{
        "id":"host","material":"ink","form":{"panel":{"rows":[[[0,0,0],[0.3,0,0]],[[0,0.3,0],[0.3,0.3,0]]],"back":[0,0,-0.004]}},
        "regions":[{"name":"fan","outline":[[0.1,0.1],[0.1,0.9],[0.9,0.9],[0.9,0.1]],"depth":0.03,"lip":0.003,"wall":"ink",
        "louvers":{"count":6,"material":"ink","thickness":0.003,"drop":0.019,"rise":0.016,"span":[0.1,0.9],"margin":0.003,"overlap":0.1,"clearance":0.001}}]}]});
    let a = compile(&parse(source).unwrap(), 0).unwrap();
    let b = compile(&parse(&spec.to_string()).unwrap(), 0).unwrap();
    assert_eq!(a.checks, b.checks);
    assert_eq!(a.checks[0]["louvers"]["verified_mesh_pairs"], 21);
    let narrow = parse(&source.replace("margin=3mm", "margin=0.2mm")).unwrap();
    let err = compile(&narrow, 0).err().unwrap();
    assert!(
        err.contains("fan_wall") && err.contains("fan_blade"),
        "{err}"
    );
    assert_eq!(
        a.parts["fan_blade_5"].mesh.points,
        b.parts["fan_blade_5"].mesh.points
    );
    assert!(a.parts["fan_blade_5"].bounds()[0].x > a.parts["fan_blade_0"].bounds()[0].x);
}

#[test]
fn infeasible_banks_are_rejected() {
    for (from, to, reason) in [
        ("drop=17mm", "drop=40mm", "floor"),
        ("sweep=5mm", "sweep=120mm", "sweep"),
        ("margin=4mm", "margin=400mm", "margin"),
        ("count = 3", "count = 0", "count"),
        ("0,2,3,4", "0,3,2,4", "corners"),
        ("overlap=-0.27", "overlap=0.8", "overlap"),
        ("rise=19mm", "rise=0mm,step=-20mm", "floor"),
    ] {
        let text = BANK.replace(from, to);
        let err = parse(&text).and_then(|a| compile(&a, 0)).err().unwrap();
        assert!(err.contains(reason), "{err}");
    }
}

#[test]
fn optic_tracks_lens_and_keeps_a_world_direction() {
    let source = r#"asset Lights:
    paint = material()
    slope=0.01
    skin=panel([[[0,0,0],[0.3,0,0]],[[0,0.3,slope],[0.3,0.3,slope]]],[0,0,-0.004])
        .region("lamp",[[0.1,0.1],[0.9,0.1],[0.9,0.9],[0.1,0.9]],80mm,thickness=3mm,cover=paint,floor=paint)
        .material(paint)
    dial = cylinder(12mm,10mm).behind(lamp_cover,[0.5,0.5],5mm,aim=[0,0,1]).material(paint)
    "#;
    let a = compile(&parse(source).unwrap(), 0).unwrap();
    let b = compile(
        &parse(&source.replace("slope=0.01", "slope=0.15")).unwrap(),
        0,
    )
    .unwrap();
    assert!(b.parts["dial"].frame.p.distance(a.parts["dial"].frame.p) > 0.04);
    for s in [&a, &b] {
        assert!(s.parts["dial"].frame.normal().distance(Vec3::Z) < 1e-5);
        assert!((s.checks[1]["signed_clearance_mm"].as_f64().unwrap() - 5.).abs() < 1e-3);
    }
    let invalid = source.replace("aim=[0,0,1]", "aim=[0,0,0]");
    assert!(
        compile(&parse(&invalid).unwrap(), 0)
            .err()
            .unwrap()
            .contains("aim")
    );
}

#[test]
fn blade_pick_finds_the_count_control_at_all_lods() {
    let source = BANK.replace("count = 3", "count = 4");
    let asset = parse(&source).unwrap();
    for lod in 0..=2 {
        let scene = compile(&asset, lod).unwrap();
        let hit = (75..170)
            .step_by(5)
            .map(|y| meshwright::render::pick(&asset, &scene, [160, y], 320, 0., 0.).unwrap())
            .find(|h| h["id"] == "inlet_blade_3")
            .unwrap();
        let design = &hit["design"];
        assert_eq!(design["host"], "vent");
        assert_eq!(design["region"], "inlet");
        assert_eq!(design["louvers"]["index"], 3);
        assert_eq!(design["louvers"]["count"], 4);
        let origin = &design["louvers"]["origin"];
        assert_eq!(origin["source"], "input:10");
        assert_eq!(origin["count_source"], "input:4");
        assert_eq!(origin["count_expression"], "count");
    }
}

#[test]
fn editing_only_a_bank_retains_the_host_and_updates_children() {
    let source = BANK.replace("    vent = patch([surface_a,surface_b],[0,0,-0.005],resolution=[24,24])",
        "    fn patch_point(u,v) = [0.6*u-0.3,0.4*v-0.2,0.24*u*(1-u)]\n    vent = panel(grid_sample(patch_point,24,24),[0,0,-0.005])");
    let edit = source.replace("count = 3", "count = 4");
    let initial = parse(&source).unwrap();
    let changed = parse(&edit).unwrap();
    let revised = parse(&source.replace("0.24*u", "0.20*u")).unwrap();
    let mut cache = CompileCache::default();
    for lod in 0..=2 {
        let a = cache.compile(&initial, lod).unwrap();
        let b = cache.compile(&changed, lod).unwrap();
        let c = compile(&changed, lod).unwrap();
        assert!(std::sync::Arc::ptr_eq(
            &a.parts["vent"].mesh,
            &b.parts["vent"].mesh
        ));
        assert_eq!(b.checks, c.checks);
        assert_eq!(b.triangles, c.triangles);
        assert_eq!(b.parts.len(), c.parts.len());
        assert_ne!(a.parts["screw"].frame.p, b.parts["screw"].frame.p);
        for (id, part) in &b.parts {
            assert_eq!(part.frame.p, c.parts[id].frame.p);
            assert_eq!(part.mesh.points, c.parts[id].mesh.points);
            assert_eq!(part.mesh.normals, c.parts[id].mesh.normals);
        }
        let d = cache.compile(&revised, lod).unwrap();
        assert!(!std::sync::Arc::ptr_eq(
            &a.parts["vent"].mesh,
            &d.parts["vent"].mesh
        ));
        assert_eq!(d.checks, compile(&revised, lod).unwrap().checks);
    }
}
