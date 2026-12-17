use glam::{Quat, Vec3};
use meshwright::{compile, parse};

#[test]
fn placements_lower_to_named_parts_in_the_same_solver() {
    let source = r#"asset Deck:
    m = material()
    w = 3mm
    rows = [[1mm,4mm],[2mm,5mm]]
    component cap(d):
        y = d / 2 - 1mm
        contact = cylinder(0.1mm,1mm).material(m).attach(body.top)
        body = box(w,1mm,d).offset(y=y).material(m)
        check(body.top,contact.origin)
    for i, row in enumerate(rows):
        key = cap(row[1]).offset(x=i*10mm,z=row[0])
    for x,z,d in [[20mm,3mm,4mm],[30mm,4mm,5mm]]:
        other = cap(d).offset(x=x,z=z)
    last = box(w,1mm,rows[0][1]).material(m)
"#;
    let a = parse(source).unwrap();
    assert_eq!(a.parts.len(), 9);
    assert_eq!(a.checks.len(), 4);
    let s = compile(&a, 0).unwrap();
    for (i, key) in ["key_0", "key_1", "other_0", "other_1"].iter().enumerate() {
        let n = format!("{key}_body");
        let body = &s.parts[&n];
        assert_eq!(body.source.as_deref(), Some("input:8"));
        assert!((body.frame.p.x - i as f32 * 0.010).abs() < 1e-7);
        assert!((body.frame.p.z - (i + 1) as f32 * 0.001).abs() < 1e-7);
        assert!((body.frame.p.y - (0.001 + 0.0005 * (i % 2) as f32)).abs() < 1e-7);
        assert!(
            s.anchor(&format!("{n}.top"))
                .unwrap()
                .p
                .distance(s.parts[&format!("{key}_contact")].frame.p)
                < 1e-7
        );
    }
}

#[test]
fn nested_placements_rotate_about_the_assembly_origin() {
    let src = r#"asset Group:
    m = material()
    component pair(h):
        bar = box(1mm,h,1mm).material(m).offset(y=3mm).rotate(y=45deg)
        tip = box(1mm,h,1mm).material(m).attach(bar.top)
    component fixture(n):
        for i in range(n):
            pairpart = pair(2mm).offset(x=i*6mm)
    floor = box(20mm,1mm,20mm).material(m)
    pin = fixture(2).rotate(z=90deg).offset(z=3mm).attach(floor.top)
"#;
    let a = parse(src).unwrap();
    let s = compile(&a, 0).unwrap();
    let bar = &s.parts["pin_pairpart_1_bar"];
    assert!(bar.frame.p.distance(Vec3::new(-0.003, 0.007, 0.003)) < 1e-6);
    let q = Quat::from_rotation_z(90f32.to_radians()) * Quat::from_rotation_y(45f32.to_radians());
    assert!(bar.frame.q.dot(q).abs() > 0.99999);
    assert!(
        s.parts["pin_pairpart_1_tip"]
            .frame
            .p
            .distance(Vec3::new(-0.005, 0.007, 0.003))
            < 1e-6
    );
}

#[test]
fn repeated_parts_have_stable_ordinal_ids_and_source_lines() {
    let src = r#"asset Deck:
    m = material()
    y = 5mm
    for i in range(3,-1,-2):
        for j in range(2):
            y = i*1mm
            bar = box(1mm,1mm,1mm).material(m).offset(x=j*1mm,y=y)
    pins = cylinder(0.1mm,1mm).material(m).offset(y=y).array(4,step=[2mm,0,0])
    dots = cylinder(0.1mm,1mm).material(m).grid(3,2,step=[1mm,0,2mm],stagger=0.5)
    mirror(x):
        foot = box(1mm,1mm,1mm).material(m).rotate(z=20deg).offset(x=12mm)
    check(pins_3.origin,pins_0.origin,6mm)
"#;
    let s = compile(&parse(src).unwrap(), 0).unwrap();
    assert_eq!(s.parts.len(), 16);
    for (id, pos) in [
        ("bar_0_1", [1., 3., 0.]),
        ("bar_1_0", [0., 1., 0.]),
        ("pins_3", [6., 5., 0.]),
        ("dots_4", [1.5, 0., 2.]),
        ("foot_0", [12., 0., 0.]),
        ("foot_1", [-12., 0., 0.]),
    ] {
        assert!(s.parts[id].frame.p.distance(Vec3::from_array(pos) * 0.001) < 1e-7);
    }
    assert_eq!(s.parts["bar_1_0"].source.as_deref(), Some("input:7"));
    assert_eq!(s.parts["pins_3"].source.as_deref(), Some("input:8"));
    assert_eq!(s.parts["dots_4"].source.as_deref(), Some("input:9"));
    assert!((s.parts["foot_1"].frame.q * Vec3::Y).x > 0.);
}

