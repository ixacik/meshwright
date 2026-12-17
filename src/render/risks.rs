//! Small, deterministic inspection views selected from the current assembly.
//! These are hints, never visibility requirements or clearance guarantees.
use super::{Projection, View, png, review::Scan};
use crate::{Instance, Result, Scene, spec::Asset};
use glam::{Vec2, Vec3};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

const WIDTH: usize = 640;

struct Focus<'a> {
    kind: &'static str,
    host: &'a str,
    pocket: Option<&'a str>,
    members: Vec<&'a str>,
    view: View,
    recommendation: &'static str,
}

/// Project all bounds into the chosen view, padding the short dimension for context.
/// Orthographic near and far extents need to contain the entire assembled model.
fn frame(
    eye: Vec3,
    up: Vec3,
    points: impl Iterator<Item = Vec3>,
    margin: f32,
    distance: f32,
) -> View {
    let right = up.cross(eye).normalize();
    let up = eye.cross(right);
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for p in points {
        let q = Vec3::new(right.dot(p), up.dot(p), eye.dot(p));
        lo = lo.min(q);
        hi = hi.max(q);
    }
    let center = (hi + lo) * 0.5;
    let target = right * center.x + up * center.y + eye * center.z;
    let extent = (hi - lo).truncate();
    let span = (extent.max_element() * margin).max(1e-6);
    let size = (extent / span + Vec2::splat(1. - 1. / margin))
        .min(Vec2::ONE)
        .max(Vec2::splat(0.18));
    let [w, h] = (size * WIDTH as f32)
        .ceil()
        .to_array()
        .map(|u| (u as usize).min(WIDTH));
    View {
        target,
        position: target + eye * distance,
        up,
        projection: Projection::Orthographic,
        clip_at_eye: false,
        width: WIDTH,
        span,
        fov: 45.,
        light: eye + up - right,
        exposure: 0.,
        crop: Some([(WIDTH - w) / 2, (WIDTH - h) / 2, w, h]),
        studio_radius: Some(distance),
        landmarks: vec![],
        fit_fov: false,
    }
}

fn repeats<'a>(scene: &'a Scene, distance: f32, result: &mut Vec<Focus<'a>>) {
    let mut groups = BTreeMap::<_, Vec<&str>>::new();
    for (name, p) in &scene.parts {
        let family = p.source.as_deref().unwrap_or(&p.material);
        groups.entry(family).or_default().push(name);
    }
    // Prefer detailed surfaces over support pieces with the same repeat count.
    let Some(ids) = groups
        .into_values()
        .filter(|v| v.len() >= 3)
        .max_by_key(|v| (v.len(), scene.parts[v[0]].mesh.triangles.len()))
    else {
        return;
    };
    let q = scene.parts[ids[0]].frame.q;
    let up = q * Vec3::Y;
    for (kind, eye, advice) in [
        (
            "repeat_front",
            q * Vec3::Z,
            "Check mirrored edge heights and declare profiles for intended symmetry.",
        ),
        (
            "repeat_side",
            q * Vec3::NEG_X,
            "Check the side silhouette and use row_profiles for a required arc or pitch.",
        ),
    ] {
        let points = ids.iter().flat_map(|id| {
            let p = &scene.parts[*id];
            p.mesh.points.iter().map(|&v| p.frame.point(v))
        });
        result.push(Focus {
            kind,
            host: ids[0],
            pocket: None,
            members: ids.clone(),
            view: frame(eye, up, points, 1.10, distance),
            recommendation: advice,
        });
    }
}

