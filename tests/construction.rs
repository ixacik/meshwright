use glam::Vec3;
use meshwright::{EvaluationCache, Scene, compile, parse, parse_for_pick_cached};

fn scene(source: &str) -> Scene {
    compile(&parse(source).unwrap(), 0).unwrap()
}

fn err(body: &str, needle: &str) {
    let source = format!("asset Nope:\n    {body}");
    let msg = parse(&source).and_then(|a| compile(&a, 0)).err().unwrap();
    assert!(msg.contains(needle), "expected {needle}, got {msg}");
}

#[test]
fn guide_examples_compile() {
    let guide = include_str!("../docs/construction.md");
    for example in guide.split("```mesh\n").skip(1) {
        scene(example.split("```").next().unwrap());
    }
}

#[test]
fn defaults_operators_and_caching() {
    let source = r#"asset Recipes:
    clay = material()
    fn scale(x,k=2) = x*k
    fn good(x) = x-1
    fn add(t,x,weight=1):
        return t+x*weight
    a = map(scale,filter(good,range(4)),args=[3])
    fn height(t,b=1) = scale(t)+b
    h = sample(height,0,1,1)
    component unit(w=1,d=2) = box(w,h[1],d).material(clay)
    component pair(w,d=3):
        block = unit(d=d,w=w)
    component row(w=1) = pair(w)
    span = fold(add,a,0)
    shelf = row(w=span)
"#;
    let mut cache = EvaluationCache::default();
    let mut evaluate = |source: &str| {
        let (asset, _) = parse_for_pick_cached(source, None, &mut cache).unwrap();
        let s = compile(&asset, 0).unwrap();
        let [lo, hi] = s.parts["shelf_block"].bounds();
        hi - lo
    };
    assert_eq!(evaluate(source), Vec3::new(15., 3., 3.));
    assert_eq!(
        evaluate(&source.replace("k=2", "k=5")),
        Vec3::new(15., 6., 3.)
    );
    err("fn bad(x=2,y) = y", "required parameter");
    err(
        "fn bad(x=2) = x\n    a = bad(x=3,x=1)",
        "duplicate argument",
    );
    err(
        "fn bad(x,y) = x\n    a = map(bad,[0])",
        "remaining arguments",
    );
}

#[test]
fn periodic_weld_poles_rims_and_trim() {
    let s = scene(
        r#"asset Test:
    clay = material()
    fn sphere(u,v,r=1) = [r*cos(360*u)*sin(180*v),sin(360*u)*sin(180*v),cos(180*v)]
    fn tube(u,v) = [cos(360*v),sin(360*v),u]
    fn plane(u,v) = [u,v,0]
    globe = sheet(grid_sample(sphere,12,6),wrap="u").material(clay)
    sleeve = sheet(grid_sample(tube,2,12),0.05,wrap="v").offset(x=4).material(clay)
    window = sheet(grid_sample(plane,3,3),0.1,keep=[[1,1,1],[1,0,1],[1,1,1]]).offset(x=7).material(clay)
"#,
    );
    let euler = |name: &str| {
        let mesh = &s.parts[name].mesh;
        mesh.points.len() as i32 - (mesh.triangles.len() / 2) as i32
    };
    assert_eq!(euler("globe"), 2);
    assert_eq!(s.parts["globe"].mesh.points.len(), 62);
    assert_eq!(euler("sleeve"), 0);
    assert_eq!(euler("window"), 0);
    err(
        "fn a(u,v) = [u,v,0]\n    p = sheet(grid_sample(a,3,4),wrap=\"u\")",
        "matching column",
    );
    err(
        "fn a(u,v) = [u,v,0]\n    p = sheet(grid_sample(a,3,4))",
        "positive thickness",
    );
    err(
        "fn a(u,v) = [u,v,0]\n    p = sheet(grid_sample(a,3,4),0.01,keep=[[1]])",
        "per cell",
    );
}

