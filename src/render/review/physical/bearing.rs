//! Infer possible bearing faults from the actual triangles of an attachment.
//! Probe an insert's planar underside in its own frame, even on a rotated host.
//! A sample over a hole sees no support. The disk of a washer is never assumed
//! to be a solid disk, and a bounding box alone cannot confirm contact.
use super::{Asset, BTreeMap, BTreeSet, Scene, Value, Vec3, issue, json, source};
use crate::Instance;

const SIDE: usize = 13;
const N: usize = SIDE * SIDE;
const TOUCH: f32 = 0.00005;
const SEARCH: f32 = 0.001;
const MAX_TRIANGLES: usize = 2_000_000;
const MAX_MOUNTS: usize = 4096;

struct Footprint {
    // Grid coordinates in the attached part's frame and distances from
    // the local base to the nearest opposing host triangle along local -Y.
    grid: [Vec3; N],
    occupied: [bool; N],
    depth: [f32; N],
}

impl Footprint {
    fn new(part: &Instance) -> Option<Self> {
        let [lo, hi] = part.mesh.bounds();
        if lo.y.abs() > TOUCH || lo.x >= hi.x || lo.z >= hi.z {
            return None;
        }
        let step = (hi - lo) / SIDE as f32;
        let mut f = Self {
            grid: std::array::from_fn(|i| {
                lo + step * Vec3::new((i % SIDE) as f32 + 0.5, 0., (i / SIDE) as f32 + 0.5)
            }),
            occupied: [false; N],
            depth: [f32::INFINITY; N],
        };
        // Require genuinely flat material at the base. Curved interfaces
        // and tilted contacts need an authored seat with its own normal.
        for t in &part.mesh.triangles {
            let tri = t.map(|i| part.mesh.points[i]);
            if tri.iter().all(|p| p.y - lo.y < 1e-6) {
                f.rasterize(tri, true);
            }
        }
        (f.occupied.iter().filter(|b| **b).count() >= 16).then_some(f)
    }

    fn rasterize(&mut self, [a, b, c]: [Vec3; 3], base: bool) {
        let lo = a.min(b).min(c);
        let hi = a.max(b).max(c);
        let first = self.grid[0];
        let last = self.grid[N - 1];
        if hi.x < first.x
            || hi.z < first.z
            || lo.x > last.x
            || lo.z > last.z
            || hi.y < first.y - SEARCH
            || lo.y > first.y + SEARCH
        {
            return;
        }
        let normal = (b - a).cross(c - a);
        let sign = if base { -1. } else { 1. };
        // Sloping sides, bore walls and roundovers are not parallel land.
        if sign * normal.y <= normal.length() * 0.996 {
            return;
        }
        for (i, p) in self.grid.iter().enumerate() {
            if self.occupied[i] == base || p.x < lo.x || p.x > hi.x || p.z < lo.z || p.z > hi.z {
                continue;
            }
            let s = (*p - a).cross(c - a).y / normal.y;
            let t = (b - a).cross(*p - a).y / normal.y;
            if s.min(t).min(1. - s - t) < -1e-5 {
                continue;
            }
            if base {
                self.occupied[i] = true;
            } else {
                let d = first.y - (a.y + s * (b.y - a.y) + t * (c.y - a.y));
                if d.abs() <= SEARCH && d.abs() < self.depth[i].abs() {
                    self.depth[i] = d;
                }
            }
        }
    }

    fn measure(mut self, part: &Instance, host: &Instance) -> Option<Measurement> {
        let inv = part.frame.q.conjugate();
        let delta = inv * (host.frame.p - part.frame.p);
        let rotation = inv * host.frame.q;
        for t in &host.mesh.triangles {
            self.rasterize(t.map(|i| delta + rotation * host.mesh.points[i]), false);
        }
        let mut samples = 0;
        let mut touching = 0;
        let mut separated = 0;
        let mut min = SEARCH;
        let mut max = -SEARCH;
        let mut witness = None;
        for ((p, occupied), d) in self.grid.into_iter().zip(self.occupied).zip(self.depth) {
            if !occupied {
                continue;
            }
            samples += 1;
            if d.abs() <= TOUCH {
                touching += 1;
            } else {
                witness.get_or_insert_with(|| part.frame.point(p));
                if d.is_finite() {
                    if d < -TOUCH {
                        // An insertion is not an unsupported contact.
                        return None;
                    }
                    min = min.min(d);
                    max = max.max(d);
                    separated += 1;
                }
            }
        }
        Some(Measurement {
            samples,
            touching,
            separated,
            min,
            max,
            witness,
        })
    }
}

struct Measurement {
    samples: usize,
    touching: usize,
    separated: usize,
    min: f32,
    max: f32,
    witness: Option<Vec3>,
}
impl Measurement {
    fn kind(&self) -> Option<&'static str> {
        if self.touching == 0
            && self.separated * 10 >= self.samples * 9
            && self.max - self.min <= TOUCH
        {
            Some("mount_gap")
        } else if self.touching >= 4 && (self.samples - self.touching) * 20 >= self.samples {
            Some("partial_bearing")
        } else {
            None
        }
    }
}

struct Sample<'a> {
    id: &'a str,
    host: &'a str,
    measurement: Measurement,
    changed: bool,
}