fn graphics<'a>(scene: &'a Scene, distance: f32, result: &mut Vec<Focus<'a>>) {
    let mut labels = vec![];
    // Only untransformed planar UVs can be inverted to a physical ink box.
    for (id, p) in &scene.parts {
        if scene.textures[&p.material].albedo.is_none() {
            continue;
        }
        let Ok([lo, hi]) = scene.ink_bounds(id, [Vec2::ZERO, Vec2::ONE], 0.5) else {
            continue;
        };
        let [a, b] = p.mesh.bounds();
        let size = Vec2::new(b.x - a.x, b.z - a.z);
        let ink = hi - lo;
        if ink.cmplt(size * 0.99).any() {
            labels.push((ink.max_element(), id.as_str(), lo, hi));
        }
    }
    labels.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, id, lo, hi) in labels.into_iter().take(2) {
        let p = &scene.parts[id];
        let Ok(f) = p.anchor("top") else { continue };
        let points = [lo, hi]
            .into_iter()
            .map(|v| f.point(Vec3::new(v.x, 0., v.y)));
        result.push(Focus{kind:"graphic",host:id,pocket:None,members:vec![],
            view:frame(f.normal(),f.q*Vec3::NEG_Z,points,2.,distance),
            recommendation:"Compare printed ink with neighboring geometry. Exclude decoration from optical alignment."});
    }
}

fn center(p: &Instance) -> Vec3 {
    let [lo, hi] = p.mesh.bounds();
    p.frame.point((hi + lo) * 0.5)
}

fn openings<'a>(scene: &'a Scene, distance: f32, result: &mut Vec<Focus<'a>>) {
    let centers: Vec<_> = scene
        .parts
        .iter()
        .map(|(id, p)| (id.as_str(), center(p)))
        .collect();
    let mut candidates = vec![];
    for (host, p) in &scene.parts {
        for (name, pocket) in &p.mesh.pockets {
            if pocket.inset.is_empty() {
                continue;
            }
            let origin = p.frame.point(pocket.mouth);
            let eye = p.frame.q * pocket.normal;
            let right = if pocket.normal.x.abs() < 0.9 {
                p.frame.q * Vec3::X
            } else {
                p.frame.q * Vec3::Z
            };
            let mut up = eye.cross(right);
            if up.y < -0.01 {
                up = -up;
            }
            let project = |v: Vec3| Vec2::new(right.dot(v), up.dot(v));
            let ext = pocket
                .inset
                .iter()
                .map(|&v| project(p.frame.point(v) - origin).abs())
                .fold(Vec2::ZERO, Vec2::max);
            let depth = pocket
                .floor
                .map_or(ext.min_element(), |pt| pt.distance(pocket.mouth));
            let members = centers
                .iter()
                .filter_map(|&(id, point)| {
                    let delta = point - origin;
                    let d = eye.dot(delta);
                    (id != host
                        && project(delta).abs().cmple(ext).all()
                        && d >= -depth - 1e-6
                        && d <= ext.min_element())
                    .then_some(id)
                })
                .collect::<Vec<_>>();
            let points = pocket.inset.iter().map(|&v| p.frame.point(v));
            let view = frame(eye, up, points, 1.16, distance);
            candidates.push(Focus{kind:"pocket",host,pocket:Some(name),members,view,
                recommendation:"Inspect the opening face-on. Require a first-hit zone and plug access where occlusion is unacceptable."});
        }
    }
    candidates.sort_by(|a, b| {
        b.members
            .len()
            .cmp(&a.members.len())
            .then_with(|| b.view.span.total_cmp(&a.view.span))
    });
    result.extend(candidates.into_iter().take(2));
}

fn subset(scene: &Scene, members: &[&str]) -> Scene {
    let parts: BTreeMap<_, _> = members
        .iter()
        .map(|&id| (id.to_owned(), scene.parts[id].clone()))
        .collect();
    let triangles = parts.values().map(|p| p.mesh.triangles.len()).sum();
    Scene {
        parts,
        triangles,
        textures: scene.textures.clone(),
        joins: vec![],
        warnings: vec![],
        checks: vec![],
        groups: vec![],
    }
}

