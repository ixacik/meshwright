//! Signed rise relative to an ordered chord in the assembly's own frame.
//! The camera is derived from the measurement, never the other way around.
use super::{Asset, Camera, Projection, Result, Scene, View, png};
use crate::matching::line;
use glam::{DVec2, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Bend {
    name: String,
    frame: String,
    points: [String; 3],
    toward: String,
    #[serde(default)]
    min_rise: f32,
}

fn point(scene: &Scene, name: &str) -> Result<Vec3> {
    let (id, key) = name.split_once('.').ok_or("expected part.anchor")?;
    if let Some(index) = key
        .strip_prefix("waypoint(")
        .and_then(|s| s.strip_suffix(')'))
    {
        let part = &scene.parts[id];
        let index = index
            .parse::<usize>()
            .map_err(|_| format!("expected a zero-based waypoint index in '{name}'"))?;
        let p = part
            .route
            .get(index)
            .ok_or_else(|| format!("no such route waypoint '{name}'"))?;
        return Ok(part.frame.point(*p));
    }
    Ok(scene.anchor(name)?.p)
}

impl Bend {
    fn measure(&self, asset: &Asset, scene: &Scene, output: &Path) -> Result<Value> {
        let local = match self.toward.as_str() {
            "+x" => Vec3::X,
            "-x" => -Vec3::X,
            "+y" => Vec3::Y,
            "-y" => -Vec3::Y,
            "+z" => Vec3::Z,
            "-z" => -Vec3::Z,
            _ => return Err("toward must be +x, -x, +y, -y, +z or -z".into()),
        };
        if !self.min_rise.is_finite()
            || self.min_rise < 0.
            || self.frame.trim().is_empty()
            || self.points.iter().collect::<BTreeSet<_>>().len() != 3
        {
            return Err(
                "expected a frame, three distinct points and a finite nonnegative min_rise".into(),
            );
        }
        let mut row = json!({"name":self.name, "frame":self.frame, "points":self.points,
            "toward":self.toward, "min_rise_mm":self.min_rise*1000., "ok":null, "state":"unchecked"});
        let mut ids = Vec::new();
        for p in &self.points {
            let Some((id, key)) = p.split_once('.') else {
                return Err(format!("expected part.anchor for '{p}'"));
            };
            if id.is_empty() || key.is_empty() {
                return Err(format!("expected part.anchor for '{p}'"));
            }
            ids.push(id);
        }
        for id in ids.iter().copied().chain([self.frame.as_str()]) {
            if !scene.parts.contains_key(id) {
                row["reason"] = json!(format!("missing instance '{id}' at this LOD"));
                return Ok(row);
            }
        }
        let [a, b, c] = &self.points;
        let (start, sample, end) = (point(scene, a)?, point(scene, b)?, point(scene, c)?);
        row["sources"] = json!(
            ids.iter()
                .map(|id| &scene.parts[*id].source)
                .collect::<Vec<_>>()
        );
        row["world_points"] = json!([start, sample, end]);

        // Remove the along-chord component before testing the sign. This works
        // for oblique chords and samples away from the midpoint.
        let chord = end - start;
        let length = chord.length();
        if length < 1e-7 {
            row["reason"] = json!("coincident endpoints");
            return Ok(row);
        }
        let right = chord / length;
        let axis = scene.parts[&self.frame].frame.q * local;
        let up = axis - right * axis.dot(right);
        if up.length() < 1e-5 {
            row["reason"] = json!("requested direction parallel to the chord");
            return Ok(row);
        }
        let up = up.normalize();
        let along = (sample - start).dot(right);
        let foot = start + right * along;
        let rise = (sample - foot).dot(up);
        let between = along > 0. && along < length;
        let ok = between && rise > 1e-7 && rise + 1e-7 >= self.min_rise;
        row["ok"] = json!(ok);
        row["state"] = json!(if ok { "passed" } else { "failed" });
        row["rise_mm"] = json!(rise * 1000.);
        row["fraction"] = json!(along / length);
        if !ok {
            row["reason"] = json!(if !between {
                "sample does not lie between the endpoints"
            } else if rise < -1e-7 {
                "reversed bend"
            } else if rise <= 1e-7 {
                "no measurable rise in the requested direction"
            } else {
                "rise below minimum"
            });
        }

        // Draw the intent beside the witness so even coincident arrows read clearly.
        let extent = length
            .max(along.abs())
            .max((length - along).abs())
            .max(rise.abs());
        let mark = start + right * length * if along > length * 0.375 { 0.25 } else { 0.75 };
        let expected = [mark, mark + up * (extent * 0.17)];
        let observed = [foot, sample];
        // Keep the chord at the same image row after mirroring the curve.
        let span = 1.3 * extent.max(2. * rise.abs());
        let center = start + right * (along.min(0.) + along.max(length)) * 0.5;
        let eye = right.cross(up);
        let view = View {
            position: center + eye * (span * 2.).max(1.),
            target: center,
            up,
            projection: Projection::Orthographic,
            clip_at_eye: false,
            span,
            width: 480,
            light: eye + up - right,
            fov: 45.,
            exposure: 0.,
            crop: None,
            studio_radius: None,
            landmarks: vec![],
            fit_fov: false,
        };
        // Isolate only the named geometry. An occluding neighbour can otherwise
        // make a correctly located arrow appear to refer to another object.
        let parts = ids
            .iter()
            .map(|&id| (id.to_owned(), scene.parts[id].clone()))
            .collect::<std::collections::BTreeMap<_, _>>();
        let focus = Scene {
            triangles: parts.values().map(|p| p.mesh.triangles.len()).sum(),
            parts,
            textures: scene.textures.clone(),
            joins: vec![],
            warnings: vec![],
            checks: vec![],
            groups: vec![],
        };
        row["isolated"] = json!(focus.parts.keys().collect::<Vec<_>>());
        let cam = Camera::saved(&focus, &view)?;
        let mut rgb = crate::render::match_background(asset, &focus, &view)?;
        let project = |p| cam.project(p).truncate().as_dvec2();
        let chord = [start, end].map(project);
        let n = view.width;
        line(&mut rgb, n, &chord, [32, 38, 47], 1.7);
        line(&mut rgb, n, &chord, [242, 246, 250], 0.7);
        for p in chord {
            line(&mut rgb, n, &[p, p], [32, 38, 47], 4.);
            line(&mut rgb, n, &[p, p], [242, 246, 250], 2.5);
        }
        arrow(&mut rgb, n, expected.map(project), [0, 224, 255]);
        arrow(&mut rgb, n, observed.map(project), [255, 168, 0]);
        let crop = output.with_extension("png");
        let saved = output.with_extension("json");
        fs::write(&crop, png(n as u32, n as u32, &rgb)?)
            .map_err(|e| format!("{}: {e}", crop.display()))?;
        view.save(saved.to_str().ok_or("non-UTF8 output path")?)?;
        row["expected"] = json!(expected);
        row["observed"] = json!(observed);
        row["view"] = json!(saved);
        row["crop"] = json!(crop);
        Ok(row)
    }
}

fn arrow(rgb: &mut [u8], n: usize, [a, b]: [DVec2; 2], color: [u8; 3]) {
    let length = a.distance(b);
    let delta = (b - a).normalize_or_zero() * 10_f64.min(length * 0.45);
    let half = delta.perp() * 0.58;
    for (ink, r) in [([22, 26, 34], 3.), (color, 1.8)] {
        if length < 4. {
            line(rgb, n, &[b, b], ink, r + 2.);
        } else {
            line(rgb, n, &[a, b], ink, r);
            line(rgb, n, &[b - delta - half, b, b - delta + half], ink, r);
        }
    }
}

pub(super) fn evaluate(
    asset: &Asset,
    scene: &Scene,
    checks: &[Bend],
    output: &Path,
) -> Result<Vec<Value>> {
    if checks.len() > 64 {
        return Err("at most 64 bends".into());
    }
    let mut names = BTreeSet::new();
    checks
        .iter()
        .enumerate()
        .map(|(i, b)| {
            if b.name.trim().is_empty() || !names.insert(&b.name) {
                return Err("give each bend a unique nonempty name".into());
            }
            b.measure(asset, scene, &output.join(format!("bend-{:03}", i + 1)))
                .map_err(|e| format!("bend '{}': {e}", b.name))
        })
        .collect()
}
