//! Portable evidence. Embed only generated pass files. All plot coordinates
//! come from measured samples, with one shared scale across both directions.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use glam::Vec3;
use serde_json::Value;
use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
};

fn label(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(65)
        .collect::<String>()
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn departure(line: &Value, n: Vec3) -> Option<Vec<f32>> {
    if line["status"] != "complete" {
        return None;
    }
    let pts = line["samples"]
        .as_array()?
        .iter()
        .map(|s| serde_json::from_value::<Vec3>(s["world_mm"].clone()).ok())
        .collect::<Option<Vec<_>>>()?;
    let dir = (*pts.last()? - pts[0]).try_normalize()?;
    let up = (n - dir * n.dot(dir)).try_normalize()?;
    Some(pts.iter().map(|p| (*p - pts[0]).dot(up)).collect())
}

pub(super) fn write(out: &Path, r: &Value, lines: &[Value], n: Vec3) -> crate::Result<PathBuf> {
    let id = label(r["id"].as_str().unwrap_or(""));
    let visible = r["visible"].as_f64().map_or_else(
        || "No isolated pixels".into(),
        |x| format!("{:.1}% visible", 100. * x),
    );
    let height = if lines.is_empty() { 905 } else { 1150 };
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1216" height="{height}" font-family="sans-serif" font-size="16" fill="#d2e3ed"><rect width="100%" height="100%" fill="#121b26"/><text x="20" y="34" font-size="23" font-weight="600">{id}</text><text x="1196" y="34" text-anchor="end" fill="#87e0ce">{visible}</text>"##
    );
    let last = if r["grid"].is_null() {
        ("silhouette", "Silhouette")
    } else {
        ("transmission", "Transmitted grid  /  red unresolved")
    };
    for (i, (name, title)) in [
        ("assembly", "Assembly"),
        ("isolated", "Isolated"),
        ("depth", "Depth  /  orange occluded"),
        ("zebra", "Reflected stripes"),
        ("curvature", "Curvature"),
        last,
    ]
    .into_iter()
    .enumerate()
    {
        let x = 16 + i % 3 * 400;
        let y = 72 + i / 3 * 418;
        write!(svg, r#"<text x="{x}" y="{y}">{title}</text>"#).unwrap();
        if name == "depth" && r["depth_range_mm"].is_null() {
            continue;
        }
        let png =
            STANDARD.encode(fs::read(out.join(format!("{name}.png"))).map_err(|e| e.to_string())?);
        write!(svg,r#"<image x="{x}" y="{}" width="384" height="384" href="data:image/png;base64,{png}"/>"#,y+8).unwrap();
    }
    if !lines.is_empty() {
        let profiles = lines
            .iter()
            .map(|line| departure(line, n))
            .collect::<Vec<_>>();
        let peak = profiles
            .iter()
            .flatten()
            .flatten()
            .copied()
            .map(f32::abs)
            .fold(0.01, f32::max);
        write!(svg,r##"<text x="20" y="926" fill="#87e0ce">Normal departure from chord  /  ±{peak:.2} mm  /  nine samples per complete section</text>"##).unwrap();
        for (i, (line, profile)) in lines.iter().zip(profiles).enumerate() {
            let x = 24 + i % 5 * 238;
            let y = 994 + i / 5 * 100;
            let axis = label(line["axis"].as_str().unwrap_or(""));
            let station = line["station"].as_f64().unwrap_or_default();
            write!(svg,r##"<text x="{x}" y="{}">{axis} = {station:.2}</text><path d="M{x} {y}h210" stroke="#516578"/>"##,y-37).unwrap();
            if let Some(samples) = profile {
                let mut points = String::new();
                for (j, p) in samples.iter().enumerate() {
                    write!(
                        points,
                        "{:.2},{:.2} ",
                        x as f32 + 26.25 * j as f32,
                        y as f32 - 29. * p / peak
                    )
                    .unwrap();
                }
                write!(svg,r##"<polyline points="{points}" stroke="#87e0ce" stroke-width="2.5" fill="none"/>"##).unwrap();
            } else {
                write!(
                    svg,
                    r##"<text x="{x}" y="{}" fill="#ffa779">Incomplete</text>"##,
                    y + 20
                )
                .unwrap();
            }
        }
    }
    svg.push_str("</svg>");
    let path = out.join("sheet.svg");
    fs::write(&path, svg).map_err(|e| e.to_string())?;
    Ok(path)
}
