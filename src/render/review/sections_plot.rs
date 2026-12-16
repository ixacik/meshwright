//! Bounded, camera-independent evidence for the two profile checks.
//! Each named rule gets one representative. Failed rules take priority.
use super::{
    geometry::Audit,
    probes::{self, Axis},
};
use crate::{Result, Scene};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fmt::Write, path::Path};

const LIMIT: usize = 12;

pub(super) fn write(
    asset: &super::Asset,
    scene: &Scene,
    audit: &mut Audit,
    output: &Path,
) -> Result<()> {
    for (number, issue) in audit
        .issues
        .iter_mut()
        .filter(|v| v["kind"] == "access")
        .take(8)
        .enumerate()
    {
        let path = output.join(format!("access-{:03}.svg", number + 1));
        let m = &issue["measurement"];
        let plot = access_slice(scene, m, &issue["position"])?;
        std::fs::write(&path, plot).map_err(|e| format!("{}: {e}", path.display()))?;
        let link = json!({"path":path,"representative":m["part"]});
        if let Some(check) = audit
            .checks
            .iter_mut()
            .find(|c| c["kind"] == "access" && c["part"] == m["part"] && c["name"] == m["name"])
        {
            check["section_plot"] = link.clone();
        }
        issue["measurement"]["section_plot"] = link;
    }
    for (number, issue) in audit
        .issues
        .iter_mut()
        .filter(|v| v["kind"] == "possible_roll")
        .take(4)
        .enumerate()
    {
        let path = output.join(format!("suspected-roll-{:03}.svg", number + 1));
        let id = issue["part"].as_str().ok_or("missing roll part")?;
        let mut check = issue["measurement"].clone();
        check["name"] = json!("Repeated cross-slope");
        check["kind"] = json!("profile");
        let count = check["affected"].as_u64().unwrap_or(1) as usize;
        let svg = draw(asset, scene, &check, id, 0, count);
        std::fs::write(&path, svg).map_err(|e| format!("{}: {e}", path.display()))?;
        issue["measurement"]["section_plot"] =
            json!({"path":path,"representative":id,"affected":count});
    }
    let mut groups = BTreeMap::<String, Vec<usize>>::new();
    for (i, c) in audit.checks.iter().enumerate() {
        if c["kind"] == "profile" || c["kind"] == "row_profile" {
            groups
                .entry(c["name"].as_str().unwrap().to_owned())
                .or_default()
                .push(i);
        }
    }
    let mut groups = groups.into_iter().collect::<Vec<_>>();
    let failed = |i: &usize| audit.checks[*i]["ok"] == false;
    groups.sort_by_key(|(_, indices)| (!indices.iter().any(failed), indices[0]));
    let mut links = BTreeMap::new();
    for (i, (name, indices)) in groups.into_iter().take(LIMIT).enumerate() {
        let failures = indices
            .iter()
            .filter(|&&j| audit.checks[j]["ok"] == false)
            .count();
        let selected = indices
            .iter()
            .find(|&&j| audit.checks[j]["ok"] == false)
            .unwrap_or(&indices[0]);
        let check = &audit.checks[*selected];
        let id = check["part"]
            .as_str()
            .or_else(|| check["frame"].as_str())
            .unwrap();
        let path = output.join(format!("profile-{:03}.svg", i + 1));
        let link =
            json!({"path":path,"representative":id,"tested":indices.len(),"failed":failures});
        let svg = draw(asset, scene, check, id, failures, indices.len());
        std::fs::write(&path, svg).map_err(|e| format!("{}: {e}", path.display()))?;
        for j in indices {
            audit.checks[j]["section_plot"] = link.clone();
        }
        links.insert(name, link);
    }
    for issue in &mut audit.issues {
        if (issue["kind"] == "profile" || issue["kind"] == "row_profile")
            && let Some(link) = issue["measurement"]["name"]
                .as_str()
                .and_then(|name| links.get(name))
        {
            issue["measurement"]["section_plot"] = link.clone();
        }
    }
    Ok(())
}

