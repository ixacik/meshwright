//! Optional diagnostics for authored fits and highlight distortion.
use crate::{
    Frame, Instance, Result, Scene,
    spec::{Asset, Form, Part},
};
use glam::{Vec2, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Deserialize, Clone, PartialEq)]
#[serde(untagged)]
enum Pocket {
    Name(String),
    Index(usize),
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Fit {
    pub(crate) host: String,
    pocket: Pocket,
    #[serde(default)]
    gap: f32,
    #[serde(default)]
    clearance: f32,
}

const EPS: f32 = 1e-7;
fn edges(p: &[Vec2]) -> impl Iterator<Item = (Vec2, Vec2)> + '_ {
    p.iter().copied().zip(p.iter().copied().cycle().skip(1))
}

// Project the whole insert through the narrowest section of the recess.
// The convex hull also reserves the space between disconnected lobes.
pub(crate) fn hull(mut v: Vec<Vec2>) -> Vec<Vec2> {
    v.sort_unstable_by(|a, b| a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y)));
    v.dedup();
    let mut out: Vec<Vec2> = Vec::new();
    for _ in 0..2 {
        let start = out.len();
        for &c in &v {
            while out.len() >= start + 2 {
                let b = out[out.len() - 1];
                let a = out[out.len() - 2];
                if (b - a).perp_dot(c - b) > 0. {
                    break;
                }
                out.pop();
            }
            out.push(c);
        }
        out.pop();
        v.reverse();
    }
    out
}

fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let edge = b - a;
    (a + edge * ((p - a).dot(edge) / edge.length_squared()).clamp(0., 1.)).distance(p)
}

fn signed_gap(rim: &[Vec2], insert: &[Vec2]) -> f32 {
    let mut gap = f32::INFINITY;
    // Exact point-to-segment distance on both polygons. Negative samples
    // show an overhang. A proper crossing can occur between all samples.
    for &p in insert {
        let mut d = f32::INFINITY;
        let mut inside = false;
        for (a, b) in edges(rim) {
            d = d.min(segment_distance(p, a, b));
            if (a.y > p.y) != (b.y > p.y) && ((b - a).perp_dot(p - a) > 0.) == (b.y > a.y) {
                inside = !inside;
            }
        }
        gap = gap.min(if inside { d } else { -d });
    }
    if gap < -EPS {
        return gap;
    }
    for (p, q) in edges(rim) {
        let mut d = f32::INFINITY;
        let mut inside = true;
        for (a, b) in edges(insert) {
            d = d.min(segment_distance(p, a, b));
            let x = (b - a).perp_dot(p - a);
            let y = (b - a).perp_dot(q - a);
            inside &= x > 0.;
            let u = (q - p).perp_dot(a - p);
            let v = (q - p).perp_dot(b - p);
            // A point touching the rim can move a few ulps when a rotated
            // attachment is transformed back into the host's local frame.
            if x * y < 0.
                && u * v < 0.
                && x.abs().min(y.abs()) > EPS * (b - a).length()
                && u.abs().min(v.abs()) > EPS * (q - p).length()
            {
                return -2. * EPS;
            }
        }
        gap = gap.min(if inside { -d } else { d });
    }
    gap
}