impl Focus<'_> {
    fn save(self, asset: &Asset, scene: &Scene, base: &Path) -> Result<Value> {
        let view = base.with_extension("json");
        let crop = base.with_extension("png");
        self.view
            .save(view.to_str().ok_or("non-UTF8 risk output path")?)?;
        let [x, y, w, h] = self.view.region();
        let save = |scan: &Scan, path: &Path| -> Result<()> {
            let image = png(w as u32, h as u32, &scan.pixels(self.view.region()))?;
            fs::write(path, image).map_err(|e| e.to_string())
        };
        let full = Scan::new(asset, scene, &self.view, false)?;
        save(&full, &crop)?;
        let mut item = json!({"kind":self.kind,"part":self.host,"source":scene.parts[self.host].source,
            "view":view,"crop":crop,"recommendation":self.recommendation});
        if let Some(name) = self.pocket {
            item["pocket"] = json!(name);
        }
        if self.members.is_empty() {
            return Ok(item);
        }
        let isolated = base.with_extension("isolated.png");
        let group = subset(scene, &self.members);
        let alone = Scan::new(asset, &group, &self.view, false)?;
        save(&alone, &isolated)?;
        let all: Vec<_> = scene.parts.keys().collect();
        let ids: Vec<_> = group.parts.keys().collect();
        let mut blockers = BTreeMap::new();
        let mut samples = 0usize;
        let mut masked = 0usize;
        for row in y..y + h {
            for col in x..x + w {
                let i = row * WIDTH + col;
                let Some(id) = alone.id(i) else { continue };
                samples += 1;
                if let Some(hit) = full.id(i)
                    && all[hit] != ids[id]
                {
                    masked += 1;
                    *blockers.entry(all[hit]).or_insert(0usize) += 1;
                }
            }
        }
        let dominant = blockers
            .into_iter()
            .max_by_key(|(_, n)| *n)
            .map(|(id, _)| id);
        item["isolated"] = json!(isolated);
        item["members"] = json!(ids.len());
        item["isolated_px"] = json!(samples);
        item["masked_px"] = json!(masked);
        item["masked_fraction"] = json!((samples > 0).then(|| masked as f64 / samples as f64));
        item["occluder"] = json!(dominant);
        if self.kind == "repeat_side" {
            item["stations"] = stations(scene, &self.members);
        }
        // Propose one reproducible ray through the dominant blocker. Preserve
        // full-frame coordinates for the plan and crop coordinates for pick.
        if let Some(blocker) = dominant
            && self.kind == "pocket"
        {
            let pixels = (y..y + h).flat_map(|row| (x..x + w).map(move |col| (col, row)));
            let witness = pixels
                .filter_map(|(u, v)| {
                    let i = v * WIDTH + u;
                    let id = alone.id(i)?;
                    (all[full.id(i)?] == blocker && ids[id] != blocker).then_some((u, v, ids[id]))
                })
                .min_by_key(|(u, v, _)| {
                    u.abs_diff(x + w / 2).pow(2) + v.abs_diff(y + h / 2).pow(2)
                });
            if let Some((u, v, id)) = witness {
                item["witness"] = json!({"pixel":[u-x,v-y],"isolated_part":id,"blocker_source":scene.parts[blocker].source});
                let mut ray = self.view;
                ray.crop = Some([u, v, 1, 1]);
                let draft = json!({"zones":[{"name":format!("Check {} in {}",id,self.host),"view":ray,"allow":[id],"related":[blocker]}]});
                let path = base.with_extension("draft.json");
                fs::write(
                    &path,
                    serde_json::to_vec_pretty(&draft).map_err(|e| e.to_string())?,
                )
                .map_err(|e| e.to_string())?;
                item["draft"] = json!(path);
            }
        }
        Ok(item)
    }
}

/// Emit bounded, replayable inspection leads separately from the contact sheet.
pub fn run(asset: &Asset, scene: &Scene, output: &Path) -> Result<Value> {
    fs::create_dir_all(output).map_err(|e| e.to_string())?;
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = -lo;
    for p in scene.parts.values() {
        let [a, b] = p.bounds();
        lo = lo.min(a);
        hi = hi.max(b);
    }
    let distance = (hi - lo).length().max(0.001) * 1.5;
    let mut views = vec![];
    repeats(scene, distance, &mut views);
    graphics(scene, distance, &mut views);
    openings(scene, distance, &mut views);
    let mut rows = vec![];
    for (i, v) in views.into_iter().enumerate() {
        let base = output.join(format!("risk-{:02}-{}", i + 1, v.kind));
        rows.push(v.save(asset, scene, &base)?);
    }
    Ok(Value::Array(rows))
}

