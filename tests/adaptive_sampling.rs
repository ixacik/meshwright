use meshwright::{compile, parse, spec::Form};

const HEAD: &str = "asset Adaptive:\n    white = material(\"#FCFCFD\",0.3)\n";

fn grid(body: &str, expr: &str) -> Vec<Vec<glam::Vec3>> {
    let model = parse(&format!(
        "{HEAD}    fn shape(u,v) = {body}\n    strip = panel({expr},[0,-2mm,0]).material(white)"
    ))
    .unwrap();
    let Form::Panel { rows, .. } = &model.parts[0].form else {
        panic!()
    };
    rows.clone()
}

#[test]
fn example_is_deterministic_and_anisotropic() {
    let source = include_str!("../docs/adaptive.md");
    let text = source
        .split_once("```python\n")
        .unwrap()
        .1
        .split("```")
        .next()
        .unwrap();
    let model = parse(text).unwrap();
    let Form::Panel { rows, .. } = &model.parts[0].form else {
        panic!()
    };
    assert_eq!(rows.len(), 2);
    assert!(rows[0].len() > 10);
    assert!(rows[0].iter().any(|p| p.x == 0.));
    for pair in rows[0].windows(2) {
        let x = (pair[0].x + pair[1].x) * 0.5;
        let y = 0.042 * ((x / 0.24 + 0.5) * std::f32::consts::PI).sin();
        let delta = pair[1] - pair[0];
        let normal = glam::Vec3::new(-delta.y, delta.x, 0.).normalize();
        assert!((glam::Vec3::new(x, y, 0.) - pair[0]).dot(normal).abs() <= 0.0000501);
    }
    assert!(model.parts[0].form == parse(text).unwrap().parts[0].form);
    for lod in 0..=2 {
        compile(&model, lod).unwrap();
    }
}
#[test]
fn saddle_and_internal_wave_refine_even_with_flat_edges() {
    let expr = "fair_grid(shape,1,1,0.01,90)";
    for equation in ["[u,u*v,-v]", "[u,sin(u*360)*sin(v*360),-v]"] {
        let rows = grid(equation, expr);
        assert!(rows.len() > 2 && rows[0].len() > 2);
        assert!(rows.iter().all(|r| r.len() == rows[0].len()));
    }
}
#[test]
fn straight_runs_and_supplied_corners_stay_exact() {
    let rows = grid(
        "[u,abs(u-0.37),-v]",
        "fair_grid(shape,[0,0.37,1],1,0.001mm,1)",
    );
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].len(), 3);
    assert_eq!(rows[0][1].y, 0.);
}
#[test]
fn curve_turn_limit_controls_faceting_on_a_loose_distance_budget() {
    let source = format!(
        "{HEAD}    fn quarter(t,r) = [r*cos(t),r*sin(t)]\n    a = extrude(fair_sample(quarter,[0,90],1,4,0.5),0.01).material(white)"
    );
    let model = parse(&source).unwrap();
    let Form::Extrude { polygon, .. } = &model.parts[0].form else {
        panic!()
    };
    assert_eq!(polygon.len(), 33);
}
#[test]
fn errors_are_local_and_bounded() {
    for (expr, msg) in [
        ("fair_sample(line_at,1,0,10)", "positive chord"),
        ("fair_sample(line_at,[0,1,1],1,10)", "strictly increasing"),
        ("fair_grid(surface_at,500,500,1,10)", "point limit"),
        ("fair_sample(line_at,1,0.00001,2)", "hard corner"),
    ] {
        let source = format!(
            "{HEAD}    fn line_at(t) = [t,abs(t-0.333333)]\n    fn surface_at(u,v) = [u,v,1]\n    out = {expr}"
        );
        let e = parse(&source).err().unwrap();
        assert!(e.contains(msg), "{e}");
    }
}
#[test]
fn shared_knots_reproduce_the_same_geometry() {
    let source = format!(
        "{HEAD}    fn rail(u) = [u,sin(u*90)]\n    fn patch_at(u,v) = [u,sin(u*90),-v]\n    cuts = fair_knots(rail,1,0.01,12)\n    axes = fair_grid_knots(patch_at,1,1,0.01,12)\n    fn station(i,j) = patch_at(cuts[i],axes[1][j])\n    fn section(j) = sample(station,0,len(cuts)-1,len(cuts)-1,j)\n    copy = panel(sample(section,0,1,1),[0,-0.01,0]).material(white)\n    original = panel(fair_grid(patch_at,1,1,0.01,12),[0,-0.01,0]).material(white)"
    );
    let model = parse(&source).unwrap();
    assert!(model.parts[0].form == model.parts[1].form);
}