// Names may be arbitrary JSON strings. Embed only short text, never markup.
fn label(name: &str, limit: usize) -> String {
    let mut text = name
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{fffe}' | '\u{ffff}'))
        .take(limit)
        .collect::<String>();
    if name.chars().nth(limit).is_some() {
        text.push('…');
    }
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

struct Station {
    x: f64,
    y: f64,
    tilt: Option<[f64; 2]>,
    checked: bool,
}

fn sample(part: &crate::Instance, c: &Value) -> Vec<Station> {
    if let Some(row) = c["stations"].as_array() {
        return row
            .iter()
            .map(|p| Station {
                x: p["at_mm"].as_f64().unwrap(),
                y: p["height_mm"].as_f64().unwrap(),
                tilt: Some([
                    p["tilt_deg"].as_f64().unwrap(),
                    p["target_deg"].as_f64().unwrap(),
                ]),
                checked: true,
            })
            .collect();
    }
    let (axis, k) = if c["axis"] == "z" {
        (Axis::Z, 2)
    } else {
        (Axis::X, 0)
    };
    let half = c["half_span_mm"].as_f64().unwrap() / 1000.;
    probes::section::<129>(part, axis, half)
        .iter()
        .enumerate()
        .map(|(i, p)| Station {
            x: p[k] * 1000.,
            y: p.y * 1000.,
            tilt: None,
            checked: i % 32 == 0,
        })
        .collect()
}

// Replay only a representative's primitive and prefix. Avoid retaining
// duplicate meshes or rebuilding a second assembly for every review.
fn before(asset: &super::Asset, scene: &Scene, c: &Value, id: &str) -> Option<Vec<Station>> {
    use crate::{modifiers::Modifier, spec::Form};
    if c["kind"] != "profile" {
        return None;
    }
    let mut instance = scene.parts[id].clone();
    let (n, lod) = instance.mesh.modifier_resolution?;
    let p = asset
        .parts
        .iter()
        .find(|p| p.id == id.split('[').next().unwrap())?;
    if !matches!(
        p.form,
        Form::Box { .. }
            | Form::Loft { .. }
            | Form::ProfileLoft(_)
            | Form::Cylinder { .. }
            | Form::Plate(_)
    ) {
        return None;
    }
    let index = p
        .modifiers
        .iter()
        .position(|op| matches!(op, Modifier::Dish(_) | Modifier::Bend(_)))?;
    let (mut mesh, mut crease) = crate::geometry::build(&p.form, n, &[], lod).ok()?;
    crate::modifiers::apply(
        &p.modifiers[..index],
        &mut mesh,
        &mut [],
        instance.frame,
        scene,
        lod,
        &mut crease,
    )
    .ok()?;
    instance.mesh = std::sync::Arc::new(mesh);
    Some(sample(&instance, c))
}
fn draw(
    asset: &super::Asset,
    scene: &Scene,
    c: &Value,
    id: &str,
    failed: usize,
    total: usize,
) -> String {
    let points = sample(&scene.parts[id], c);
    let original = before(asset, scene, c, id);
    let first = &points[0];
    let last = points.last().unwrap();
    let row = first.tilt.is_some();
    let chord = (first.y + last.y) / 2.;
    let sag = c["sag_mm"].as_f64();
    let target = if row {
        &c["sag_range_mm"]
    } else {
        &c["limits"]["sag_mm"]
    };
    let band = target[0].as_f64().zip(target[1].as_f64());
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for p in points
        .iter()
        .chain(original.iter().flatten())
        .filter(|p| p.y.is_finite())
    {
        lo = lo.min(p.y);
        hi = hi.max(p.y);
    }
    if let Some((a, b)) = band
        && chord.is_finite()
    {
        lo = lo.min(chord - b);
        hi = hi.max(chord - a);
    }
    if !lo.is_finite() {
        lo = 0.;
        hi = 0.;
    }
    // Separate horizontal and vertical scales make a fraction-of-a-mm error visible.
    let center = (hi + lo) / 2.;
    let y_span = (hi - lo).max(0.04);
    let sx = 740. / (last.x - first.x);
    let sy = 190. / y_span;
    let x = |v: f64| 100. + (v - first.x) * sx;
    let y = |v: f64| 221. - (v - center) * sy;
    let axis = if c["axis"] == "z" { "Z" } else { "X" };
    let kind = if row { "Row" } else { "Profile" };
    let status = if c["ok"].is_null() {
        "INSPECT"
    } else if c["measured"] == false {
        "MISSED"
    } else if c["ok"] == true {
        "PASS"
    } else {
        "FAIL"
    };
    let accent = if status == "PASS" {
        "#087663"
    } else {
        "#b33615"
    };
    let caption = if status == "INSPECT" {
        format!("INSPECT   ·   {total} affected")
    } else {
        format!("{status}   ·   {failed} / {total} failed")
    };
    let name = label(c["name"].as_str().unwrap(), 42);
    let id = label(id, 58);
    let mut s = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="920" height="490" viewBox="0 0 920 490">
<rect width="920" height="490" fill="#fafbfc"/>
<g fill="#203044" font-family="system-ui,sans-serif" font-size="14">
<text x="30" y="34" font-size="21" font-weight="600">{name}</text>
<text x="890" y="34" text-anchor="end" font-weight="700" fill="{accent}">{caption}</text>
<text x="30" y="60" fill="#485d73">{kind} · {id}</text>
<text x="890" y="60" text-anchor="end">Local {axis} / Y in mm   ·   independent scales</text>
<path d="M30 78H890 M30 377H890" stroke="#c3cdd5"/>
<g font-size="12" fill="#516477">"##
    );
    for k in -2..=2 {
        let h = center + k as f64 * y_span / 4.;
        let py = y(h);
        write!(s,r##"<path d="M100 {py:.2}H840" stroke="#dce4ea"/><text x="65" y="{:.2}" text-anchor="end">{h:.3}</text>"##,py+4.).unwrap();
    }
    for k in 0..=4 {
        let at = first.x + (last.x - first.x) * k as f64 / 4.;
        let px = x(at);
        let at = if at.abs() < 0.005 { 0. } else { at };
        write!(s,r##"<path d="M{px:.2} 108V332" stroke="#e0e6ea"/><text x="{px:.2}" y="354" text-anchor="middle">{at:.2}</text>"##).unwrap();
    }
    s.push_str("</g>");
    if chord.is_finite() {
        write!(s,r##"<path d="M100 {:.2}L840 {:.2}" stroke="#728398" stroke-width="1.8" stroke-dasharray="6 5"/>"##,y(first.y),y(last.y)).unwrap();
        if let Some((a, b)) = band {
            write!(s,r##"<rect x="425" y="{:.2}" width="90" height="{:.2}" fill="#b7e9d8" stroke="#008364"/>"##,y(chord-a),((b-a)*sy).max(1.)).unwrap();
        }
        if let Some(d) = sag {
            write!(s,r#"<path d="M462 {0:.2}h16 M470 {0:.2}V{1:.2} M462 {1:.2}h16" stroke="{accent}" stroke-width="2"/>"#,y(chord),y(chord-d)).unwrap();
        }
    }
    if let Some(original) = original {
        s.push_str(r##"<text x="100" y="106" fill="#795699">Before bend or dish · dashed</text><path fill="none" stroke="#795699" stroke-width="2" stroke-dasharray="4 4" d=""##);
        let mut cmd = 'M';
        for p in original {
            if p.y.is_finite() {
                write!(s, "{cmd}{:.2} {:.2}", x(p.x), y(p.y)).unwrap();
                cmd = 'L';
            } else {
                cmd = 'M';
            }
        }
        s.push_str("\"/>");
    }
    s.push_str(
        r##"<path fill="none" stroke="#155c9f" stroke-width="2.7" stroke-linejoin="round" d=""##,
    );
    let mut cmd = 'M';
    for p in &points {
        if p.y.is_finite() {
            write!(s, "{cmd}{:.2} {:.2}", x(p.x), y(p.y)).unwrap();
            cmd = 'L';
        } else {
            cmd = 'M';
        }
    }
    s.push_str("\"/>");
    for p in points.iter().filter(|p| p.checked) {
        let px = x(p.x);
        if !p.y.is_finite() {
            write!(
                s,
                r#"<text x="{px:.2}" y="221" text-anchor="middle" fill="{accent}">miss</text>"#
            )
            .unwrap();
            continue;
        }
        let py = y(p.y);
        if let Some([angle, expected]) = p.tilt {
            for (a, ink, w) in [(expected, "#76c9ae", 6), (angle, "#263950", 2)] {
                let (sin, cos) = a.to_radians().sin_cos();
                let len = 24. / (cos * sx).hypot(sin * sy);
                let (dx, dy) = (len * cos * sx, -len * sin * sy);
                write!(
                    s,
                    r#"<path d="M{:.2} {:.2}L{:.2} {:.2}" stroke="{ink}" stroke-width="{w}"/>"#,
                    px - dx,
                    py - dy,
                    px + dx,
                    py + dy
                )
                .unwrap();
            }
        }
        write!(s,r##"<circle cx="{px:.2}" cy="{py:.2}" r="4.8" stroke="#fff" stroke-width="1.5" fill="#155c9f"/>"##).unwrap();
    }
    let metric = |v: f64| {
        if v.is_finite() {
            format!("{v:.3}")
        } else {
            "miss".into()
        }
    };
    let tilt = if chord.is_finite() {
        let angle = (last.y - first.y).atan2(last.x - first.x).to_degrees();
        format!("{angle:.3}°")
    } else {
        "unmeasured".to_string()
    };
    let target = band.map_or(String::new(), |(a, b)| {
        format!("   ·   target {a:.3} to {b:.3} mm")
    });
    let sag = sag.map_or_else(|| "unmeasured".to_string(), |d| format!("{d:+.3} mm"));
    let limit = |v: &Value, unit: &str| {
        v.as_f64()
            .map_or(String::new(), |a| format!("   ·   limit {a:.3}{unit}"))
    };
    let note = if row {
        format!(
            "Tangents   ·   dark measured, green target   ·   worst error {:.3}°{}",
            c["worst_tangent_deg"].as_f64().unwrap(),
            limit(&c["max_tangent_deg"], "°")
        )
    } else if c["measured"] == false {
        "A required station missed the mesh. Inspect the origin, opening and span.".into()
    } else {
        format!(
            "Mirrored height difference {:.3} mm{}   ·   Centre slope {:.3}°",
            c["asymmetry_mm"].as_f64().unwrap(),
            limit(&c["limits"]["max_asymmetry_mm"], " mm"),
            c["center_slope_deg"].as_f64().unwrap()
        )
    };
    write!(
        s,
        r##"<text x="30" y="405">Endpoint heights   {} → {} mm   ·   Chord tilt {tilt}{}</text>
<text x="30" y="435" font-weight="600" fill="{accent}">Sag   {sag}{target}</text>
<text x="30" y="465" fill="#485d73">{note}</text></g></svg>"##,
        metric(first.y),
        metric(last.y),
        limit(&c["limits"]["max_roll_deg"], "°")
    )
    .unwrap();
    s
}

// Cut both surfaces through the witness. The swept envelope extends along +Y.
fn access_slice(scene: &Scene, m: &Value, position: &Value) -> Result<String> {
    use glam::Vec3;
    let id = m["part"].as_str().ok_or("missing access part")?;
    let obstacle = m["blocker"].as_str().ok_or("missing access blocker")?;
    let port = &scene.parts[id];
    let vec =
        |value: &Value| serde_json::from_value::<Vec3>(value.clone()).map_err(|e| e.to_string());
    let origin = vec(&m["mouth"])?;
    let local = |v: Vec3| (port.frame.q.inverse() * (v - origin)).as_dvec3() * 1000.;
    let hit = local(vec(position)?);
    let half = m["size_mm"][1].as_f64().unwrap() * 0.5;
    let depth = m["depth_mm"].as_f64().unwrap();
    let scale = (520. / depth.max(hit.y)).min(108. / half);
    let x = |y: f64| 208. + y * scale;
    let y = |z: f64| 220. - z * scale;
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="820" height="440" viewBox="0 0 820 440">
<rect width="820" height="440" fill="#fafbfc"/><defs><clipPath id="window"><rect x="25" y="80" width="770" height="280"/></clipPath></defs>
<g font-family="system-ui,sans-serif" fill="#203044" font-size="14">
<text x="30" y="31" font-size="19" font-weight="600">{}</text>
<text x="30" y="57" fill="#155c9f">{}</text><text x="422" y="57" fill="#b33615">{}</text>
<g clip-path="url(#window)"><rect x="208" y="{:.2}" width="{:.2}" height="{:.2}" stroke="#087663" stroke-dasharray="6 3" fill="#c8f2e7"/>
<path d="M208 80V360 M25 220H795" stroke="#a9b5c5" stroke-dasharray="3 4"/>"##,
        label(m["name"].as_str().unwrap(), 48),
        label(id, 36),
        label(obstacle, 36),
        y(half),
        scale * depth,
        scale * half * 2.
    );
    for (part, color) in [(port, "#155c9f"), (&scene.parts[obstacle], "#b33615")] {
        write!(
            svg,
            r#"<path stroke="{color}" stroke-width="2.4" fill="none" d=""#
        )
        .unwrap();
        for t in &part.mesh.triangles {
            let points = t.map(|i| local(part.frame.point(part.mesh.points[i])));
            let mut first = None;
            for k in 0..3 {
                let (a, b) = (points[k], points[(k + 1) % 3]);
                if (a.x < hit.x) == (b.x < hit.x) {
                    continue;
                }
                let p = a.lerp(b, (hit.x - a.x) / (b.x - a.x));
                let (u, v) = (x(p.y), y(p.z));
                if let Some((a, b)) = first {
                    write!(svg, "M{a:.2} {b:.2}L{u:.2} {v:.2}").unwrap();
                    break;
                }
                first = Some((u, v));
            }
        }
        svg.push_str("\"/>");
    }
    write!(svg,r##"<circle cx="{:.2}" cy="{:.2}" r="5" stroke="white" fill="#c4391d"/></g>
<text x="30" y="390">Section at X {:+.3} mm   ·   Outward travel along +Y   ·   Requested depth {:.3} mm</text>
<text x="30" y="418" fill="#b33615">Blocker at {:.3} mm from mouth</text><text x="440" y="418" fill="#087663">Green area shows the mating envelope</text></g></svg>"##,x(hit.y),y(hit.z),hit.x,depth,m["clear_depth_mm"].as_f64().unwrap()).unwrap();
    Ok(svg)
}
