//! Geometric fits operate in the solved scene, before the final normal split.
use super::*;
use crate::{Instance, contact::Node};
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Deserialize, Serialize, Clone, PartialEq)]
#[serde(untagged)]
enum Targets {
    One(String),
    Many(Vec<String>),
}

#[derive(Deserialize, Serialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Projection {
    target: Targets,
    direction: Option<Vec3>,
    offset: Option<f32>,
    strength: Option<f32>,
    clearance: Option<f32>,
    smooth: Option<f32>,
    span: Option<f32>,
    sag: Option<f32>,
}

#[derive(Deserialize, Serialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Wrap {
    target: String,
    angle: f32,
    offset: Option<f32>,
    phase: Option<f32>,
    height: Option<f32>,
}

#[derive(Deserialize, Serialize, Clone, PartialEq)]
#[serde(untagged)]
enum Guide {
    Edge(String),
    Path(Vec<Vec3>),
}

#[derive(Deserialize, Serialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Rail {
    edge: Guide,
    offset: Option<f32>,
    reverse: Option<bool>,
    up: Option<Vec3>,
    region: Option<[f32; 2]>,
}

impl Modifier {
    pub(crate) fn inputs(&self) -> &[String] {
        match self {
            Self::Conform(p) | Self::Drape(p) => p.target.names(),
            Self::Wrap(w) => std::slice::from_ref(&w.target),
            Self::FollowEdge(Rail {
                edge: Guide::Edge(edge),
                ..
            }) => std::slice::from_ref(edge),
            _ => &[],
        }
    }

    pub(crate) fn dependencies(&self) -> impl Iterator<Item = &str> {
        self.inputs().iter().map(|s| {
            if matches!(self, Self::FollowEdge(_)) {
                s.split_once('.').map_or(s.as_str(), |(name, _)| name)
            } else {
                s.as_str()
            }
        })
    }

    pub(super) fn fit(
        &self,
        m: &mut Mesh,
        path: &mut [Vec3],
        frame: Frame,
        scene: &Scene,
        lod: usize,
    ) -> Result<Value> {
        match self {
            Self::Conform(p) | Self::Drape(p) => {
                let drape = matches!(self, Self::Drape(_));
                require(
                    drape == p.span.is_some() && (drape || p.sag.is_none()),
                    "drape requires span, use drape for span and sag",
                )?;
                let ids = self.inputs();
                require(
                    (1..=64).contains(&ids.len())
                        && ids.iter().enumerate().all(|(i, id)| !ids[..i].contains(id)),
                    "conform and drape require 1..64 distinct target names",
                )?;
                let targets: Vec<_> = ids.iter().map(|id| &scene.parts[id]).collect();
                p.apply(m, path, frame, &targets)
            }
            Self::Wrap(w) => w.apply(m, path, frame, &scene.parts[&w.target], lod),
            Self::FollowEdge(r) => r.apply(m, path, frame, scene, lod),
            _ => unreachable!(),
        }
    }
}

// The highest hit along the projection axis is the outer skin. Use the same
// displacement for every vertex in a column so shell thickness survives.
fn project(node: &Node, tris: &[[Vec3; 3]], p: Vec3, best: &mut f32) {
    if node.hi.z <= *best
        || p.x < node.lo.x - 1e-6
        || p.x > node.hi.x + 1e-6
        || p.y < node.lo.y - 1e-6
        || p.y > node.hi.y + 1e-6
    {
        return;
    }
    if let Some(children) = &node.split {
        for child in children.iter() {
            project(child, tris, p, best)
        }
        return;
    }
    for &[a, b, c] in &tris[node.range.clone()] {
        let u = (b - a).truncate();
        let v = (c - a).truncate();
        let d = u.perp_dot(v);
        if d.abs() < 1e-16 {
            continue;
        }
        let s = (p - a).truncate();
        let x = s.perp_dot(v) / d;
        let y = u.perp_dot(s) / d;
        if x >= -1e-5 && y >= -1e-5 && x + y <= 1.00001 {
            *best = best.max(a.z + x * (b.z - a.z) + y * (c.z - a.z));
        }
    }
}

struct Envelope {
    tree: Node,
    tris: Vec<[Vec3; 3]>,
}

impl Envelope {
    fn height(&self, p: Vec3) -> Option<f32> {
        let mut h = f32::NEG_INFINITY;
        project(&self.tree, &self.tris, p, &mut h);
        h.is_finite().then_some(h)
    }

    // Probe outward in a line, then bisect the first support boundary.
    fn support(&self, p: Vec3, dir: Vec3, span: f32) -> Option<(f32, f32)> {
        let mut lo = 0.;
        for i in 1..=16 {
            let mut hi = span * (i as f32 / 16.);
            if let Some(mut height) = self.height(p + hi * dir) {
                for _ in 0..10 {
                    let mid = 0.5 * (hi + lo);
                    if let Some(h) = self.height(p + mid * dir) {
                        hi = mid;
                        height = h;
                    } else {
                        lo = mid;
                    }
                }
                return Some((hi, height));
            }
            lo = hi;
        }
        None
    }