#[test]
fn individual_materials_and_labels_can_follow_a_row() {
    let src = r#"asset Board:
    letters = "ABCD"
    n = len(letters)
    for i, label in enumerate(letters):
        coating = material(source=label)
        letter = box(1mm,1mm,1mm).material(coating).offset(x=(i-n/2)*2mm)
"#;
    let a = parse(src).unwrap();
    assert_eq!(a.parts.len(), 4);
    assert_eq!(a.parts[2].material, "coating_2");
    assert_eq!(a.materials["coating_2"].source.as_deref(), Some("C"));
}

#[test]
fn bad_expansions_report_actionable_errors() {
    for (bad, hint) in [
        ("for i in range(65537):\n        y = 1", "expansion budget"),
        ("for i in range(4,5,0):\n        y = 1", "zero"),
        ("for x,y in [[0,1],[2,3,4]]:\n        y2 = y", "row 1"),
        ("for i in range(2):\n        y = 1/i", "iteration 0"),
        ("for i in [1,2]:", "indented"),
        ("a = [1]\n    d = a[1]", "out of range"),
        (
            "x = cylinder(1,1).material(m).grid(300,300,[1,1,0])",
            "expansion budget",
        ),
        (
            "x = cylinder(1,1).material(m).array(2,[1,0,0])\n    x_1 = 0",
            "duplicate",
        ),
        (
            "component recurse():\n        y = recurse()\n    x = recurse()",
            "recursive assembly",
        ),
    ] {
        let source = format!("asset Demo:\n    m = material()\n    {bad}");
        let e = parse(&source).err().unwrap();
        assert!(e.contains(hint) && e.contains("input:"), "{e}");
    }
}

#[test]
fn pivoted_assembly_repeats_in_the_attachment_frame() {
    let source = r#"asset Lid:
    m = material()
    component display():
        glass = box(1mm,1mm,1mm).material(m).offset(y=2mm,z=41mm)
        camera = box(1mm,1mm,1mm).material(m).attach(glass.top)
    deck = box(300mm,10mm,150mm).material(m)
    screen = display().pivot([0,2mm,121mm]).offset(z=-75mm)
        .rotate(x=90deg).attach(deck.top).array(2,step=[4mm,0,0])
"#;
    let s = compile(&parse(source).unwrap(), 0).unwrap();
    let target = Vec3::new(0.004, 0.090, -0.075);
    assert!(s.parts["screen_1_glass"].frame.p.distance(target) < 1e-6);
    assert!(
        s.parts["screen_1_camera"]
            .frame
            .p
            .distance(target + Vec3::Z * 0.001)
            < 1e-6
    );
}

