use meshwright::{
    camera::View,
    compile, parse,
    render::{pick_view, visual},
};
use std::fs;

#[test]
fn twelve_labeled_views_use_visible_points_and_replayable_cameras() {
    let source = r##"asset Test:
        paint = material("#AE7F23",0.24)
        black = material("#0C0D0F",0.42)
        shell = box(1,1,1,0.02).material(paint)
        inside = box(0.3,0.3,0.3).offset(y=0.1).material(black)
        port = box(0.12,0.08,0.25).offset(y=0.2,z=0.49).material(black)
    "##;
    let a = parse(source).unwrap();
    let scene = compile(&a, 0).unwrap();
    let dir = std::env::temp_dir().join(format!("mw-sheet-{}", std::process::id()));
    let result = visual::run(&a, &scene, &dir).unwrap();
    let data: serde_json::Value =
        serde_json::from_slice(&fs::read(result["report"].as_str().unwrap()).unwrap()).unwrap();
    let png = fs::read(result["sheet"].as_str().unwrap()).unwrap();
    let image = png::Decoder::new(png.as_slice()).read_info().unwrap();
    assert_eq!(image.info().width, data["width"].as_u64().unwrap() as u32);
    assert_eq!(image.info().height, data["height"].as_u64().unwrap() as u32);
    let tiles = data["tiles"].as_array().unwrap();
    assert_eq!(tiles.len(), 12);
    assert!(tiles.iter().any(|tile| tile["pass"] == "section:0.5"));
    let mut details = 0;
    for tile in tiles {
        let path = dir.join(tile["camera"].as_str().unwrap());
        let view = View::read(path.to_str().unwrap()).unwrap();
        assert_eq!(view.width, tile["rect"][2].as_u64().unwrap() as usize);
        if !tile["detail"].is_null() {
            details += 1;
            assert_ne!(tile["detail"]["part"], "inside");
            let hit = pick_view(&a, &scene, [view.width / 2; 2], &view).unwrap();
            assert_eq!(hit["id"], tile["detail"]["part"]);
            assert!(tile["detail"]["source"].is_string());
        }
    }
    assert_eq!(details, 3);
    fs::remove_dir_all(dir).unwrap();
}