    fn bridge(&self, p: Vec3, span: f32, sag: f32) -> Option<f32> {
        // Prefer the narrowest crossing, with a parabolic drop between contacts.
        let mut shortest = span * 1.001;
        let mut best = None;
        for dir in [
            Vec3::X,
            Vec3::Y,
            (Vec3::X + Vec3::Y).normalize(),
            (Vec3::X - Vec3::Y).normalize(),
        ] {
            if let Some((a, h0)) = self.support(p, -dir, span)
                && let Some((b, h1)) = self.support(p, dir, span)
                && a + b < shortest
            {
                shortest = a + b;
                let t = a / shortest;
                best = Some(h0 + (h1 - h0) * t - sag * 4. * t * (1. - t));
            }
        }
        best
    }

    fn smooth(&self, p: Vec3, center: f32, radius: f32) -> f32 {
        if radius == 0. {
            return center;
        }
        let mut sum = 4. * center;
        let mut weight = 4.;
        for axis in [
            Vec3::X,
            Vec3::Y,
            (Vec3::X + Vec3::Y).normalize(),
            (Vec3::X - Vec3::Y).normalize(),
        ] {
            for sign in [-1., 1.] {
                for (scale, w) in [(0.5, 2.), (1., 1.)] {
                    if let Some(h) = self.height(p + axis * (sign * scale * radius)) {
                        sum += h * w;
                        weight += w;
                    }
                }
            }
        }
        sum / weight
    }
}

impl Projection {
    fn apply(
        &self,
        m: &mut Mesh,
        path: &mut [Vec3],
        frame: Frame,
        targets: &[&Instance],
    ) -> Result<Value> {
        let z = self
            .direction
            .unwrap_or(Vec3::Y)
            .try_normalize()
            .ok_or("E200 conform direction must be nonzero")?;
        let strength = self.strength.unwrap_or(1.);
        let smooth = self.smooth.unwrap_or_default();
        let sag = self.sag.unwrap_or_default();
        let offset = self.offset.unwrap_or_default();
        require(
            (0.0..=1.).contains(&strength),
            "conform strength must be in 0..1",
        )?;
        require(
            smooth >= 0.
                && self.clearance.is_none_or(|v| v >= 0.)
                && sag >= 0.
                && self.span.is_none_or(|v| v > 0.),
            "use nonnegative smooth, clearance and sag with a positive drape span",
        )?;
        let x = z.any_orthonormal_vector();
        let y = z.cross(x);
        let basis = |p: Vec3| Vec3::new(p.dot(x), p.dot(y), p.dot(z));
        let mut tris = Vec::new();
        for target in targets {
            tris.extend(
                target
                    .mesh
                    .triangles
                    .iter()
                    .map(|t| t.map(|k| basis(target.frame.point(target.mesh.points[k])))),
            );
        }
        let env = Envelope {
            tree: Node::new(&mut tris, 0, |t| *t),
            tris,
        };
        let base = m
            .points
            .iter()
            .map(|&p| frame.point(p).dot(z))
            .fold(f32::INFINITY, f32::min);
        let mut bridged = 0;
        let mut peak = 0f32;
        let mut min_gap = f32::INFINITY;
        let drape = self.span.is_some();
        let kind = if drape { "drape" } else { "conform" };
        let normal = frame.q.conjugate() * z;
        for (i, p) in m.points.iter_mut().chain(path).enumerate() {
            let world = frame.point(*p);
            let q = basis(world);
            let hit = env.height(q);
            let Some(h) = hit.or_else(|| self.span.and_then(|s| env.bridge(q, s, sag))) else {
                let hint = if drape {
                    "increase span or add support on both sides"
                } else {
                    "check direction and footprint or use drape to span gaps"
                };
                return Err(format!(
                    "E200 {kind} misses target surface at sample {i} world {world:.6} m. Targets {:?}, {hint}",
                    self.target.names()
                ));
            };
            let mut delta = (env.smooth(q, h, smooth) + offset - base) * strength;
            if hit.is_some() {
                if let Some(gap) = self.clearance.or(drape.then_some(0.)) {
                    delta = delta.max(h + gap - base);
                }
                min_gap = min_gap.min(q.z + delta - h);
            } else {
                bridged += 1;
            }
            peak = peak.max(delta.abs());
            *p += normal * delta;
        }
        Ok(
            json!({"operation":kind,"target":self.target,"bridged_samples":bridged,
            "min_sample_gap_mm":min_gap.is_finite().then_some(min_gap*1000.),"max_displacement_mm":peak*1000.}),
        )
    }
}