#[test]
fn paths_and_growth() {
    let s = scene(
        r#"asset Wires:
    clay = material()
    a = catenary([0,0,0],[1,0.2,0],1.3,segments=160)
    b = spline3([[0,0,0],[1,1,0],[2,0,0]],8)
    f = frames(b,twist=90)
    t = frames(spline3([[0,0,0],[1,0,0],[1,1,1],[0,2,0]],5,closed=true),up=[0,0,1])
    shoots = sprout([[0,0,0],[0,0,2]],3,1,growth=0.5,start=0,end=1,angle=90,pitch=90)
    test = box(arc_length(a),-a[80][1],dot(t[0][1],t[20][1])).offset(shoots[1][6]).material(clay)
    point = box(1,1,1).offset(resample3(b,2,0.25,0.75)[1]).material(clay)
    basis = box(1,1,1).offset(cross(f[8][1],f[8][2])).material(clay)
"#,
    );
    let part = &s.parts["test"];
    let [lo, hi] = part.bounds();
    let size = hi - lo;
    assert!((size.x - 1.3).abs() < 0.0001 && size.y > 0.1 && (size.z - 1.).abs() < 1e-6);
    assert!(part.frame.p.distance(Vec3::new(0., 0.5, 1.)) < 1e-6);
    assert!(s.parts["point"].frame.p.distance(Vec3::new(1., 1., 0.)) < 1e-6);
    assert!(s.parts["basis"].frame.p.distance(Vec3::X) < 1e-6);
    err("a = catenary([0,0,0],[1,0,0],0.2)", "chord");
    err("a = catenary([0,0,0],[0,1,0],2)", "horizontal");
    err("a = frames([[0,0,0],[0,1,0]])", "up");
    err("a = resample3([[0,0,0],[1,0,0]],90000)", "65535");
}

#[test]
fn population_spacing_and_prefix() {
    let source = r#"asset Population:
    clay = material()
    fn ground(u,v) = [u,0,-v]
    fn density(u,v) = clamp(4*u-2,0,1)
    sites = scatter(grid_sample(ground,8,4),25,0.04,scale=[0.6,1.2],density=grid_sample(density,8,4))
    for p,n,size,uv,id in sites:
        dot = box(size,0.2,0.2).offset(p).rotate(y=rand(8,id)*45).material(clay)
    point = box(0.1,0.1,0.1).offset(scatter_box([[1,1,1],[2,2,2]],1)[0][0]).material(clay)
"#;
    let small = scene(source);
    let large = scene(&source.replace(",25,", ",36,"));
    let point = small.parts["point"].frame.p;
    assert!(point.min_element() >= 1. && point.max_element() <= 2.);
    let site = |i| {
        let p = &small.parts[&format!("dot_{i}")];
        let q = &large.parts[&format!("dot_{i}")];
        assert_eq!(p.frame.p, q.frame.p);
        assert_eq!(p.frame.q, q.frame.q);
        assert!(p.frame.p.x > 0.5);
        let [lo, hi] = p.mesh.bounds();
        (p.frame.p, (hi.x - lo.x) * 0.04)
    };
    for i in 0..25 {
        let (p, r) = site(i);
        for j in 0..i {
            let (q, s) = site(j);
            assert!(p.distance(q) >= r + s - 1e-6);
        }
    }
    err("a = scatter_box([[0,0,0],[1,1,1]],2,5)", "placed 1");
}

