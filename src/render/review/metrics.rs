use crate::{Instance, Result, Scene, diagnostics};
use glam::Vec2;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fmt::Write, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Section {
    /// Plane normal and measurement direction, in world coordinates.
    plane: String,
    at: f32,
    axis: String,
    lower: String,
    upper: String,
    max_gap: f32,
}
fn axis(name: &str) -> Result<usize> {
    match name {
        "x" => Ok(0),
        "y" => Ok(1),
        "z" => Ok(2),
        _ => Err(format!("expected x, y or z axis, got '{name}'")),
    }
}

struct Slice {
    min: Vec2,
    max: Vec2,
    segments: Vec<[Vec2; 2]>,
}

impl Section {
    /// Linear extrema on the intersection of a triangulated solid with
    /// a plane occur at mesh edges. Include every coplanar vertex.
    fn slice(&self, p: &Instance, plane: usize, axis: usize) -> Result<Slice> {
        let mut min = Vec2::INFINITY;
        let mut max = -min;
        let mut segments = Vec::new();
        for t in &p.mesh.triangles {
            let points = t.map(|i| p.frame.point(p.mesh.points[i]));
            let mut cut = [Vec2::ZERO; 3];
            let mut count = 0;
            for k in 0..3 {
                let (a, b) = (points[k], points[(k + 1) % 3]);
                let v = if a[plane] == self.at {
                    a
                } else if (a[plane] < self.at) != (b[plane] < self.at) && b[plane] != self.at {
                    a.lerp(b, (self.at - a[plane]) / (b[plane] - a[plane]))
                } else {
                    continue;
                };
                let q = Vec2::new(v[3 - plane - axis], v[axis]);
                min = min.min(q);
                max = max.max(q);
                cut[count] = q;
                count += 1;
            }
            if count == 2 {
                segments.push([cut[0], cut[1]])
            }
            if count == 3 {
                for k in 0..3 {
                    segments.push([cut[k], cut[(k + 1) % 3]])
                }
            }
        }
        if !min.is_finite() {
            return Err(format!(
                "{}={} misses one side of {} to {}",
                self.plane, self.at, self.lower, self.upper
            ));
        }
        Ok(Slice { min, max, segments })
    }