// Summarize repeated stations in the first member's side frame. When several
// parts share a station, take the median height and ignore sparse outliers.
fn stations(scene: &Scene, members: &[&str]) -> Value {
    let first = scene.parts[members[0]].frame;
    let inv = first.q.inverse();
    let mut rows = BTreeMap::<i64, Vec<_>>::new();
    for &id in members {
        let frame = scene.parts[id].frame;
        let p = inv * (frame.p - first.p) * 1000.;
        let direction = inv * (frame.q * Vec3::Z);
        if direction.z < 0.7 {
            return Value::Null;
        }
        let angle = direction.y.atan2(direction.z).to_degrees();
        rows.entry((p.z * 20.).round() as i64)
            .or_default()
            .push((p.z, p.y, angle, id));
    }
    let mut points = Vec::new();
    for row in rows.values_mut() {
        if row.len() == 1 && members.len() > 8 {
            continue;
        }
        row.sort_by(|a, b| a.1.total_cmp(&b.1));
        points.push(row[row.len() / 2]);
    }
    if !(3..=32).contains(&points.len()) {
        return Value::Null;
    }
    let (a, b) = (points[0], points[points.len() - 1]);
    let slope = (b.1 - a.1) / (b.0 - a.0);
    let angle = slope.atan().to_degrees();
    let mut departure = 0f32;
    let mut tilt = 0f32;
    let data = points
        .iter()
        .map(|&(z, y, t, id)| {
            let above = (y - a.1 - (z - a.0) * slope) / (1. + slope * slope).sqrt();
            departure = departure.max(above.abs());
            tilt = tilt.max((t - angle).abs());
            json!({"part":id,"above_chord_mm":above,"tilt_from_chord_deg":t-angle})
        })
        .collect::<Vec<_>>();
    json!({"representatives":data,"max_deviation_mm":departure,"max_tilt_deg":tilt,
        "flat_with_tilt":departure<0.05 && tilt>1.})
}