#[test]
fn mirror_uses_solved_asymmetric_geometry_in_assembly_frame() {
    for (axis, sign) in [
        ("x", [-1., 1., 1.]),
        ("y", [1., -1., 1.]),
        ("z", [1., 1., -1.]),
    ] {
        let source = format!(
            r#"asset Mirrors:
    m = material()
    lightmap = 128
    component housing():
        mirror({axis}):
            root = extrude([[0,0],[0,2mm],[4mm,0]],3mm).offset(x=7mm,y=2mm)
                .rotate(17deg,-9deg,51deg).material(m)
            button = box(1mm,1mm,1mm).material(m).attach(root.top).offset(x=2mm)
            marks = cylinder(0.1mm,1mm).material(m).radial(4,4mm)
    floor = box(1,1,1).material(m).rotate(y=-42deg)
    case = housing().attach(floor.top).offset(x=12mm).rotate(z=28deg)
"#
        );
        // Radials can attach to a rotated local parent.
        let source = source.replace(".radial(4", ".attach(root.top).radial(4");
        let a = parse(&source).unwrap();
        let s = compile(&a, 0).unwrap();
        let base = s.anchor("floor.top").unwrap();
        let frame = base.q * Quat::from_rotation_z(28f32.to_radians());
        let origin = base.point(Vec3::new(0.012, 0., 0.));
        let v = |p: Vec3| frame * (Vec3::from_array(sign) * (frame.conjugate() * p));
        for (one, two) in [
            ("root_0", "root_1"),
            ("button_0", "button_1"),
            ("marks_0[2]", "marks_1[2]"),
        ] {
            let l = &s.parts[&format!("case_{one}")];
            let r = &s.parts[&format!("case_{two}")];
            let mut mirror = (*r.mesh).clone();
            mirror.finish(55.).unwrap();
            for (p, q) in l.mesh.points.iter().zip(&r.mesh.points) {
                let left = l.frame.point(*p) - origin;
                let right = r.frame.point(*q) - origin;
                assert!(
                    v(left).distance(right) < 1e-6,
                    "{axis} {one} {left} {right}"
                );
            }
            for i in 0..l.mesh.triangles.len() {
                for (j, k) in [(0, 0), (1, 2), (2, 1)] {
                    assert_eq!(l.mesh.uv[i][j], r.mesh.uv[i][k]);
                    assert_eq!(l.mesh.lightmap[i][j], r.mesh.lightmap[i][k]);
                    let t = l.mesh.tangents[i][j];
                    let u = r.mesh.tangents[i][k];
                    assert_eq!(t.w, -u.w);
                    assert!(v(l.frame.q * t.truncate()).distance(r.frame.q * u.truncate()) < 1e-5);
                    assert!(
                        v(l.frame.q * l.mesh.normals[i][j])
                            .distance(r.frame.q * r.mesh.normals[i][k])
                            < 1e-5
                    );
                }
            }
        }
        assert_eq!(
            s.parts["case_button_1"].parent.as_deref(),
            Some("case_root_1")
        );
    }
}

#[test]
fn sampled_hinge_preserves_pivot_for_multiple_roots_at_every_lod() {
    let source = r#"asset Lid:
    m = material()
    component display():
        glass = box(1mm,1mm,1mm).material(m).offset(y=2mm,z=41mm)
        camera = box(1mm,1mm,1mm).material(m).attach(glass.top)
        panel = box(2mm,2mm,2mm).material(m).rotate(y=12deg).offset(x=2mm)
    deck = box(300mm,10mm,150mm).material(m)
    screen = display().pivot([0,2mm,121mm]).offset(z=-75mm)
        .rotate(x=75deg).attach(deck.top).hinge("x",105deg,0deg,duration=2,samples=6)
"#;
    let a = parse(source).unwrap();
    for lod in 0..3 {
        let scene = compile(&a, lod).unwrap();
        let glb = meshwright::export::glb(&a, &scene).unwrap();
        let n = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let doc: serde_json::Value = serde_json::from_slice(&glb[20..20 + n]).unwrap();
        let bin = &glb[28 + n..];
        let animations = doc["animations"].as_array().unwrap();
        assert_eq!(animations.len(), 1);
        let clip = &animations[0];
        assert_eq!(clip["name"], "screen_hinge");
        assert_eq!(clip["channels"].as_array().unwrap().len(), 4);
        for i in [0, 2] {
            let node = clip["channels"][i]["target"]["node"].as_u64().unwrap() as usize;
            let info = &doc["nodes"][node];
            let pivot: Vec3 =
                serde_json::from_value(info["extras"]["hinge"]["pivot"].clone()).unwrap();
            let at = |s: usize, k: usize| {
                let output = clip["samplers"][s]["output"].as_u64().unwrap() as usize;
                let acc = &doc["accessors"][output];
                assert_eq!(acc["count"], 6);
                let view = acc["bufferView"].as_u64().unwrap() as usize;
                let start =
                    doc["bufferViews"][view]["byteOffset"].as_u64().unwrap() as usize + k * 4;
                f32::from_le_bytes(bin[start..start + 4].try_into().unwrap())
            };
            for j in 0..6 {
                let q = Quat::from_array(std::array::from_fn(|k| at(i, j * 4 + k)));
                let t = Vec3::from_array(std::array::from_fn(|k| at(i + 1, j * 3 + k)));
                assert!((q * pivot + t).distance(Vec3::new(0., 0.01, -0.075)) < 1e-6);
                if info["name"] == "screen_glass" && j == 0 {
                    assert!(t.distance(Vec3::new(0., 0.01, 0.005)) < 1e-6);
                }
            }
        }
    }
}