#[test]
fn joints_pins_contacts_and_stitches() {
    let s = scene(
        r#"asset Pose:
    clay = material()
    rig = [[-1,[0,0,0],[0,0,90]],[0,[1,0,0],[0,0,90]]]
    a = skin([[[2,0,0],[1,0,0]]],rig,[[[0.5,0.5],[0,0]]])
    tip = box(1,1,1).offset(a[0][0]).material(clay)
    fixed = box(1,1,1).offset(a[0][1]).material(clay)
    fn flat(u,v) = [u,1,v]
    rows = settle(grid_sample(flat,4,4),pins=[[0,0,[0,0.5,0]]],floor=0.2,steps=160,supports=[[[0.5,0.2,0.5],0.3]],stitches=[[0,4,4,4]],seam=0.2)
    pin = box(1,1,1).offset(rows[0][0]).material(clay)
    for i,row in enumerate(rows):
        for p in row:
            node = box(0.02,0.02,0.02).offset(p).material(clay)
"#,
    );
    assert!(s.parts["tip"].frame.p.distance(Vec3::new(-0.5, 1.5, 0.)) < 1e-5);
    assert_eq!(s.parts["fixed"].frame.p, Vec3::X);
    assert_eq!(s.parts["pin"].frame.p, Vec3::new(0., 0.5, 0.));
    for (name, p) in &s.parts {
        if name.starts_with("node_") {
            assert!(p.frame.p.y >= 0.2);
            assert!(p.frame.p.distance(Vec3::new(0.5, 0.2, 0.5)) >= 0.29999);
        }
    }
    assert!(
        s.parts["node_4_0"]
            .frame
            .p
            .distance(s.parts["node_4_4"].frame.p)
            < 0.4
    );
    err(
        "a = skin([[[0,0,0]]],[[0,[1,1,1],[0,0,0]]],[1])",
        "earlier joint",
    );
    err(
        "a = skin([[[0,0,0]]],[[-1,[1,1,1],[0,0,0]]],[1.1])",
        "exceed one",
    );
    err(
        "fn f(u,v)=[u,0,v]\n    a = settle(grid_sample(f,4,4),pins=[[1,1]],floor=1)",
        "intersects floor",
    );
    err(
        "fn f(u,v)=[u,0,v]\n    a = settle(grid_sample(f,32,32),steps=999,passes=32)",
        "budget",
    );
}

#[test]
fn edit_one_branch_and_resettle_a_wider_daybed() {
    const STUDIO: &str = include_str!("../examples/FieldStudio.mesh");
    let rest = scene(STUDIO);
    let pose = scene(&STUDIO.replace("lean = 18deg", "lean = 56deg"));
    let wider = scene(&STUDIO.replace("span = 164mm", "span = 176mm"));
    let compare = |a: &Scene, b: &Scene, name: &str| {
        let p = &a.parts[name];
        let q = &b.parts[name];
        assert_eq!(p.mesh.points.len(), q.mesh.points.len());
        p.mesh
            .points
            .iter()
            .zip(&q.mesh.points)
            .map(|(&x, &y)| p.frame.point(x).distance(q.frame.point(y)))
            .fold(0., f32::max)
    };
    for name in rest.parts.keys() {
        let delta = compare(&rest, &pose, name);
        if matches!(name.as_str(), "west_stem_7" | "west_sprig_7") {
            assert!(delta > 0.005, "{name} moved {delta} m");
        } else {
            assert_eq!(delta, 0., "unexpected change to {name}");
        }
    }
    for s in [&rest, &pose] {
        let tip = s.anchor("west_stem_7.end").unwrap().p;
        let leaf = &s.parts["west_sprig_7"];
        // The middle column of the leaf's first row lies on the tip.
        // Average the two offset skins to recover the authored mid-plane.
        let v = &leaf.mesh.points;
        let root = leaf.frame.point((v[2] + v[2 + v.len() / 2]) * 0.5);
        assert!(tip.distance(root) < 1e-6);
    }
    assert!(compare(&rest, &wider, "seat") > 0.005);
    assert_eq!(compare(&rest, &wider, "west_sprig_7"), 0.);
    for s in [&rest, &wider] {
        let mesh = &s.parts["seat"].mesh;
        // A 24 mm square tile on the top face keeps metric scale under
        // changes to the width and equilibrium shape.
        let mut measured = 0;
        for (&[i, j, k], uv) in mesh.triangles.iter().zip(&mesh.uv) {
            let [p, q, r] = [i, j, k].map(|i| mesh.points[i]);
            if (q - p).cross(r - p).normalize().y < 0.92 {
                continue;
            }
            let width = (q - p).with_y(0.).length();
            assert!((uv[1].distance(uv[0]) * 0.024 - width).abs() < 1e-6);
            measured += 1;
        }
        assert!(measured > 100);
    }
}