impl Targets {
    fn names(&self) -> &[String] {
        match self {
            Targets::One(id) => std::slice::from_ref(id),
            Targets::Many(ids) => ids,
        }
    }
}

// Outermost intersection along a horizontal ray. Keep the tree in the
// target's local coordinates so every angle can reuse it.
fn radial(node: &Node, tris: &[[Vec3; 3]], origin: Vec3, d: Vec3, best: &mut f32) {
    if origin.y < node.lo.y - 1e-6 || origin.y > node.hi.y + 1e-6 {
        return;
    }
    let mut t0 = *best;
    let mut t1 = f32::INFINITY;
    for axis in [0, 2] {
        let inv = d[axis].recip().clamp(-1e30, 1e30);
        let a = (node.lo[axis] - origin[axis] - 1e-6) * inv;
        let b = (node.hi[axis] - origin[axis] + 1e-6) * inv;
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
    }
    if t1 < t0 {
        return;
    }
    if let Some(children) = &node.split {
        for child in children.iter() {
            radial(child, tris, origin, d, best)
        }
        return;
    }
    for &[a, b, c] in &tris[node.range.clone()] {
        let e = b - a;
        let f = c - a;
        let h = d.cross(f);
        let det = e.dot(h);
        if det.abs() < 1e-16 {
            continue;
        }
        let delta = origin - a;
        let u = delta.dot(h) / det;
        let k = delta.cross(e);
        let v = d.dot(k) / det;
        if u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001 {
            *best = best.max(f.dot(k) / det)
        }
    }
}

// Split only edges spanning too much of the guide. Reuse sculpt's welded
// red-green split to interpolate UVs independently on either side of a seam.
fn refine_along(m: &mut Mesh, axis: usize, pitch: f32) -> Result<()> {
    for round in 0..=8 {
        let mut edges = BTreeMap::new();
        for tri in &m.triangles {
            for j in 0..3 {
                let (a, b) = key(tri[j], tri[(j + 1) % 3]);
                if (m.points[a][axis] - m.points[b][axis]).abs() > pitch * 1.00001 {
                    edges.entry((a, b)).or_insert(0);
                }
            }
            require(
                edges.is_empty() || m.triangles.len() + 2 * edges.len() <= 600_000,
                "guide refinement exceeds 600000 triangles. Lower source subdivisions",
            )?;
        }
        if edges.is_empty() {
            return Ok(());
        }
        require(
            round < 8,
            "guide detail exceeds vertex precision. Move the source closer to its local origin",
        )?;
        for (&(a, b), i) in &mut edges {
            *i = m.points.len();
            m.points.push(m.points[a].midpoint(m.points[b]));
        }
        sculpt::split(m, &edges);
    }
    unreachable!()
}

impl Wrap {
    fn apply(
        &self,
        m: &mut Mesh,
        path: &mut [Vec3],
        frame: Frame,
        target: &Instance,
        lod: usize,
    ) -> Result<Value> {
        require(
            self.angle > 0. && self.angle < 360.,
            "wrap needs an angle greater than 0 and below 360 degrees",
        )?;
        let mut tris = target
            .mesh
            .triangles
            .iter()
            .map(|t| t.map(|i| target.mesh.points[i]))
            .collect::<Vec<_>>();
        let tree = Node::new(&mut tris, 0, |t| *t);
        let axis = 0.5 * (tree.lo + tree.hi) + Vec3::Y * self.height.unwrap_or_default();
        let [lo, hi] = m.bounds();
        require(
            hi.x > lo.x,
            "wrap needs a strip with positive width along X",
        )?;
        let center = 0.5 * (hi + lo);
        let angle_pitch = [7.5, 15., 30.][lod.min(2)];
        refine_along(m, 0, (hi.x - lo.x) * angle_pitch / self.angle)?;
        let mut min_radius = f32::INFINITY;
        let mut max_radius = 0f32;
        for (i, p) in m.points.iter_mut().chain(path).enumerate() {
            let angle =
                self.phase.unwrap_or_default() + self.angle * ((p.x - center.x) / (hi.x - lo.x));
            let (s, c) = angle.to_radians().sin_cos();
            let d = Vec3::new(s, 0., c);
            let origin = axis + Vec3::Y * (p.y - center.y);
            let mut r = 0.;
            radial(&tree, &tris, origin, d, &mut r);
            if r <= 0. {
                return Err(format!(
                    "E200 wrap sample {i} misses {} at {angle:.3} degrees and local Y={:.6} m. Check strip height and target center",
                    self.target, origin.y
                ));
            }
            let radius = r + self.offset.unwrap_or_default() + (p.z - lo.z);
            require(
                radius > 0.,
                "wrap offset collapses the inner surface onto its axis. Increase offset",
            )?;
            min_radius = min_radius.min(radius);
            max_radius = max_radius.max(radius);
            *p = frame.q.conjugate() * (target.frame.point(origin + d * radius) - frame.p);
        }
        Ok(
            json!({"operation":"wrap","target":self.target,"radii_mm":[min_radius*1000.,max_radius*1000.],"angle":self.angle}),
        )
    }
}

