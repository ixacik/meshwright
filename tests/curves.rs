use glam::Vec2;
use meshwright::{compile, parse, spec::Form};

const HEAD: &str = "asset Test:\n    paint = material(\"#AEABA6\", 0.4)\n";

fn points(expr: &str) -> Vec<Vec2> {
    let source =
        format!("{HEAD}    outline = {expr}\n    badge = extrude(outline,1mm).material(paint)");
    let spec = parse(&source).unwrap();
    let Form::Extrude { polygon, .. } = &spec.parts[0].form else {
        panic!("expected extrude")
    };
    polygon.clone()
}

#[test]
fn exact_matching_to_json_and_all_lods() {
    // The arc starts on the previous point, and the mirrored half shares two endpoints.
    let source = format!(
        r#"{HEAD}    lip = path([0,0], [3,0], arc([3,1],1,-90,90,2), [2,2], [2,3], [0,3])
    full = mirror2(lip,"x",join=true)
    piece = profile_loft([[0,full],[1,full]],smooth=false).material(paint)
"#
    );
    let obj = parse(
        r##"{ "name":"Test","materials":{"paint":{"color":"#AEABA6","roughness":0.4}},"parts":[
      {"id":"piece","material":"paint","form":{"profile_loft":{"smooth":false,"sections":[
        [0,[[0,0],[3,0],[4,1],[3,2],[2,2],[2,3],[0,3],[-2,3],[-2,2],[-3,2],[-4,1],[-3,0]]],
        [1,[[0,0],[3,0],[4,1],[3,2],[2,2],[2,3],[0,3],[-2,3],[-2,2],[-3,2],[-4,1],[-3,0]]]
      ]}}}]}"##,
    )
    .unwrap();
    let mesh = parse(&source).unwrap();
    assert!(mesh.parts[0].form == obj.parts[0].form);
    for lod in 0..=2 {
        let a = compile(&mesh, lod).unwrap();
        let b = compile(&obj, lod).unwrap();
        assert_eq!(a.parts["piece"].mesh.points, b.parts["piece"].mesh.points);
        assert_eq!(
            a.parts["piece"].mesh.triangles,
            b.parts["piece"].mesh.triangles
        );
    }
}

#[test]
fn asymmetric_corners_and_capsule() {
    let p = points("rounded_rect(24,12,[2,1,1,2],steps=[4,2,2,4],center=[-1,2])");
    assert_eq!(p.len(), 16);
    assert_eq!(p[0], Vec2::new(9., -4.));
    assert_eq!(p[4], Vec2::new(11., -2.));
    assert_eq!(p[7], Vec2::new(10., 8.));
    assert_eq!(points("rounded_rect(10,4,2,4)").len(), 18);
    let screen = format!(
        "{HEAD}    outline = rounded_rect(345.6mm,223.4mm,[9.72mm,0.38mm,0.38mm,9.72mm],[14,3,3,14])\n    display = extrude(outline,0.075mm).material(paint)"
    );
    compile(&parse(&screen).unwrap(), 0).unwrap();
}

#[test]
fn path_assembly_and_miter_offsets_are_winding_independent() {
    let p = points("path([1,0],line([1,0],[1,1]),[[0,1],[0,0]],[1,0])");
    assert_eq!(p, [Vec2::X, Vec2::ONE, Vec2::Y, Vec2::ZERO]);
    let a = points("offset2(rounded_rect(4,4,0),1)");
    let b = points("reverse2(offset2(reverse2(rounded_rect(4,4,0)),1))");
    assert_eq!(a, b);
    assert_eq!(a, points("rounded_rect(6,6,0)"));
    assert_eq!(
        points("transform2(rounded_rect(2,2,0),scale=[2,1],rotate=90deg,offset=[3,4])")[0],
        Vec2::new(4., 6.)
    );
}

#[test]
fn bounded_chord_error() {
    let p = points("arc([0,0],1,0,360,tolerance=0.005)");
    assert!(p.len() > 8);
    assert_ne!(p.first(), p.last());
    for (a, b) in p.iter().zip(p.iter().cycle().skip(1)) {
        assert!(1. - ((*a + *b) * 0.5).length() <= 0.005);
    }
    let b = points("bezier([[0,0],[1,2],[2,0]],tolerance=0.002)");
    for pair in b.windows(2) {
        let q = pair[0].lerp(pair[1], 0.5);
        assert!((q.y - q.x * (2. - q.x)).abs() < 0.00201);
    }
}

