use meshwright::{EvaluationCache, compile, parse, parse_cached, parse_file};
use std::fs;

#[test]
fn half_grid_assembly_samples_and_slope_law() {
    let model = r#"asset Joined:
    ink = material()
    half = [[[0,0,0],[1,0,0]],[[0,1,0],[1,1,0]]]
    whole = reflect_grid(cat(slice(half,0,1),flip(slice(half,1,2))))
    point = grid_at(whole,0.75,0.25)
    normal = grid_normal(whole,0.75,0.25)
    slopes = [[0,0],[1,2],[2,2]]
    h = slope_integral(slopes,0.5,2)
    obj = panel(whole,-0.1*normal).material(ink)
    pin = box(0.1,0.1,0.1).offset(point+normal*h).material(ink)"#;
    let a = compile(&parse(model).unwrap(), 0).unwrap();
    assert_eq!(a.parts["pin"].frame.p.to_array(), [0.5, 0.25, 2.75]);
    assert_eq!(a.parts["obj"].bounds()[0].x, -1.);
    for (from, to) in [
        ("[0,0,0]", "[1,0,0]"),
        ("[2,2]", "[1,2]"),
        ("0.75", "5.0"),
        ("half,1,2", "half,1,4"),
    ] {
        assert!(parse(&model.replace(from, to)).is_err(), "{from}");
    }
}
#[test]
fn cache_tracks_nested_inputs_and_recovers_after_a_failed_edit() {
    let dir = std::env::temp_dir().join(format!("mw-grid-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("entry.mesh");
    let child = dir.join("lib.mesh");
    fs::write(&path,"asset Test:\n    include \"lib.mesh\"\n    mat = material()\n    pin = box(width(2),1,1).material(mat)").unwrap();
    let mut cache = EvaluationCache::default();
    for (i, s) in [
        "a=1\nfn gain(t)=a*t\nfn width(t)=gain(t)+1",
        "a=1\nfn gain(t)=a*t\nfn width(t)=gain(t)+1",
        "a=1\nfn gain(t)=a*t\nfn width(t)=gain(t)+2",
        "a=1\nfn gain(t)=a+t\nfn width(t)=gain(t)+2",
        "a=4\nfn gain(t)=a+t\nfn width(t)=gain(t)+2",
        "a=1\nfn width(t)=missing(t)",
        "fn width(t)=t+4",
    ]
    .iter()
    .enumerate()
    {
        fs::write(&child, s).unwrap();
        let mut deps = Vec::new();
        let warm = parse_cached(&path, &mut deps, Some(&mut cache));
        assert!(deps.contains(&child));
        if i == 5 {
            assert!(warm.is_err());
            continue;
        }
        assert!(warm.unwrap() == parse_file(&path).unwrap());
        if i == 1 {
            assert!(cache.hits() > 0);
        }
    }
    fs::remove_dir_all(&dir).unwrap();
}
