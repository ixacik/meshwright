//! Exercise the real authored assets, including coarser reconstructions.
//! Count topology on the welded geometry, before glTF splits render vertices.
use meshwright::{Compiler, Mesh, diagnostics, parse_file};
fn check_shell(m: &Mesh, holes: isize) {
    let mut links = vec![Vec::new(); m.points.len()];
    for &[a, b, c] in &m.triangles {
        links[a].push(b);
        links[b].push(c);
        links[c].push(a);
    }
    let mut stack = vec![0];
    let mut seen = vec![false; links.len()];
    while let Some(i) = stack.pop() {
        if !std::mem::replace(&mut seen[i], true) {
            stack.extend_from_slice(&links[i])
        }
    }
    assert!(seen.iter().all(|&x| x), "detached shell or unused vertex");
    let euler = m.points.len() as isize - m.triangles.len() as isize / 2;
    assert_eq!(euler, 2 - 2 * holes, "aperture count changed");
}
#[test]
fn automotive_benchmarks_keep_openings_at_every_lod() {
    for (name, part, holes) in [("bonnet", "skin", 2), ("alloy", "casting", 10)] {
        let asset = parse_file(format!("examples/{name}.mesh")).unwrap();
        let compiler = Compiler::new(&asset).unwrap();
        let mut previous = usize::MAX;
        for lod in 0..=2 {
            let scene = compiler.lod(lod).unwrap();
            assert!(scene.triangles < previous);
            previous = scene.triangles;
            assert_eq!(scene.groups.len(), 1, "{name} LOD {lod}");
            check_shell(&scene.parts[part].mesh, holes);
            if lod == 0 {
                let report = diagnostics::inspect(&scene, part, None).unwrap();
                assert_eq!(report["self_intersections"]["triangle_pairs"], 0, "{name}");
                if name == "alloy" {
                    assert_eq!(report["normal_split_edges"], 0, "smooth casting seam");
                }
                if name == "bonnet" {
                    assert!(report["symmetry"]["rms_mm"].as_f64().unwrap() < 0.1);
                }
            }
        }
    }
}

// Generate review artifacts only on request. The regular suite above checks
// the unmodified benchmark without writing to the author's output tree.
#[test]
#[ignore = "writes both wheel builds and a fixed-camera comparison to out/Spoke"]
fn spoke_review() {
    use meshwright::{camera::View, render};
    use serde_json::{Value, json};
    use std::{fs, process::Command, time::Instant};

    let dir = "out/Spoke";
    fs::create_dir_all(dir).unwrap();
    // Expose two design parameters on a copy of the canonical source.
    let mut template = include_str!("../examples/alloy.mesh")
        .replace("asset Alloy:", "asset AlloySpoke:")
        .replace("materials/factory.mesh", "../../examples/materials/factory.mesh")
        .replace("    hub = revolve", "    hub_diameter = 158mm\n    spoke_width = 1.0\n    growth = (hub_diameter - 158mm) / 2\n    hub = revolve");
    for r in [61, 67, 73, 79, 76, 70] {
        let needle = format!("[{r}mm,");
        let from = template.find("hub = revolve").unwrap();
        let loc = from + template[from..].find(&needle).unwrap();
        template.insert_str(loc + needle.len() - 1, "+growth");
    }
    let mut from = template.find("leading = profile_sweep").unwrap();
    for width in [42, 32, 23, 24, 39, 39, 26, 19, 20, 33] {
        let needle = format!(",[{width}mm,");
        let loc = from + template[from..].find(&needle).unwrap();
        template.insert_str(loc + needle.len() - 1, "*spoke_width");
        from = loc + needle.len();
    }
    let edited = template
        .replace("hub_diameter = 158mm", "hub_diameter = 170mm")
        .replace("spoke_width = 1.0", "spoke_width = 1.12");
    let view: View = serde_json::from_value(json!({
        "position":[0.88,0.12,0.57], "target":[0.,0.,0.183],
        "width":840, "projection":"orthographic","span":0.55,
        "crop":[187,0,653,840], "light":[0.3,1.,1.]
    }))
    .unwrap();
    view.save(&format!("{dir}/grazing.json")).unwrap();
    let mut images = Vec::new();
    let mut measurements = Vec::new();
    let mut baseline_rims = Vec::new();
    for (name, src) in [("base", template), ("edited", edited)] {
        let path = format!("{dir}/{name}.mesh");
        fs::write(&path, src).unwrap();
        let build = format!("{dir}/{name}");
        let start = Instant::now();
        let result = Command::new(env!("CARGO_BIN_EXE_meshwright"))
            .args(["build", &path, &build])
            .output()
            .unwrap();
        let seconds = start.elapsed().as_secs_f64();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        let summary: Value = serde_json::from_slice(&result.stdout).unwrap();
        let asset = parse_file(path).unwrap();
        let compiler = Compiler::new(&asset).unwrap();
        let mut levels = Vec::new();
        for lod in 0..=2 {
            let mut scene = compiler.lod(lod).unwrap();
            let casting = &scene.parts["casting"].mesh;
            check_shell(casting, 10);
            assert_eq!(scene.groups.len(), 1);
            let surface = diagnostics::inspect(&scene, "casting", None).unwrap();
            assert_eq!(surface["self_intersections"]["triangle_pairs"], 0);
            assert_eq!(surface["normal_split_edges"], 0);
            levels.push(json!({"lod":lod,"triangles":scene.triangles,"warnings":scene.warnings,"surface":surface}));
            let rim = &scene.parts["rim_face"].mesh;
            assert_eq!(scene.parts["rim_face"].material, "machined");
            let geometry = (&rim.points, &rim.triangles, &rim.normals);
            if let Some((points, triangles, normals)) = baseline_rims.get(lod as usize) {
                assert_eq!(geometry, (points, triangles, normals));
            } else {
                baseline_rims.push((
                    rim.points.clone(),
                    rim.triangles.clone(),
                    rim.normals.clone(),
                ));
            }
            if lod == 0 {
                images.push(render::render_view(&asset, &scene, &view, "beauty").unwrap());
                scene.parts.retain(|id, _| id == "casting");
                images.push(
                    render::render_view(&asset, &scene, &view, "studio-reflections:26").unwrap(),
                );
            }
        }
        measurements
            .push(json!({"source":name,"build_seconds":seconds,"build":summary,"levels":levels}));
    }
    fs::write(
        format!("{dir}/review.json"),
        serde_json::to_vec_pretty(&measurements).unwrap(),
    )
    .unwrap();
    let [_, _, w, h] = view.region();
    let stride = 2 * w + 8;
    let mut composite = vec![255; stride * (2 * h + 8) * 3];
    for (i, png) in images.iter().enumerate() {
        let mut reader = png::Decoder::new(png.as_slice()).read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size()];
        reader.next_frame(&mut pixels).unwrap();
        for (row, data) in pixels.chunks_exact(w * 3).enumerate() {
            let start = 3 * ((i % 2 * (h + 8) + row) * stride + i / 2 * (w + 8));
            composite[start..start + data.len()].copy_from_slice(data);
        }
    }
    let output = fs::File::create(format!("{dir}/comparison.png")).unwrap();
    let mut enc = png::Encoder::new(output, stride as u32, (2 * h + 8) as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.write_header()
        .unwrap()
        .write_image_data(&composite)
        .unwrap();
}