#[test]
fn svg_paths_support_relative_coords_smooth_controls_and_arcs() {
    assert_eq!(
        points(r#"svg_path("m0,0 1e1,0 v10H0z",scale=1mm)"#),
        points("path([0,0],[1cm,0],[1cm,1cm],[0,1cm])")
    );
    assert_eq!(
        points(r#"svg_path("M0 0 q1 2 2 0 t2 0 C5 1 5 1 6 0 s1-1 2 0",steps=4)"#),
        points(
            "path(bezier([[0,0],[1,2],[2,0]],4),bezier([[2,0],[3,-2],[4,0]],4),bezier([[4,0],[5,1],[5,1],[6,0]],4),bezier([[6,0],[7,-1],[7,-1],[8,0]],4))"
        )
    );
    let e = points(r#"svg_path("M-2,0 A2,1 0 0 1 2,0 a2 1 0 0 1 -4,0Z",steps=4)"#);
    assert_eq!(e.len(), 8);
    assert!(e[2].distance(-Vec2::Y) < 1e-6);
    assert!(e[6].distance(Vec2::Y) < 1e-6);
    let q = points(r#"svg_path("M1 0A1 1 0 0 1 0 1",steps=2)"#);
    assert!(q[1].distance(Vec2::splat(0.5f32.sqrt())) < 1e-6);
}

#[test]
fn scalar_helpers_use_degrees_and_can_nest() {
    let p = points(
        "line([sqrt(4),max(abs(-2),min(4,3))],[clamp(tan(45deg),0,1),sin(atan2(1,1))+cos(45)])",
    );
    assert_eq!(p[0], Vec2::new(2., 3.));
    assert!(p[1].distance(Vec2::new(1., 2f32.sqrt())) < 1e-6);
}

#[test]
fn errors_are_local_and_bounded() {
    for (e, message) in [
        ("arc([0,0],1,0,90,50000)", "steps"),
        ("arc([0,0],1,0,90,tolerance=0.0000000001)", "tolerance"),
        ("rounded_rect(12,6,[2,2])", "four corner"),
        ("rounded_rect(3,3,2)", "non-overlapping"),
        ("bezier([[0,0],[1,1]])", "quadratic"),
        ("offset2(rounded_rect(2,2,0),-1.1)", "collapses"),
        ("line([0,0],[0,0])", "distinct"),
        (r#"svg_path("M0 0 A1 1 0 2 2 0 0")"#, "flag"),
        (r#"svg_path("M0 0 L1 0 Z M2 2 l1 1 z")"#, "one svg_path"),
        (r#"svg_path("M0 0 Q1 1 ⌘")"#, "number"),
        ("clamp(0,1,-1)", "lo exceeds hi"),
    ] {
        let err = parse(&format!("{HEAD}    outline = {e}")).err().unwrap();
        assert!(
            err.contains("input:3") && err.contains(message),
            "{e}: {err}"
        );
    }
}

#[test]
fn parameterized_profiles_in_components_and_loops() {
    let source = format!(
        r#"{HEAD}    radius = 3mm
    fn cap(w,d) = rounded_rect(w,d,radius,steps=4)
    fn section(h,w) = [h,cap(w,12mm)]
    component button(w) = profile_loft([section(0,w),section(2mm,w-1mm)],smooth=false).material(paint)
    for i in range(3):
        part = button(18mm+i*1mm).offset(x=i*20mm)
"#
    );
    let mesh = parse(&source).unwrap();
    assert_eq!(mesh.parts.len(), 3);
    let scene = compile(&mesh, 0).unwrap();
    let mut widths = scene
        .parts
        .values()
        .map(|p| {
            p.mesh
                .points
                .iter()
                .map(|q| q.x.abs() * 2.)
                .fold(0., f32::max)
        })
        .collect::<Vec<_>>();
    widths.sort_by(f32::total_cmp);
    for (w, mm) in widths.iter().zip([18., 19., 20.]) {
        assert!((w * 1000. - mm).abs() < 0.0001);
    }
}

#[test]
fn value_functions_are_bounded_and_scoped() {
    let src = format!(
        "{HEAD}    fn delta(x) = x-1\n    fn f(x,y) = delta(y)+x\n    x = 10\n    width = f(y=3,x=2)\n    shape = box(width,x,2).material(paint)"
    );
    let spec = parse(&src).unwrap();
    assert!(matches!(
        spec.parts[0].form,
        Form::Box {
            width: 4.,
            height: 10.,
            ..
        }
    ));
    let src = format!("{HEAD}    fn bad(x) = bad(x)\n    width = bad(1)");
    assert!(parse(&src).err().unwrap().contains("recursive function"));
    let src = format!("{HEAD}    fn f(a,b) = a+b\n    width = f(1)");
    assert!(parse(&src).err().unwrap().contains("f expects"));
}

#[test]
fn full_examples_in_the_curve_guide_compile() {
    let source = include_str!("../docs/curves.md");
    let mut count = 0;
    for block in source.split("```python\n").skip(1) {
        let snippet = block.split("```").next().unwrap();
        if snippet.starts_with("asset ") {
            let model = parse(snippet).unwrap();
            compile(&model, 0).unwrap();
            count += 1;
        }
    }
    assert_eq!(count, 4);
}

fn loops(operation: &str) -> Vec<Vec<Vec2>> {
    let src = format!(
        "{HEAD}    outlines = {operation}\n    for outline in outlines:\n        piece = extrude(outline,1mm).material(paint)\n"
    );
    parse(&src)
        .unwrap()
        .parts
        .into_iter()
        .map(|p| {
            if let Form::Extrude { polygon, .. } = p.form {
                polygon
            } else {
                panic!("expected extrude")
            }
        })
        .collect()
}
fn area(p: &[Vec2]) -> f32 {
    p.iter()
        .zip(p.iter().cycle().skip(1))
        .map(|(a, b)| a.perp_dot(*b) * 0.5)
        .sum()
}

#[test]
fn clipping_preserves_disconnected_regions_and_hole_winding() {
    let p = loops("subtract2(rounded_rect(10,6,0),rounded_rect(2,8,0))");
    assert_eq!(p.len(), 2);
    assert!(p.iter().all(|s| area(s) == 24.));
    let p = loops("subtract2(rounded_rect(10,6,0),reverse2(rounded_rect(2,2,0)))");
    assert_eq!(p.len(), 2);
    assert_eq!((area(&p[0]), area(&p[1])), (60., -4.));
    let p = loops(
        "intersect2(svg_path(\"M0 0 H10 V6 H8 V2 H2 V6 H0Z\"),rounded_rect(12,2,0,center=[5,4]))",
    );
    assert_eq!(p.len(), 2);
    assert!(p.iter().all(|s| area(s) == 4.));
}

#[test]
fn clipping_handles_shared_edges_and_exact_corners() {
    for (op, expected) in [("intersect2", 4.), ("union2", 12.), ("subtract2", 4.)] {
        let p = loops(&format!(
            "{op}(rounded_rect(4,2,0),rounded_rect(4,2,0,center=[2,0]))"
        ));
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].len(), 4);
        assert_eq!(area(&p[0]), expected);
    }
    assert!(loops("intersect2(rounded_rect(4,2,0),rounded_rect(4,2,0,center=[4,0]))").is_empty());
    assert!(loops("subtract2(rounded_rect(4,2,0),rounded_rect(4,2,0))").is_empty());
    let p = loops("subtract2(rounded_rect(6,4,0),rounded_rect(2,2,0,center=[0,1]))");
    assert_eq!(p[0].len(), 8);
    assert_eq!(area(&p[0]), 20.);
}

#[test]
fn spline_knots_endpoint_controls_and_loop() {
    let curve = points("spline2([[0,0],[3,2],[6,0]],4,tangents=[[0,3],[0,-3]])");
    assert_eq!(
        curve,
        points("path(bezier([[0,0],[0,1],[2,2],[3,2]],4),bezier([[3,2],[4,2],[6,1],[6,0]],4))")
    );
    let cycle = points("spline2([[1,0],[0,1],[-1,0],[0,-1]],4,closed=true)");
    assert_eq!(cycle.len(), 16);
    assert_eq!(cycle[4], Vec2::Y);
    assert!(cycle[1].distance(cycle[15] * Vec2::new(1., -1.)) < 1e-6);
    let src = format!(
        "{HEAD}    broken = spline2([[0,0],[1,1],[0,2]],closed=true,tangents=[[0,1],[0,-1]])"
    );
    assert!(parse(&src).err().unwrap().contains("one tangent per knot"));
}

#[test]
fn clipping_area_identities_for_rotated_curves() {
    let a = "rounded_rect(24,16,[2,3,1,1])";
    let b = "transform2(rounded_rect(20,12,2),rotate=37,offset=[7,3])";
    let area_a = area(&points(a));
    let area_b = area(&points(b));
    let total = |op: &str| {
        loops(&format!("{op}({a},{b})"))
            .iter()
            .map(|p| area(p))
            .sum::<f32>()
    };
    let common = total("intersect2");
    assert!(common > 0. && common < area_b);
    assert!((total("subtract2") + common - area_a).abs() < 0.001);
    assert!((total("union2") + common - area_a - area_b).abs() < 0.001);
    for e in [
        "intersect2([[0,0],[1,1],[0,1],[1,0]],rounded_rect(3,3,0))",
        "union2(rounded_rect(2,2,0),rounded_rect(2,2,0,center=[2,2]))",
    ] {
        assert!(parse(&format!("{HEAD}    outlines = {e}")).is_err());
    }
}