#[test]
fn coupled_layout_rank_and_conflicts() {
    let source = r#"asset Linkage:
    metal=material()
    p=layout([[0,0],[0.2,1.8],[2.5,2.1],[3,0]],pins=[[0,[0,0]],[3,[3,0]],[1,[0.4,"*"]]],
        distances=[[0,1,2],[1,2,3],[2,3,2]],dof=0)
    for xy in p:
        joint = cylinder(0.1,0.4).material(metal).offset(xy[0],0,xy[1])
    check(joint_0.origin,joint_1.origin,2)
    check(joint_1.origin,joint_2.origin,3)
    check(joint_2.origin,joint_3.origin,2)
"#;
    let locked = scene(source);
    assert!((locked.parts["joint_1"].frame.p.x - 0.4).abs() < 1e-6);
    let unlocked = source
        .replace(",[1,[0.4,\"*\"]]", "")
        .replace("dof=0", "dof=1");
    scene(&unlocked);
    let flipped = source.replace("1.8", "-1.8").replace("2.1", "-2.1");
    assert!(scene(&flipped).parts["joint_1"].frame.p.z < 0.);
    let unreachable = source.replace("0.4,\"*\"", "3.4,\"*\"");
    let failure = parse(&unreachable).err().unwrap();
    assert!(
        failure.contains("distances[0]") && failure.contains("pins["),
        "{failure}"
    );
    err(
        "q=layout([[0,0,0]],pins=[[0,[1,2,\"*\"]]],dof=0)",
        "found 1",
    );
    err("q=layout([[0,0,0]],pins=[[1,[1,2,3]]])", "indices");
}

#[test]
fn moved_port_preserves_stock_floor_clearance_and_print_registration() {
    let guide = include_str!("../docs/construction.md");
    let source = guide
        .split("```mesh\n")
        .find(|s| s.starts_with("asset Interface:"))
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let mut previous = None;
    for x in [12, -20, 32] {
        let input = source.replace("portX = 12mm", &format!("portX = {x}mm"));
        let asset = parse(&input).unwrap();
        let s = compile(&asset, 0).unwrap();
        let audit = meshwright::warnings::audit(&asset, &s, 0, false);
        assert_eq!(audit["ok"], true, "{audit}");
        let measured = &audit["fits"][0];
        for field in ["gap_mm", "floor_clearance_mm"] {
            assert!(
                (measured[field].as_f64().unwrap() - 0.2).abs() < 0.001,
                "{audit}"
            );
        }
        let mouth = s.anchor("rail.mouth(io)").unwrap().p;
        let floor = s.anchor("rail.floor(io)").unwrap().p;
        let [lo, hi] = s.parts["rail"].bounds();
        assert!((mouth.x - 0.001 * x as f32).abs() < 1e-6);
        assert!((floor.y - lo.y - 0.002).abs() < 1e-6);
        // Inspect the actual cut side wall at its extreme, not the solved point.
        let side = s.parts["rail"]
            .mesh
            .points
            .iter()
            .filter(|v| v.x.abs() < 0.039)
            .map(|p| p.x.abs())
            .fold(0., f32::max);
        assert!((side - mouth.x.abs() - 0.006).abs() < 1e-6 && hi.x - side >= 0.002 - 1e-6);
        let ink = s.anchor("rail.ink(0,0,1,1,0.5)").unwrap().p - mouth;
        assert!(
            ink.x.abs() < 0.0002 && (ink.z - 0.009).abs() < 0.0004,
            "{ink}"
        );
        if let Some(offset) = previous {
            assert!(ink.distance(offset) < 0.00009)
        }
        previous = Some(ink);
    }
    assert!(
        parse(&source.replace("portX = 12mm", "portX = 33mm"))
            .err()
            .unwrap()
            .contains("bounds[0]")
    );
}