/// Three aligned panels and, for array outliers, a peer in the same orientation.
pub fn assembly_sheets(asset: &Asset, scene: &Scene, report: &mut Value, dir: &Path) -> Result<()> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    use std::fmt::Write;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for (number, r) in report["findings"]
        .as_array_mut()
        .into_iter()
        .flatten()
        .take(6)
        .enumerate()
    {
        let id = r["part"].as_str().unwrap();
        let other = r["other"].as_str();
        let mut members = vec![id];
        members.extend(other);
        let point: Vec3 =
            serde_json::from_value(r["position"].clone()).map_err(|e| e.to_string())?;
        let p = &scene.parts[id];
        let [lo, hi] = p.bounds();
        let span = (hi - lo).length().max(0.0001) * 1.6;
        let mut view = super::capture_view(scene, 384, 32., 22.)?;
        let distance = (view.position - view.target)
            .length()
            .max(view.span * 2.)
            .max(span * 2.);
        let dims = hi - lo;
        let approach = r["kind"] == "access";
        let eye = if approach {
            p.frame.q * Vec3::X
        } else if dims.x < dims.y && dims.x < dims.z {
            Vec3::X * if point.x < 0. { -1. } else { 1. }
        } else if dims.y < dims.z {
            Vec3::Y
        } else {
            Vec3::Z
        };
        view.up = if approach {
            p.frame.q * Vec3::Y
        } else if eye == Vec3::Y {
            -Vec3::Z
        } else {
            Vec3::Y
        };
        view.projection = Projection::Orthographic;
        view.target = point;
        view.position = point + eye * distance;
        view.span = span;
        view.crop = None;
        let base = dir.join(format!("physical-{:02}", number + 1));
        let camera = base.with_extension("json");
        view.save(camera.to_str().ok_or("invalid path")?)?;
        let typical = r["typical"].as_str();
        let cols = if typical.is_some() { 4 } else { 3 };
        let mut svg = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="{}" height="468" font-family="monospace" font-size="15" fill="#e1edf5"><rect width="100%" height="100%" fill="#14202c"/>"##,
            cols * 388
        );
        let mut pair = subset(scene, &members);
        let mut isolated = "Isolated";
        if let Ok((pos, q)) =
            serde_json::from_value::<(Vec3, glam::Quat)>(r["measurement"]["pose"].clone())
        {
            let part = pair.parts.get_mut(id).unwrap();
            part.frame.p = pos;
            part.frame.q = q;
            isolated = "Blocked pose";
        }
        let peer = typical.map(|t| subset(scene, &[t]));
        for (i, s, title) in [
            (0, scene, "Assembly"),
            (1, &pair, isolated),
            (3, peer.as_ref().unwrap_or(scene), "Typical copy"),
        ] {
            let mut v = view.clone();
            if i == 3 {
                let Some(t) = typical else { continue };
                let shift = center(&scene.parts[t]) - point;
                v.target += shift;
                v.position += shift;
            }
            let image = STANDARD.encode(super::render_view(asset, s, &v, "beauty")?);
            let x = i * 388;
            write!(svg,r#"<text x="{}" y="22">{title}</text><image x="{x}" y="32" width="384" height="384" href="data:image/png;base64,{image}"/>"#,x+8).unwrap();
            if i < 2 {
                write!(svg,r##"<circle cx="{}" cy="224" r="13" fill="none" stroke="#ff694f" stroke-width="2"/>"##,x+192).unwrap();
            }
        }
        svg.push_str(r#"<text x="784" y="22">Section at witness</text><svg x="776" y="32" width="384" height="384">"#);
        let right = view.up.cross(eye);
        let scale = 384. / span;
        let project =
            |q: Vec3| Vec2::splat(192.) + Vec2::new(right.dot(q), -view.up.dot(q)) * scale;
        if approach {
            let check = &r["measurement"];
            let mouth: Vec3 =
                serde_json::from_value(check["mouth"].clone()).map_err(|e| e.to_string())?;
            let xy = project(mouth - point);
            let d = check["size_mm"][1].as_f64().unwrap() as f32 * scale / 1000.;
            let h = check["depth_mm"].as_f64().unwrap() as f32 * scale / 1000.;
            write!(svg,r##"<rect x="{}" y="{}" width="{d}" height="{h}" fill="#9ad0ff" fill-opacity="0.15" stroke="#9ad0ff" stroke-dasharray="6 3"/>"##,xy.x-d/2.,xy.y-h).unwrap();
        }
        for (name, color) in members.iter().zip(["#5bf5ce", "#ff965e"]) {
            let mesh = &pair.parts[*name];
            write!(
                svg,
                r#"<path stroke="{color}" stroke-width="2" fill="none" d=""#
            )
            .unwrap();
            for tri in &mesh.mesh.triangles {
                let t = tri.map(|i| mesh.frame.point(mesh.mesh.points[i]) - point);
                let mut cuts = Vec::new();
                for j in 0..3 {
                    let (a, b) = (t[j], t[(j + 1) % 3]);
                    let (u, v) = (a.dot(eye), b.dot(eye));
                    if (u > 0.) != (v > 0.) {
                        cuts.push(project(a.lerp(b, u / (u - v))))
                    }
                }
                if let [a, b] = &cuts[..] {
                    write!(svg, "M{:.2} {:.2}L{:.2} {:.2}", a.x, a.y, b.x, b.y).unwrap()
                }
            }
            svg.push_str("\"/>");
        }
        let escape = |s: &str| {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        svg.push_str(r##"<circle cx="192" cy="192" r="7" stroke="#ff694f" fill="none"/></svg>"##);
        for (i, name) in members.iter().enumerate() {
            write!(
                svg,
                r#"<text x="12" y="{}" fill="{}">{}   {}</text>"#,
                436 + i * 21,
                ["#5bf5ce", "#ff965e"][i],
                escape(name),
                escape(scene.parts[*name].source.as_deref().unwrap_or(""))
            )
            .unwrap();
        }
        svg.push_str("</svg>");
        let path = base.with_extension("svg");
        fs::write(&path, svg).map_err(|e| e.to_string())?;
        r["sheet"] = json!(path);
        r["camera"] = json!(camera);
    }
    Ok(())
}