struct Station {
    p: Vec3,
    direction: Option<Vec3>,
    length: f32,
    q: Quat,
}

impl Rail {
    fn apply(
        &self,
        m: &mut Mesh,
        path: &mut [Vec3],
        frame: Frame,
        scene: &Scene,
        lod: usize,
    ) -> Result<Value> {
        let reverse = self.reverse.unwrap_or(false);
        let [start, end] = self.region.unwrap_or([0., 1.]);
        require(
            start >= 0. && start < end && end <= 1.,
            "follow_edge region must increase within 0..1",
        )?;
        let mut stations = Vec::new();
        let point = |p, direction| Station {
            p,
            direction,
            length: 0.,
            q: Quat::IDENTITY,
        };
        let guide = match &self.edge {
            Guide::Edge(edge) => {
                let samples = crate::bridge::edge(scene, edge, reverse)?;
                // UV winding depends on the panel's back vector. Preserve the
                // physical outside even on an upside-down or reflected skin.
                let (name, side) = edge
                    .split_once('.')
                    .ok_or("E200 follow_edge needs part.side")?;
                let (_, [a, b, c]) = scene.parts[name].mesh.skin[0];
                let inward = (b - a).perp_dot(c - a) < 0.;
                let flip = matches!(side, "rear" | "left") ^ reverse ^ inward;
                for sample in samples {
                    stations.push(point(
                        sample.p,
                        Some(if flip { -sample.dir } else { sample.dir }),
                    ));
                }
                edge.as_str()
            }
            Guide::Path(points) => {
                require(
                    (2..=65536).contains(&points.len()),
                    "follow_edge requires 2..65536 XYZ points",
                )?;
                stations.extend(points.iter().map(|&p| point(p, None)));
                if reverse {
                    stations.reverse()
                }
                "path"
            }
        };
        let dirs = stations
            .windows(2)
            .map(|p| {
                (p[1].p - p[0].p)
                    .try_normalize()
                    .ok_or("E200 follow_edge guide has repeated points".to_string())
            })
            .collect::<Result<Vec<_>>>()?;
        let mut length = 0.;
        let mut prev = None;
        for (i, st) in stations.iter_mut().enumerate() {
            let z = (dirs[i.saturating_sub(1)] + dirs[i.min(dirs.len() - 1)])
                .try_normalize()
                .ok_or("E200 follow_edge reverses tangent. Soften the guide corner")?;
            let up = if let Some(up) = self.up {
                up
            } else if let Some(d) = st.direction {
                d.cross(z)
            } else if let Some((_, last_tangent, last_up)) = prev {
                Quat::from_rotation_arc(last_tangent, z) * last_up
            } else if z.y.abs() < 0.999 {
                Vec3::Y
            } else {
                Vec3::Z
            };
            let x = up
                .cross(z)
                .try_normalize()
                .ok_or("E200 follow_edge up must be nonparallel to tangent")?;
            let y = z.cross(x);
            st.q = Quat::from_mat3(&glam::Mat3::from_cols(x, y, z));
            if let Some((p, _, _)) = prev {
                length += st.p.distance(p);
            }
            st.length = length;
            prev = Some((st.p, z, y));
        }
        let [lo, hi] = m.bounds();
        require(
            hi.z > lo.z && length.is_finite(),
            "follow_edge needs a finite guide and positive length along Z",
        )?;
        let center = 0.5 * (hi + lo);
        let divisions = (stations.len() - 1).min(64 >> lod.min(2));
        refine_along(m, 2, (hi.z - lo.z) / divisions as f32)?;
        for p in m.points.iter_mut().chain(path) {
            let s = length * (start + (end - start) * (p.z - lo.z) / (hi.z - lo.z)).clamp(0., 1.);
            let i = stations
                .partition_point(|st| st.length < s)
                .clamp(1, stations.len() - 1);
            let (a, b) = (&stations[i - 1], &stations[i]);
            let t = (s - a.length) / (b.length - a.length);
            let cross = Vec3::new(
                p.x - center.x,
                p.y - lo.y + self.offset.unwrap_or_default(),
                0.,
            );
            let world = a.p.lerp(b.p, t) + a.q.slerp(b.q, t) * cross;
            *p = frame.q.conjugate() * (world - frame.p);
        }
        Ok(
            json!({"operation":"follow_edge","guide":guide,"length_mm":length*(end-start)*1000.,"stations":stations.len()}),
        )
    }
}