#[test]
fn articulated_elbow_keeps_a_wrist_landmark_and_preserves_volume() {
    // A soft forearm with a pivot at x=120 mm and an independent wrist datum.
    const ARM: &str = r#"asset Joint:
    clay=material()
    fn sleeve(u,v):
        r=12mm*min(1,min(48*v,48*(1-v)))
        return [v*240mm,r*cos(360*u),r*sin(360*u)]
    fn influence(u,v) = [smoothstep(0.3,0.7,v)]
    bend=0deg
    joint=[[-1,[120mm,0,0],[0,0,bend]]]
    shape=skin(grid_sample(sleeve,16,48),joint,grid_sample(influence,16,48),method="dual")
    arm=sheet(shape,wrap="u").material(clay)
    wrist=box(1mm,1mm,1mm).material(clay)
        .offset(skin([[[240mm,0,0]]],joint,[1],method="dual")[0][0])
    table=box(400mm,20mm,200mm).material(clay).offset(120mm,-45mm,0)
"#;
    let vol = |s: &Scene| {
        let m = &s.parts["arm"].mesh;
        m.triangles
            .iter()
            .map(|tri| {
                let [a, b, c] = tri.map(|k| m.points[k].as_dvec3());
                a.dot(b.cross(c)) / 6.
            })
            .sum::<f64>()
    };
    let rest = scene(ARM);
    let initial = vol(&rest);
    assert!(initial > 0.);
    for bend in [20, 45, 75, 90] {
        let model = ARM.replace("bend=0deg", &format!("bend={bend}deg"));
        let pose = scene(&model);
        let mesh = &pose.parts["arm"].mesh;
        let wrist = pose.parts["wrist"].frame.p;
        let angle = (bend as f32).to_radians();
        let expected = Vec3::new(0.120 + 0.120 * angle.cos(), 0.120 * angle.sin(), 0.);
        assert!(expected.distance(wrist) < 1e-6);
        assert!(mesh.points.last().unwrap().distance(wrist) < 1e-6);
        assert!(!meshwright::surfaces_touch(
            &pose.parts["arm"],
            &pose.parts["table"]
        ));
        let change = (vol(&pose) / initial - 1.).abs();
        assert!(
            change < 0.005,
            "{bend} degrees, fractional volume change {change}"
        );
        let linear = scene(&model.replace("dual", "linear"));
        assert!((vol(&linear) / initial - 1.).abs() > change);
    }
    let low = scene(
        &ARM.replace("-45mm", "-36mm")
            .replace("bend=0deg", "bend=90deg"),
    );
    assert!(meshwright::surfaces_touch(
        &low.parts["arm"],
        &low.parts["table"]
    ));
}

#[test]
fn field_contacts_pressure_and_strain_limit() {
    let source = r#"asset Cover:
    clay=material()
    edge=25mm
    fn block(x,y,z) = max(x-edge,y-40mm)
    fn rest(u,v) = [u*65mm,43mm,(0.5-v)*20mm]
    cloth=settle(grid_sample(rest,12,4),pins=[[0,0],[0,4]],collider=block,
        floor=0,clearance=1mm,friction=0.25,steps=96,passes=10,dt=0.004,max_strain=0.25)
    cover=sheet(cloth,0.4mm).material(clay)
    lift=settle(grid_sample(rest,2,2),gravity=[0,0,0],pressure=4,steps=1,dt=0.01)
    datum=box(0.001,0.001,0.001).offset(lift[1][1]).material(clay)
"#;
    let mut tips = vec![];
    for edge in [25, 32] {
        let s = scene(&source.replace("edge=25mm", &format!("edge={edge}mm")));
        let m = &s.parts["cover"].mesh;
        let mut last = 0.;
        let mut contact = false;
        for i in 0..65 {
            let v = (m.points[i] + m.points[i + 65]) * 0.5;
            let clearance = (v.x - 0.001 * edge as f32).max(v.y - 0.040);
            assert!(clearance > 0.000999 && v.y > 0.000999, "{v}");
            if clearance < 0.00101 {
                contact = true;
            }
            if i == 38 {
                last = v.y;
            }
        }
        assert!(contact && last < 0.025, "contact {contact}, tip {last}");
        tips.push(last);
        assert!((s.parts["datum"].frame.p.y - 0.0434).abs() < 1e-6);
    }
    assert!(tips[1] > tips[0] + 0.002, "{tips:?}");
    assert!(
        parse(&source.replace("max_strain=0.25", "max_strain=0.000001"))
            .err()
            .unwrap()
            .contains("max_strain")
    );
    assert!(
        parse(&source.replace("collider=block", "collider=\"block\""))
            .err()
            .unwrap()
            .contains("bare fn name")
    );
}
