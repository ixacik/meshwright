use meshwright::{CompileCache, diagnostics, export, parse_file};
use serde_json::Value;
use std::{fs, path::PathBuf, process::Command};

struct Fixture(PathBuf);
impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("mw-export-{name}-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let pixels = [130, 130, 255].repeat(64);
        for (file, w, h) in [("a.png", 8, 8), ("copy.png", 8, 8), ("tall.png", 4, 16)] {
            fs::write(dir.join(file), export::png(w, h, &pixels).unwrap()).unwrap();
        }
        fs::write(
            dir.join("fixture.mesh"),
            r##"asset Shared:
    a = material("#EE8800", albedo_map="a.png", normal_map="a.png", emissive_map="copy.png")
    b = material("#FFBB33", albedo_map="copy.png", normal_map="a.png", clearcoat=0.7, clearcoat_map="copy.png")
    c = material(albedo_map="tall.png")
    one = box(1,1,1).material(a).spin(30)
    two = box(1,1,1).material(b).offset(x=1)
    three = box(1,1,1).material(c).offset(x=2)
"##,
        )
        .unwrap();
        Self(dir)
    }
    fn build(&self) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_meshwright"));
        cmd.current_dir(&self.0).args([
            "build",
            "fixture.mesh",
            "output",
            "--meshopt",
            "--ktx2",
            "--texture-lod",
        ]);
        cmd
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn glb(bytes: &[u8]) -> Value {
    assert_eq!(&bytes[..4], b"glTF");
    let end = 20 + u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[20..end]).unwrap()
}

#[test]
fn shared_images_preserve_color_space_dimensions_factors_and_live_slots() {
    let dir = Fixture::new("shared");
    let a = parse_file(dir.0.join("fixture.mesh")).unwrap();
    let mut cache = CompileCache::default();
    let scene = cache.compile(&a, 0).unwrap();
    let data = export::glb(&a, &scene).unwrap();
    let doc = glb(&data);
    assert_eq!(doc["images"].as_array().unwrap().len(), 3);
    assert_eq!(doc["textures"].as_array().unwrap().len(), 3);
    let pbr = |i: usize| &doc["materials"][i]["pbrMetallicRoughness"];
    let base = |i: usize| &pbr(i)["baseColorTexture"]["index"];
    assert_eq!(base(0), base(1));
    assert_ne!(base(0), base(2));
    assert_eq!(base(0), &doc["materials"][0]["emissiveTexture"]["index"]);
    assert_ne!(base(0), &doc["materials"][0]["normalTexture"]["index"]);
    let coat = &doc["materials"][1]["extensions"]["KHR_materials_clearcoat"];
    assert_eq!(coat["clearcoatRoughnessFactor"], 1.0);
    assert_eq!(coat["clearcoatTexture"], coat["clearcoatRoughnessTexture"]);
    assert_eq!(
        coat["clearcoatTexture"]["index"],
        doc["materials"][0]["normalTexture"]["index"]
    );
    assert_ne!(pbr(0)["baseColorFactor"], pbr(1)["baseColorFactor"]);
    let costs = diagnostics::costs(&scene);
    assert_eq!(costs["unique_images"], 3);
    assert_eq!(costs["total"]["texture_bytes"], 3 * 64 * 4);
    let maps = dir.0.join("textures");
    export::write_textures(&a, &scene, &maps).unwrap();
    assert_eq!(fs::read_dir(&maps).unwrap().count(), 4);
    let manifest: Value =
        serde_json::from_slice(&fs::read(maps.join("materials.json")).unwrap()).unwrap();
    assert_eq!(manifest["a"]["basecolor"], manifest["b"]["basecolor"]);
    assert_eq!(manifest["a"]["basecolor"], manifest["a"]["emissive"]);
    assert_eq!(manifest["a"]["normal"], manifest["b"]["clearcoat"]);
    let mut live = export::LiveEncoder::default();
    assert!(data == live.frame(&a, &scene).unwrap());
    let second = glb(&live.frame(&a, &scene).unwrap());
    assert_eq!(second["materials"], doc["materials"]);
    assert_eq!(
        second["images"],
        serde_json::json!([{"reuse":0},{"reuse":1},{"reuse":2}])
    );
    // A changed material with the same pixels still aliases its unchanged peer.
    let source = dir.0.join("fixture.mesh");
    let changed = fs::read_to_string(&source)
        .unwrap()
        .replace("#EE8800", "#2299CC");
    fs::write(&source, changed).unwrap();
    let b = parse_file(&source).unwrap();
    let scene = cache.compile(&b, 0).unwrap();
    let mixed = glb(&live.frame(&b, &scene).unwrap());
    assert_ne!(mixed["materials"][0], second["materials"][0]);
    assert_eq!(mixed["images"], second["images"]);
}