#[test]
fn invalid_hinge_motion_is_rejected_before_export() {
    for line in [
        r#".hinge("y",0,120,samples=1)"#,
        r#".hinge("x",0,180,samples=2)"#,
        r#".hinge("z",0,90).spin(5)"#,
    ] {
        let src =
            format!("asset Demo:\n    m = material()\n    a = cylinder(1,2).material(m){line}");
        assert!(
            parse(&src)
                .and_then(|a| compile(&a, 0))
                .err()
                .unwrap()
                .contains("hinge")
        );
    }
}

#[test]
fn guide_assembly_is_a_runnable_example() {
    let source = include_str!("../docs/composition.md")
        .split("```python\n")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let a = parse(source).unwrap();
    let scene = compile(&a, 0).unwrap();
    assert!(scene.parts.contains_key("port_1_pin_0"));
    assert_eq!(scene.parts.len(), 29);
}

#[test]
fn pattern_indices_work_in_a_reusable_component() {
    let a = parse(
        r#"asset Assembly:
    m = material()
    component row():
        item = box(1mm,1mm,1mm).material(m).array(3,[3mm,0,0])
        cap = cylinder(1mm,1mm).material(m).attach(item[2].top)
    set = row()
"#,
    )
    .unwrap();
    let scene = compile(&a, 0).unwrap();
    assert!(
        scene.parts["set_cap"]
            .frame
            .p
            .distance(Vec3::new(0.006, 0.001, 0.))
            < 1e-7
    );
}

#[test]
fn mirrored_grid_reuses_prototypes_by_axis() {
    let a = parse(
        r#"asset Grille:
    m = material()
    mirror(x):
        pin = cylinder(1mm,2mm).material(m).offset(x=10mm).grid(3,3,[4mm,0,4mm])
    top = reflect(pin_0_0,"y").material(m)
"#,
    )
    .unwrap();
    let scene = compile(&a, 0).unwrap();
    let shared =
        |a: &str, b: &str| std::sync::Arc::ptr_eq(&scene.parts[a].mesh, &scene.parts[b].mesh);
    assert!(shared("pin_0_0", "pin_0_8"));
    assert!(shared("pin_1_0", "pin_1_8"));
    assert!(!shared("pin_0_0", "pin_1_0"));
    assert!(!shared("pin_1_0", "top"));
}

#[test]
fn json_reflection_and_hinge_follow_live_source_edits() {
    let mut a = parse(r##"{
        "name":"Reflected","materials":{"m":{"color":"#FFFFAA","roughness":0.5}},
        "parts":[
            {"id":"copy","material":"m","form":{"reflect":{"source":"base","axis":"x","normal":[1,1,0]}}},
            {"id":"base","material":"m","offset":[1,0,0],"form":{"box":{"width":1,"height":1,"depth":1}},
             "hinge":{"axis":"y","from":0,"to":45,"pivot":[0,1,0]}}
        ]
    }"##).unwrap();
    let mut cache = meshwright::CompileCache::default();
    for x in [1., 2., 2.] {
        a.parts[1].offset.x = x;
        let s = cache.compile(&a, 0).unwrap();
        assert!(s.parts["copy"].frame.p.distance(Vec3::new(0., -x, 0.)) < 1e-6);
        meshwright::export::glb(&a, &s).unwrap();
    }
    assert_eq!(cache.reused(), 2);
}

