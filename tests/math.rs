use meshwright::{compile, parse, spec::Form};

const HEAD: &str = "asset Test:\n    paint = material(\"#AEABA6\", 0.4)\n";

fn number(defs: &str, expr: &str) -> f32 {
    let source =
        format!("{HEAD}{defs}    result = {expr}\n    test = box(result,1,1).material(paint)");
    let obj = parse(&source).unwrap();
    let Form::Box { width, .. } = obj.parts[0].form else {
        panic!()
    };
    width
}

#[test]
fn grid_has_identical_json_lowering_and_final_positions() {
    let source = format!(
        "{HEAD}    fn xyz(u,v,h) = [2*u-1,h*u*(1-u),1-2*v]\n    sheet = panel(grid_sample(xyz,2,1,1),[0,-0.01,0]).material(paint)"
    );
    let obj = parse(&source).unwrap();
    let expected=parse(r##"{"name":"Test","materials":{"paint":{"color":"#AEABA6","roughness":0.4}},"parts":[{"id":"sheet","material":"paint","form":{"panel":{"rows":[[[-1,0,1],[0,0.25,1],[1,0,1]],[[-1,0,-1],[0,0.25,-1],[1,0,-1]]],"back":[0,-0.01,0]}}}]}"##).unwrap();
    assert!(obj.parts[0].form == expected.parts[0].form);
    for lod in 0..=2 {
        let a = compile(&obj, lod).unwrap();
        let b = compile(&expected, lod).unwrap();
        assert_eq!(a.parts["sheet"].mesh.points, b.parts["sheet"].mesh.points);
    }
}
#[test]
fn samplers_nest_and_keep_ends_distinct() {
    let defs = "    fn section(t,r) = [r*cos(t),r*sin(t)]\n    fn ring_at(u,r) = [u,path_sample(section,0,360,16,r)]\n    sections = sample(ring_at,3,-1,4,0.25)\n";
    assert_eq!(number(defs, "len(sections)"), 5.);
    assert_eq!(number(defs, "len(sections[1][1])"), 16.);
    assert_eq!(number(defs, "sections[4][0]"), -1.);
    assert_eq!(number(defs, "sections[2][1][4][1]"), 0.25);
    assert_eq!(number(defs, "section(90,2)[1]"), 2.);
}
#[test]
fn uneven_stations_preserve_monotonicity_and_plateaus() {
    let defs = "    rows = [[0,0,0],[1,2,1],[2,2,2],[5,1,3]]\n    fn rail(s) = [s,pchip(rows,s)]\n";
    assert_eq!(number(defs, "pchip(rows,-5)"), 0.);
    assert_eq!(number(defs, "interp(rows,9)"), 1.);
    assert_eq!(number(defs, "interp(rows,3.5,2)"), 2.5);
    assert_eq!(number(defs, "pchip(rows,0.5)"), 1.375);
    let obj = parse(&format!(
        "{HEAD}{defs}    part = extrude(sample(rail,0,5,50),1).material(paint)"
    ))
    .unwrap();
    let Form::Extrude { polygon, .. } = &obj.parts[0].form else {
        panic!()
    };
    assert!(polygon[..=10].windows(2).all(|p| p[1].y >= p[0].y));
    assert!(polygon[10..=20].iter().all(|p| p.y == 2.));
    assert!(polygon[20..].windows(2).all(|p| p[1].y <= p[0].y));
}
#[test]
fn vector_arithmetic_and_scalar_easing() {
    assert_eq!(number("", "mix([1,2],-[5,4],0.5)[1]"), -1.);
    assert_eq!(number("", "(2*[1,3]-[1,2]/4)[1]"), 5.5);
    assert_eq!(number("", "round(exp(0)+pow(2,3))*sign(-9)"), -9.);
    assert_eq!(number("", "smoothstep(2,-2,1)"), 0.15625);
}
#[test]
fn invalid_expressions_identify_the_failing_sample() {
    for (expr, msg) in [
        ("grid_sample(f,512,512)", "150000"),
        ("grid_sample(f,2,0)", "intervals"),
        ("sample(f,0,1,2)", "parameters"),
        ("sample(f,0,1,2,0.5)", "at sample [0,1]"),
        ("sample(absent,0,1,2)", "expected a defined fn"),
        ("pchip([[1,0],[1,1]],1)", "increase strictly"),
        ("interp([[0,1],[1,2]],1,2)", "missing column"),
        ("[0,1]*[0,1,2]", "vectors"),
        ("[1,2][2]", "out of range"),
    ] {
        let text = format!("{HEAD}    fn f(x,y) = 1/(x-y)\n    value = {expr}");
        let err = parse(&text).err().unwrap();
        assert!(err.contains(msg), "{expr}: {err}");
    }
}

#[test]
fn derivative_normals_and_root() {
    let defs = "    fn moving(t,k) = [t*k,t*t,0]\n    fn patch_at(u,v,h) = [u,h*u,-v]\n    fn balance(t,k) = t*t-k\n";
    assert!((number(defs, "derivative(moving,5,0.01,2)[1]") - 10.).abs() < 1e-6);
    assert!(
        (number(defs, "surface_normal(patch_at,0,1,0.001,1)[1]") - 0.5_f32.sqrt()).abs() < 1e-6
    );
    assert!((number(defs, "solve_root(balance,0,4,2)") - 2f32.sqrt()).abs() < 1e-6);
    assert_eq!(number(defs, "solve_root(balance,2,4,4)"), 2.);
}
#[test]
fn operators_handle_frames_and_matrices() {
    let defs = "    xy = [[0,-1],[1,0]]\n    a = [1,2,3]\n";
    assert_eq!(number(defs, "matmul(xy,matmul(xy,[2,3]))[1]"), -3.);
    assert_eq!(number(defs, "matmul(xy,xy)[1][1]"), -1.);
    assert_eq!(number(defs, "dot(a,[4,5,6])"), 32.);
    assert_eq!(number(defs, "cross(a,[4,5,6])[1]"), 6.);
    assert_eq!(number(defs, "length([3,4])"), 5.);
    assert_eq!(number(defs, "normalize([3,4])[0]"), 0.6);
    assert_eq!(number(defs, "distance([3,1],[0,5])"), 5.);
    assert_eq!(number(defs, "project_plane(a,[9,8,7],[0,2,0])[1]"), 8.);
    assert_eq!(
        number(defs, "intersect_plane(a,[1,2,0],[9,8,7],[0,2,0])[0]"),
        4.
    );
}
#[test]
fn path_fractions_use_arc_length() {
    let defs = "    rail = [[0,0],[0,0],[3,0],[3,1]]\n";
    assert_eq!(number(defs, "arc_length(rail)"), 4.);
    assert_eq!(number(defs, "arc_point(rail,0.5)[0]"), 2.);
    assert_eq!(number(defs, "arc_point(rail,1)[1]"), 1.);
    assert_eq!(number(defs, "project_path(rail,[1,0.3])[1]"), 0.);
    assert_eq!(number(defs, "project_path(rail,[4,0.3])[1]"), 0.3);
}
#[test]
fn projections_and_hits_give_point_uv_and_distance() {
    let defs = "    fn sheet(u,v) = [u*10,0,v*2]\n    grid = grid_sample(sheet,4,3)\n    hit = intersect_grid(grid,[4,3,1],[0,-1,0])\n    edge = project_grid(grid,[-3,4,1])\n";
    assert_eq!(number(defs, "hit[0][0]"), 4.);
    assert_eq!(number(defs, "hit[1][0]"), 0.4);
    assert_eq!(number(defs, "hit[1][1]"), 0.5);
    assert_eq!(number(defs, "hit[2]"), 3.);
    assert_eq!(number(defs, "edge[0][0]"), 0.);
    assert_eq!(number(defs, "edge[1][1]"), 0.5);
    assert_eq!(number(defs, "edge[2]"), 5.);
}
#[test]
fn singular_geometry_errors_are_local() {
    for (expr, msg) in [
        ("matmul([[1,2],[3,4]],[1,2,3])", "expected 2 entries"),
        ("derivative(g,0,0)", "step"),
        ("solve_root(g,-1,1)", "bracket"),
        ("project_grid([[[1,2,3]],[[1,2,3]]],[0,0,0])", "rectangular"),
        ("normalize([0,0])", "singular"),
        (
            "intersect_plane([0,0,0],[1,0,0],[0,1,0],[0,1,0])",
            "parallel",
        ),
        (
            "intersect_grid(grid_sample(sheet,2,2),[0,1,0],[0,1,0])",
            "hit",
        ),
    ] {
        let text =
            format!("{HEAD}    fn g(t) = t*t+1\n    fn sheet(u,v) = [u,0,v]\n    value = {expr}");
        let err = parse(&text).err().unwrap();
        assert!(err.contains(msg), "{expr}: {err}");
    }
}
#[test]
fn integer_sampling_preserves_indices() {
    let source = "    indices = range(23)\n    fn pick(i) = indices[i]\n";
    assert_eq!(number(source, "sample(pick,0,22,22)[15]"), 15.);
    assert_eq!(number(source, "path_sample(pick,22,0,22)[15]"), 7.);
}
#[test]
fn root_precision_survives_asymmetric_residuals() {
    // At x=50 the residual is tiny relative to f(100) but far from the root.
    let defs = "    fn exponential(t) = exp(t)-exp(2)\n";
    assert!((number(defs, "solve_root(exponential,0,100)") - 2.).abs() < 1e-6);
}

#[test]
fn reused_sample_bindings_obey_keyword_order_and_shadowing() {
    let defs = "    rows = [[0,0],[1,1]]\n    fn pick(t,rows) = pchip(rows,t)\n    fn skew(t,scale) = pchip(rows,t)+scale*pick(rows=[[0,1],[1,2]],t=t)\n    fn line_at(u,v) = [skew(v,2),skew(scale=2,t=v),skew(u,4)]\n    net = grid_sample(line_at,6,6)\n";
    assert_eq!(number(defs, "net[3][0][0]"), 3.5);
    assert_eq!(number(defs, "net[3][0][1]"), 3.5);
    assert_eq!(number(defs, "net[3][0][2]"), 4.);
}