pub(super) fn analyze<'a>(
    asset: &Asset,
    scene: &'a Scene,
    changed: &BTreeSet<&str>,
    rows: &mut Vec<Value>,
    resolved_gaps: &mut BTreeSet<(&'a str, &'a str)>,
) -> Value {
    let mut groups: BTreeMap<_, Vec<Sample>> = BTreeMap::new();
    let mut budget = MAX_TRIANGLES;
    let (mut measured, mut skipped, mut attempted, mut declared, mut omitted) = (0, 0, 0, 0, 0);
    let specs: BTreeMap<_, _> = asset.parts.iter().map(|p| (p.id.as_str(), p)).collect();
    for (id, part) in &scene.parts {
        let Some(host) = part.parent.as_deref() else {
            continue;
        };
        let Some(parent) = scene.parts.get(host) else {
            continue;
        };
        let root = id.split_once('[').map_or(id.as_str(), |(name, _)| name);
        let Some(spec) = specs.get(root) else {
            continue;
        };
        let Some((_, anchor)) = spec.on.as_deref().and_then(|s| s.split_once('.')) else {
            continue;
        };
        if !matches!(
            anchor,
            "top" | "bottom" | "left" | "right" | "front" | "back" | "rear"
        ) {
            continue;
        }
        if spec.seat.is_some()
            || spec.fit_in.is_some()
            || spec.joint.as_ref().is_some_and(|j| j.host == host)
        {
            resolved_gaps.insert((id, host));
            declared += 1;
            continue;
        }
        let cost = part.mesh.triangles.len() + parent.mesh.triangles.len();
        if cost > budget || attempted >= MAX_MOUNTS {
            omitted += 1;
            continue;
        }
        attempted += 1;
        budget -= cost;
        let Some(measurement) = Footprint::new(part).and_then(|f| f.measure(part, parent)) else {
            skipped += 1;
            continue;
        };
        // The measured gap supersedes the axis-aligned near_gap heuristic.
        if measurement.kind() == Some("mount_gap") {
            resolved_gaps.insert((id, host));
        }
        measured += 1;
        groups
            .entry((part.source.as_deref().unwrap_or(root), source(scene, host)))
            .or_default()
            .push(Sample {
                id,
                host,
                measurement,
                changed: changed.contains(id.as_str()) || changed.contains(host),
            });
    }
    let mut flagged = 0;
    for peers in groups.values() {
        let typical = peers
            .iter()
            .find(|p| p.measurement.touching == p.measurement.samples);
        let full = peers
            .iter()
            .filter(|p| p.measurement.touching == p.measurement.samples)
            .count();
        let outlier = full >= 2 && full * 2 > peers.len();
        for kind in ["mount_gap", "partial_bearing", "missed_bearing"] {
            let affected = peers
                .iter()
                .filter(|p| {
                    let m = &p.measurement;
                    m.kind() == Some(kind)
                        || (kind == "missed_bearing"
                            && outlier
                            && m.touching == 0
                            && m.separated == 0)
                })
                .collect::<Vec<_>>();
            let Some(sample) = affected.iter().max_by_key(|s| {
                (
                    s.changed,
                    std::cmp::Reverse(s.measurement.touching * 1000 / s.measurement.samples),
                )
            }) else {
                continue;
            };
            let m = &sample.measurement;
            let hint = if kind == "mount_gap" {
                "Check the normal offset against the measured gap. Declare the intended spacing with a seat."
            } else {
                "Inspect the bearing against the parent's edge and openings. Check the offset or declare a smaller seat if the overhang is intentional."
            };
            let rank = if outlier {
                210
            } else if kind == "mount_gap" {
                150
            } else {
                135
            };
            let mut r = issue(
                scene,
                kind,
                sample.id,
                Some(sample.host),
                m.witness.unwrap(),
                rank + usize::from(sample.changed) * 50,
                hint,
            );
            r["samples"] = json!(m.samples);
            r["supported"] = json!(m.touching);
            r["unsupported"] = json!(m.samples - m.touching);
            r["fraction_supported"] = json!(m.touching as f32 / m.samples as f32);
            r["axis"] = json!(scene.parts[sample.id].frame.normal());
            r["affected"] = json!(affected.len());
            r["examples"] = json!(
                affected
                    .iter()
                    .take(4)
                    .map(|p| [p.id, p.host])
                    .collect::<Vec<_>>()
            );
            r["instances"] = json!(peers.len());
            r["outlier"] = json!(outlier);
            r["fully_seated_peers"] = json!(full);
            r["typical"] = json!(typical.map(|p| p.id));
            r["confidence"] = json!(if outlier { "high" } else { "moderate" });
            r["evidence"] = json!(if outlier {
                "peer_contrast"
            } else {
                "sampled_footprint"
            });
            if m.separated > 0 {
                r["gap_range_mm"] = json!([m.min * 1000., m.max * 1000.]);
            }
            rows.push(r);
            flagged += affected.len();
        }
    }
    json!({"samples_per_axis":SIDE,"touch_tolerance_mm":TOUCH*1000.,"search_mm":SEARCH*1000.,"measured":measured,"declared":declared,"skipped":skipped,"omitted":omitted,"flagged":flagged})
}

/// Recheck one advisory bearing without relying on truncation or peer grouping.
/// Silence from discovery alone never proves that an attachment gained support.
pub fn bearing_contact(scene: &Scene, id: &str) -> crate::Result<Value> {
    let part = scene.parts.get(id).ok_or("missing bearing part")?;
    let host = part.parent.as_deref().ok_or("bearing needs a parent")?;
    let parent = scene.parts.get(host).ok_or("missing bearing parent")?;
    let m = Footprint::new(part)
        .and_then(|f| f.measure(part, parent))
        .ok_or("bearing is not measurable as a planar attachment")?;
    Ok(json!({
        "kind":"sampled_bearing","part":id,"host":host,"ok":m.samples==m.touching,
        "samples":m.samples,"supported":m.touching,"unsupported":m.samples-m.touching,
        "first_miss":m.witness,"touch_tolerance_mm":TOUCH*1000.
    }))
}