#[test]
fn single_line_assembly_aliases_preserve_member_ids() {
    let source = r#"asset Keys:
    keys = material()
    component key(x,z,w,d) = keycap_at(x,z,w,d,11.64mm,keys,-47.6mm,288mm,120mm)
    component square(x) = key(x,-1mm,15mm,15mm).offset(y=2mm)
    row = square(4mm).offset(x=8mm).array(2,[20mm,0,0])
    direct = keycap_at(32mm,-1mm,15mm,15mm,13.64mm,keys,-47.6mm,288mm,120mm)
"#;
    let lib = include_str!("../examples/components/electronics.mesh");
    let source = source.replace(
        "    row =",
        &format!(
            "{}\n    row =",
            lib.lines()
                .map(|l| format!("    {l}"))
                .collect::<Vec<_>>()
                .join("\n")
        ),
    );
    let scene = compile(&parse(&source).unwrap(), 0).unwrap();
    assert_eq!(scene.parts.len(), 3);
    assert!(
        scene.parts["row_1_cap"]
            .frame
            .p
            .distance(scene.parts["direct_cap"].frame.p)
            < 1e-6
    );
    assert_eq!(
        scene.parts["row_1_cap"].source,
        scene.parts["direct_cap"].source
    );
}

#[test]
fn large_low_cost_scenes_compile_and_reuse_in_both_front_ends() {
    use serde_json::json;
    let mesh = parse(
        "asset Tiles:\n    m = material()\n    tile = box(1,1,1).material(m).grid(65,65,[2,0,2])\n",
    )
    .unwrap();
    let parts: Vec<_> = (0..4225)
        .map(|i| {
            json!({
                "id":format!("tile_{i}"), "material":"m", "offset":[2*(i%65),0,2*(i/65)],
                "form":{"box":{"width":1,"height":1,"depth":1}}
            })
        })
        .collect();
    let json = parse(&json!({"name":"Tiles","materials":{"m":{"color":"#ffffff","roughness":0.5}},"parts":parts}).to_string()).unwrap();
    for asset in [mesh, json] {
        let mut cache = meshwright::CompileCache::default();
        for _ in 0..2 {
            let scene = cache.compile(&asset, 0).unwrap();
            assert_eq!(scene.parts.len(), 4225);
            assert_eq!(scene.triangles, 4225 * 16);
            assert_eq!(scene.parts["tile_4224"].frame.p, Vec3::new(128., 0., 128.));
        }
        assert_eq!(cache.reused(), 4225);
    }
}

#[test]
fn independent_loops_reuse_expression_locals_without_claiming_public_names() {
    let source = r#"asset Local:
    m = material()
    t = 99
    t_0 = 8
    fn times_two(x) = 2*x
    for i in range(2):
        t = i+1
        dims = [t,2]
        row = box(dims[0],dims[1],1).offset(x=t_0).material(m)
    for i in range(2):
        t = times_two(i+2)
        dims = [t,3]
        column = box(dims[0],dims[1],1).offset(x=t).material(m)
        for k in range(1):
            t = k+10
            nested = box(1,1,1).offset(x=t).material(m)
        after = box(1,1,1).offset(x=t).material(m)
    outside = box(1,1,1).offset(x=t,y=t_0).material(m)
    cap = box(1,1,1).attach(column_1.top).material(m)
"#;
    let s = compile(&parse(source).unwrap(), 0).unwrap();
    assert_eq!(s.parts["row_0"].frame.p.x, 8.);
    assert_eq!(s.parts["row_1"].mesh.bounds()[1].x, 1.);
    assert_eq!(s.parts["column_0"].frame.p.x, 4.);
    assert_eq!(s.parts["nested_1_0"].frame.p.x, 10.);
    assert_eq!(s.parts["after_1"].frame.p.x, 6.);
    assert_eq!(s.parts["outside"].frame.p, Vec3::new(99., 8., 0.));
    assert_eq!(s.parts["cap"].frame.p, Vec3::new(6., 3., 0.));
    let local = source.replace("dims = [t,2]", "t = 2");
    assert!(
        parse(&local)
            .err()
            .unwrap()
            .contains("duplicate local name t")
    );
    let duplicate = source.replace("column = box", "row = box");
    assert!(
        parse(&duplicate)
            .err()
            .unwrap()
            .contains("duplicate name row_0")
    );
}