#[test]
fn unavailable_codec_leaves_previous_files_intact() {
    let dir = Fixture::new("missing");
    fs::create_dir(dir.0.join("output")).unwrap();
    let old = dir.0.join("output/model.glb");
    fs::write(&old, b"original").unwrap();
    let run = dir
        .build()
        .env("MW_GLTFPACK", dir.0.join("missing-gltfpack"))
        .output()
        .unwrap();
    assert!(!run.status.success());
    assert!(String::from_utf8_lossy(&run.stderr).contains("MW_GLTFPACK"));
    assert_eq!(fs::read(old).unwrap(), b"original");
}

#[test]
#[ignore = "requires native gltfpack via MW_GLTFPACK or PATH"]
fn native_packing_keeps_browser_files_and_compresses_all_lods() {
    let dir = Fixture::new("packed");
    let run = dir.build().output().unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    let report: Value = serde_json::from_slice(&run.stdout).unwrap();
    for (i, name) in ["model", "lod1", "lod2"].iter().enumerate() {
        let file = |tag: &str| fs::read(dir.0.join(format!("output/{name}{tag}.glb"))).unwrap();
        let raw = file("");
        let packed = file(".packed");
        let orig = glb(&raw);
        let doc = glb(&packed);
        assert!(orig["extensionsRequired"].is_null());
        assert_eq!(orig["images"][0]["mimeType"], "image/png");
        assert_eq!(report["packed"][i]["source_bytes"], raw.len());
        assert_eq!(report["packed"][i]["bytes"], packed.len());
        assert_eq!(
            report["packed"][i]["extensions_required"],
            doc["extensionsRequired"]
        );
        assert_eq!(doc["nodes"].as_array().unwrap().len(), 3);
        assert_eq!(doc["animations"][0]["name"], "one_spin");
        assert!(
            doc["bufferViews"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["extensions"]["EXT_meshopt_compression"].is_object())
        );
        for img in doc["images"].as_array().unwrap() {
            assert_eq!(img["mimeType"], "image/ktx2");
            let view = &doc["bufferViews"][img["bufferView"].as_u64().unwrap() as usize];
            let bin = 28 + u32::from_le_bytes(packed[12..16].try_into().unwrap()) as usize;
            let offset = bin + view["byteOffset"].as_u64().unwrap_or_default() as usize;
            assert_eq!(&packed[offset..offset + 12], b"\xABKTX 20\xBB\r\n\x1A\n");
        }
    }
}

#[test]
fn build_exports_full_detail_unless_coarse_levels_are_requested() {
    let dir = Fixture::new("levels");
    for flag in [None, Some("--all-lods"), Some("--texture-lod")] {
        let folder = dir.0.join(flag.unwrap_or("full"));
        let output = Command::new(env!("CARGO_BIN_EXE_meshwright"))
            .current_dir(&dir.0)
            .args(["build", "fixture.mesh", "--summary", "--strict"])
            .arg(&folder)
            .args(flag)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let summary: Value = serde_json::from_slice(&output.stdout).unwrap();
        let report: Value =
            serde_json::from_slice(&fs::read(folder.join("report.json")).unwrap()).unwrap();
        assert!(folder.join("model.glb").exists());
        assert_eq!(report["texture_lod"], flag == Some("--texture-lod"));
        for file in ["lod1.glb", "lod2.glb"] {
            assert_eq!(folder.join(file).exists(), flag.is_some());
        }
        for result in [report, summary] {
            let levels = result["lods"].as_array().unwrap();
            assert_eq!(levels.len(), if flag.is_some() { 2 } else { 0 });
        }
    }
}