fn bounds(p: &[Vec2]) -> (Vec2, Vec2) {
    let (a, b) = p.iter().fold(
        (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
        |(lo, hi), &q| (lo.min(q), hi.max(q)),
    );
    ((b + a) * 0.5, b - a)
}

struct Aperture {
    frame: Frame,
    rim: Vec<Vec2>,
    depth: f32,
    through: bool,
    name: Value,
}

impl Fit {
    pub(crate) fn named(host: String, name: String, gap: f32, clearance: f32) -> Self {
        Self {
            host,
            pocket: Pocket::Name(name),
            gap,
            clearance,
        }
    }
    fn aperture(&self, host: &Part, instance: &Instance, n: usize) -> Result<Aperture> {
        if self.gap < 0. || self.clearance < 0. {
            return Err("Fit gap and clearance must be nonnegative".into());
        }
        if !host.modifiers.is_empty() {
            return Err("Measure against an undeformed pocket host. Its source outline may have changed after modifiers.".into());
        }
        let (frame, rim, height, depth, name) = match &self.pocket {
            Pocket::Name(name) => {
                let cut = host
                    .pockets
                    .iter()
                    .find(|c| c.name == *name)
                    .ok_or_else(|| {
                        format!(
                            "No pocket '{name}' on '{}'. Check the feature name",
                            self.host
                        )
                    })?;
                let frame = cut.audit_frame(instance);
                let height = instance
                    .mesh
                    .points
                    .iter()
                    .map(|&v| frame.normal().dot(frame.p - instance.frame.point(v)))
                    .fold(0., f32::max);
                (frame, cut.contour(n)?, height, cut.depth, json!(name))
            }
            Pocket::Index(i) => {
                let Form::Plate(plate) = &host.form else {
                    return Err("Use a named pocket or a zero-based plate cut index".into());
                };
                let (rim, height, depth) = plate.audit_cut(*i, n)?;
                (
                    instance.frame.child(Vec3::Y * height, glam::Quat::IDENTITY),
                    rim,
                    height,
                    depth,
                    json!(i),
                )
            }
        };
        let through = depth == 0. || (depth - height).abs() < EPS;
        if through && self.clearance > 0. {
            return Err(
                "Through cuts have no floor. Remove clearance or use a blind pocket".into(),
            );
        }
        Ok(Aperture {
            frame,
            rim,
            depth: if depth == 0. { height } else { depth },
            through,
            name,
        })
    }

    fn measure(&self, insert: &Instance, cavity: &Aperture, part: &Part) -> Result<Value> {
        let frame = cavity.frame;
        let inverse = frame.q.conjugate();
        let mut bottom = f32::INFINITY;
        let mut top = f32::NEG_INFINITY;
        let mut points = Vec::with_capacity(insert.mesh.points.len());
        for &p in &insert.mesh.points {
            let v = inverse * (insert.frame.q * p + (insert.frame.p - frame.p));
            bottom = bottom.min(v.y);
            top = top.max(v.y);
            points.push(Vec2::new(v.x, v.z));
        }
        let footprint = hull(points);
        if footprint.len() < 3 || footprint.len().saturating_mul(cavity.rim.len()) > 4_000_000 {
            return Err(
                "Insert projection collapsed or too complex. Reduce the tessellation".into(),
            );
        }
        let gap = signed_gap(&cavity.rim, &footprint);
        let clearance = bottom + cavity.depth;
        let (center, span) = bounds(&footprint);
        let (target, size) = bounds(&cavity.rim);
        let limit = size - 2. * self.gap;
        let mut fixes = Vec::new();
        if gap + EPS < self.gap {
            for i in 0..2 {
                let axis = [Vec3::X, Vec3::Z][i];
                let local = (insert.frame.q.conjugate() * (frame.q * axis)).abs();
                let parameter = if local.max_element() > 0.999999
                    && part.modifiers.is_empty()
                    && matches!(part.form, Form::Box { .. })
                {
                    ["width", "height", "depth"][local.max_position()]
                } else {
                    ["projected_width", "projected_depth"][i]
                };
                if span[i] > limit[i] + EPS {
                    fixes.push(json!({"parameter":parameter,"current_mm":span[i]*1000.,
                        "limit_mm":limit[i]*1000.,"advice":"Reduce this span or enlarge the pocket, then recheck the corner radii."}));
                } else if (center[i] - target[i]).abs() * 2. + span[i] > limit[i] + EPS {
                    fixes.push(json!({"parameter":(["face_x","face_z"][i]),"current_mm":center[i]*1000.,
                        "target_mm":target[i]*1000., "advice":"Move the insert toward the center in the pocket frame."}));
                }
            }
            if fixes.is_empty() {
                fixes.push(json!({"parameter":"outline","advice":"Check the corner radii and orientation. The projected convex hull reaches the pocket boundary or required gap."}));
            }
        }
        if !cavity.through && clearance + EPS < self.clearance {
            fixes.push(json!({"parameter":"pocket.depth","current_mm":1000.*cavity.depth,
                "minimum_mm":1000.*(self.clearance-bottom),"advice":"Deepen the pocket or raise the insert."}));
        }
        if bottom > EPS || cavity.through && cavity.depth > 0. && top < -cavity.depth - EPS {
            fixes.push(
                json!({"parameter":"face_y","current_bottom_mm":bottom*1000.,
                "advice":"Move the insert along the face normal until it reaches the opening."}),
            );
        }
        Ok(
            json!({"ok":fixes.is_empty(),"pocket":cavity.name,"gap_mm":1000.*gap.max(0.),"required_gap_mm":1000.*self.gap,
            "overhang":gap < -EPS,"floor_clearance_mm":(!cavity.through).then_some(1000.*clearance),
            "required_clearance_mm":self.clearance*1000., "fixes":fixes}),
        )
    }
}

// Scan each unique welded mesh once. Only axis-aligned lands large enough to
// visibly bend a reflection qualify. Rounded fillets naturally have gradients.
fn shading(instance: &Instance) -> Option<Value> {
    let mesh = &instance.mesh;
    let [lo, hi] = mesh.bounds();
    let size = hi - lo;
    let mut worst = 0.;
    let mut hit = None;
    for (i, &tri) in mesh.triangles.iter().enumerate() {
        let p = tri.map(|k| mesh.points[k]);
        let cross = (p[1] - p[0]).cross(p[2] - p[0]);
        let axis = cross.abs().max_position();
        let tolerance = 8. * f32::EPSILON * lo[axis].abs().max(hi[axis].abs());
        if p.iter().any(|q| (q[axis] - p[0][axis]).abs() > tolerance) {
            continue;
        }
        let width = (axis + 1) % 3;
        let depth = (axis + 2) % 3;
        if cross[axis].abs() < 0.002 * size[width] * size[depth] {
            continue;
        }
        let n = mesh.normals[i];
        let normal = cross.normalize();
        let mut deviation = 0f32;
        let mut swing = 0f32;
        let mut gradient = 0f32;
        for k in 0..3 {
            let j = (k + 1) % 3;
            let turn = n[k].distance(n[j]);
            swing = swing.max(turn);
            deviation = deviation.max(n[k].distance(normal));
            gradient = gradient.max(turn / p[k].distance(p[j]));
        }
        if swing > 0.05 && deviation > worst {
            worst = deviation;
            let degrees = |chord: f32| 2. * (0.5 * chord).min(1.).asin().to_degrees();
            hit = Some(json!({"triangle":i,"plane_axis":(["x","y","z"][axis]),
                "max_deviation_deg":degrees(deviation), "normal_swing_deg":degrees(swing),
                "edge_gradient_per_m":gradient}));
        }
    }
    hit
}

/// Inspect the current compiled LOD. In compact mode limit failure samples and
/// omit successful measurements. Only authored fit constraints can fail.
pub fn audit(asset: &Asset, scene: &Scene, lod: u8, compact: bool) -> Value {
    let mut fits = vec![];
    let mut failures = 0;
    let mut count = 0;
    let n = (asset.segments >> lod.min(2)).max(12);
    let declarations: BTreeMap<_, _> = asset.parts.iter().map(|p| (p.id.as_str(), p)).collect();
    for part in &asset.parts {
        if let Some(seat) = &part.seat
            && !(lod == 2 && part.detail)
        {
            for j in 0..part.radial.as_ref().map_or(1, |r| r.count) {
                let id = if part.radial.is_some() {
                    format!("{}[{j}]", part.id)
                } else {
                    part.id.clone()
                };
                let mut row = scene
                    .parts
                    .get(&id)
                    .ok_or_else(|| format!("missing insert {id}"))
                    .and_then(|p| seat.measure(scene, p))
                    .unwrap_or_else(|e| json!({"kind":"seat","ok":false,"error":e}));
                count += 1;
                row["part"] = json!(id);
                row["source"] = json!(part.source);
                let failed = row["ok"] != true;
                failures += usize::from(failed);
                if !compact || failed && fits.len() < 4 {
                    fits.push(row);
                }
            }
        }
        let Some(fit) = &part.fit_in else { continue };
        if lod == 2 && part.detail {
            continue;
        }
        let host_id = fit.host.split('[').next().unwrap();
        let host = declarations.get(host_id);
        let aperture = match (host, scene.parts.get(&fit.host)) {
            (Some(p), Some(i)) => fit.aperture(p, i, n),
            _ => Err(format!(
                "Missing fit host '{}'. Check the part name and LOD",
                fit.host
            )),
        };
        for j in 0..part.radial.as_ref().map_or(1, |r| r.count) {
            count += 1;
            let id = if part.radial.is_some() {
                format!("{}[{j}]", part.id)
            } else {
                part.id.clone()
            };
            let measured = match (&aperture, scene.parts.get(&id)) {
                (Err(e), _) => Err(e.clone()),
                (Ok(cavity), Some(insert)) => fit.measure(insert, cavity, part),
                _ => Err(format!("Insert {id} is not present in the compiled mesh")),
            };
            let mut item = measured.unwrap_or_else(|e| json!({"ok":false,"error":e}));
            item["part"] = json!(id);
            item["source"] = json!(part.source);
            item["host"] = json!(fit.host);
            item["host_source"] = json!(host.and_then(|p| p.source.as_deref()));
            if item["ok"] != true {
                failures += 1;
            }
            if !compact || item["ok"] != true && fits.len() < 4 {
                fits.push(item);
            }
        }
    }
    let relationships = crate::review::assembly_checks(asset, scene);
    for row in &relationships {
        let failed = row["ok"] != true;
        failures += usize::from(failed);
        count += 1;
        if !compact || failed && fits.len() < 4 {
            fits.push(row.clone());
        }
    }
    let mut shading_count = 0;
    let mut highlights = vec![];
    let mut seen = BTreeMap::new();
    for (id, inst) in &scene.parts {
        let key = std::sync::Arc::as_ptr(&inst.mesh);
        if let Some(item) = seen.entry(key).or_insert_with(|| shading(inst)) {
            shading_count += 1;
            if !compact || highlights.len() < 3 {
                let mut hit = item.clone();
                hit["part"] = json!(id);
                hit["source"] = json!(inst.source);
                highlights.push(hit);
            }
        }
    }
    json!({"ok":failures==0,"fit_count":count,"failed_fits":failures,"fits":fits,
        "shading":{"advisories":shading_count,"samples":highlights,
        "advice":(shading_count>0).then_some("Inspect the marked planar land in zebra or curvature. For a narrow bevel, try .shading(\"machined\") or add a support ring.")}})
}