    fn draw(&self, lower: &Slice, upper: &Slice, output: &Path) -> Result<()> {
        let min = lower.min.min(upper.min);
        let max = lower.max.max(upper.max);
        let scale = (Vec2::new(520., 258.) / (max - min).max(Vec2::splat(1e-8))).min_element();
        let screen =
            |p: Vec2| Vec2::new(300., 195.) + (p - (min + max) * 0.5) * Vec2::new(scale, -scale);
        let gap = (upper.min.y - lower.max.y) * 1000.;
        let color = if gap > self.max_gap * 1000. + 0.0001 {
            "#e55333"
        } else {
            "#008468"
        };
        let mut s = format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="760" height="380" viewBox="0 0 760 380">
<rect width="760" height="380" fill="#fafbfc"/>
<g font-family="system-ui,sans-serif" fill="#252c38" font-size="15">
<text x="24" y="33" font-weight="600">Section at {} = {:.2} mm</text>
<text x="736" y="33" text-anchor="end" font-weight="600" fill="{color}">Projected {} gap {gap:.2} mm</text>
<path d="M24 50H736 M24 338H736" stroke="#d4d9df"/>"##,
            self.plane,
            self.at * 1000.,
            self.axis
        );
        for (slice, name, x, ink) in [
            (lower, &self.lower, 24, "#1262b2"),
            (upper, &self.upper, 392, "#7044a5"),
        ] {
            write!(s,r#"<text fill="{ink}" x="{x}" y="363">{name}</text><path fill="none" stroke="{ink}" stroke-width="1.8" stroke-linecap="round" d=""#).unwrap();
            for pair in &slice.segments {
                let [a, b] = pair.map(screen);
                write!(s, "M{:.2} {:.2}L{:.2} {:.2}", a.x, a.y, b.x, b.y).unwrap();
            }
            s.push_str(r#""/>"#);
        }
        let a = screen(lower.max).y;
        let b = screen(upper.min).y;
        write!(
            s,
            r#"<path stroke="{color}" stroke-dasharray="4 4" d="M28 {a}H596 M28 {b}H596"/>
<path stroke="{color}" stroke-width="2" d="M596 {a}V{b} M590 {a}h12 M590 {b}h12"/>
<text x="612" y="{}">{:.2} mm</text><text x="612" y="{}">{:.2} mm</text></g></svg>"#,
            if a >= b { a + 16. } else { a - 5. },
            lower.max.y * 1000.,
            if a >= b { b - 5. } else { b + 16. },
            upper.min.y * 1000.
        )
        .unwrap();
        std::fs::write(output, s).map_err(|e| format!("{}: {e}", output.display()))
    }
    pub(super) fn measure(&self, scene: &Scene, output: &Path) -> Result<Value> {
        let (plane, axis) = (axis(&self.plane)?, axis(&self.axis)?);
        if plane == axis
            || self.max_gap < 0.
            || !self.max_gap.is_finite()
            || !self.at.is_finite()
            || self.lower == self.upper
        {
            return Err("select two distinct section axes and parts, finite station and nonnegative max_gap".into());
        }
        let lookup = |id: &str| {
            scene
                .parts
                .get(id)
                .ok_or_else(|| format!("unknown section part '{id}'"))
        };
        let lo = lookup(&self.lower)?;
        let hi = lookup(&self.upper)?;
        let lower = self.slice(lo, plane, axis)?;
        let upper = self.slice(hi, plane, axis)?;
        self.draw(&lower, &upper, output)?;
        let lower = lower.max.y;
        let upper = upper.min.y;
        let gap = upper - lower;
        Ok(
            json!({"ok":gap<=self.max_gap+1e-7,"section":output,"plane":self.plane,"at_mm":self.at*1000.,"axis":self.axis,
            "lower":self.lower,"upper":self.upper,"sources":[lo.source,hi.source],
            "lower_mm":lower*1000.,"upper_mm":upper*1000.,"gap_mm":gap*1000.,"max_gap_mm":self.max_gap*1000.}),
        )
    }
}

pub(super) fn boundaries(
    scene: &Scene,
    requests: &[[String; 2]],
) -> Result<(Vec<Value>, Vec<String>)> {
    let mut measurements = scene.seams();
    for [from, to] in requests {
        if !measurements
            .iter()
            .any(|v| v["from"] == *from && v["to"] == *to || v["from"] == *to && v["to"] == *from)
        {
            measurements.push(diagnostics::inspect_seam(scene, from, to)?);
        }
    }
    let complete = measurements
        .iter()
        .filter(|v| v["status"] == "complete" && v["span"] == json!([0., 1.]))
        .flat_map(|v| [v["from"].as_str(), v["to"].as_str()])
        .flatten()
        .collect::<BTreeSet<_>>();
    let mut unverified = Vec::new();
    for (name, p) in &scene.parts {
        if p.mesh.skin.is_empty() {
            continue;
        }
        for side in ["front", "rear", "left", "right"] {
            let key = format!("{name}.{side}");
            if !complete.contains(key.as_str()) {
                unverified.push(key)
            }
        }
    }
    Ok((measurements, unverified))
}

/// Peak per-view coverage avoids charging a part for repeated views of
/// the same surface. Give recommendations rather than changing the asset
/// because an unobserved part may still matter from another camera.
pub(super) fn budget(scene: &Scene, peaks: &[usize]) -> Vec<Value> {
    let mut rows = scene
        .parts
        .iter()
        .zip(peaks)
        .filter_map(|((id, p), &pixels)| {
            let triangles = p.mesh.triangles.len();
            if triangles < 128 || pixels >= triangles {
                return None;
            }
            let advice = if pixels == 0 {
                "Check hidden geometry at other angles before dropping it at distance."
            } else {
                "Test a coarser LOD here. Bake relief and keep silhouettes."
            };
            Some((
                triangles - pixels,
                json!({"part":id,"triangles":triangles,"peak_pixels":pixels,"suggestion":advice}),
            ))
        })
        .collect::<Vec<_>>();
    rows.sort_by_key(|row| std::cmp::Reverse(row.0));
    rows.into_iter().map(|(_, v)| v).collect()
}
