//! Analytic through cuts and blind recesses on an extruded plate. The profile
//! loops are shared by the wall and both caps, even where normals split.
use crate::{
    Mesh, Result,
    geometry::require,
    openings::Surface,
    profiles::{Profile, simple},
    regions::{crosses, orient, triangulate_planar},
};
use glam::{Vec2, Vec3};
use serde::Deserialize;
mod bevel;
mod features;
pub(crate) use features::insert;
pub use features::{EdgeFillet, Pocket};

/// Positive depth points along the missing coordinate by default.
/// Keep the local +Y cap, anchors and UV projection in sketch space.
#[derive(Deserialize, Clone, Copy, PartialEq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Plane {
    Xy,
    #[default]
    Xz,
    Yz,
}

impl Plane {
    pub(crate) fn rotation(self, reverse: bool) -> glam::Quat {
        let (x, y) = match self {
            Self::Xz => (Vec3::X, Vec3::Y),
            Self::Xy => (Vec3::X, Vec3::Z),
            Self::Yz => (Vec3::Y, Vec3::X),
        };
        let y = if reverse { -y } else { y };
        glam::Quat::from_mat3(&glam::Mat3::from_cols(x, y, x.cross(y)))
    }

    // Correct the parity of the sketch basis without reflecting the
    // exported instance frame or changing the orientation of its normals.
    pub(crate) fn v(self, reverse: bool) -> f32 {
        if (self == Self::Xz) ^ reverse {
            1.
        } else {
            -1.
        }
    }
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Plate {
    #[serde(default)]
    pub(crate) plane: Plane,
    #[serde(default)]
    pub(crate) reverse: bool,
    #[serde(default)]
    auto_bevel: bool,
    pub(crate) outline: Profile,
    height: f32,
    #[serde(default)]
    cuts: Vec<(Vec2, Profile, f32, f32)>,
    #[serde(default)]
    detail_cuts: Vec<(Vec2, Profile, f32, f32)>,
    #[serde(default)]
    detail_until_lod: usize,
    #[serde(default)]
    bevel: f32,
}

fn edges<T: Copy>(p: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    p.iter().copied().zip(p.iter().copied().cycle().skip(1))
}

// Contact is an error too. This avoids zero-width strips and non-manifold cuts.
fn bounds_2d(points: &[Vec2]) -> (Vec2, Vec2) {
    points.iter().fold(
        (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY)),
        |(lo, hi), &v| (lo.min(v), hi.max(v)),
    )
}

fn intersects(a: &[Vec2], b: &[Vec2]) -> bool {
    let (a0, a1) = bounds_2d(a);
    let (b0, b1) = bounds_2d(b);
    if a1.cmplt(b0).any() || b1.cmplt(a0).any() {
        return false;
    }
    edges(a).any(|(p, q)| edges(b).any(|(r, s)| crosses(p, q, r, s)))
}

fn inside(p: Vec2, outline: &[Vec2]) -> bool {
    edges(outline)
        .filter(|&(a, b)| (a.y > p.y) != (b.y > p.y) && (orient(a, b, p) > 0.) == (b.y > a.y))
        .count()
        % 2
        == 1
}

pub(crate) fn contour(shape: &Profile, n: usize) -> Result<Vec<Vec2>> {
    // Permit sharp corners and exact capsules here without changing the
    // vertex correspondence rules used by interpolated lofts.
    let Profile::Rounded([w, d, r]) = *shape else {
        return shape.contour(n);
    };
    require(
        w > 0. && d > 0. && r >= 0. && r <= w.min(d) * 0.5,
        "plate radius must lie between zero and half the smaller span",
    )?;
    let (a, b) = (w * 0.5 - r, d * 0.5 - r);
    if r == 0. {
        return Ok(vec![
            Vec2::new(a, -b),
            Vec2::new(-a, -b),
            Vec2::new(-a, b),
            Vec2::new(a, b),
        ]);
    }
    let steps = n.div_ceil(4);
    let mut pts = Vec::new();
    for corner in 0..4 {
        let c = Vec2::new(
            if corner == 0 || corner == 3 { a } else { -a },
            if corner < 2 { -b } else { b },
        );
        for i in 0..=steps {
            let (s, cosa) = match i {
                0 => (0., 1.),
                j if j == steps => (1., 0.),
                _ => (std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32).sin_cos(),
            };
            let u = match corner {
                0 => Vec2::new(cosa, -s),
                1 => Vec2::new(-s, -cosa),
                2 => Vec2::new(-cosa, s),
                _ => Vec2::new(s, cosa),
            };
            let p = c + r * u;
            if pts.last() != Some(&p) && pts.first() != Some(&p) {
                pts.push(p);
            }
        }
    }
    Ok(pts)
}

// Clockwise loops in XZ. A positive signed width opens the mouth of a cut,
// a negative one chamfers the outside edge of the plate.
pub(crate) fn offset(p: &[Vec2], width: f32) -> Result<Vec<Vec2>> {
    require(p.len() >= 3, "offset requires at least three vertices")?;
    if width == 0. {
        return Ok(p.to_vec());
    }
    let q = bisectors(p, width);
    require(
        simple(&q)
            && edges(p)
                .zip(edges(&q))
                .all(|((a, b), (c, d))| (b - a).dot(d - c) > 0.)
            && !intersects(p, &q),
        "plate bevel collapses an edge. Reduce bevel, increase corner radii or use plate(...,auto_bevel=true)",
    )?;
    Ok(q)
}

fn bisectors(p: &[Vec2], width: f32) -> Vec<Vec2> {
    let normals: Vec<_> = edges(p)
        .map(|(a, b)| (b.as_dvec2() - a.as_dvec2()).normalize().perp())
        .collect();
    p.iter()
        .enumerate()
        .map(|(i, a)| {
            let sum = normals[(i + p.len() - 1) % p.len()] + normals[i];
            (a.as_dvec2() + sum * (2. * width as f64 / sum.length_squared())).as_vec2()
        })
        .collect()
}

// Join holes to the polygon with visible duplicated diagonals. In increasing
// leftmost-X order a bridge pointing left cannot cross an unprocessed hole.
fn bridge(poly: &mut Vec<usize>, hole: &[usize], s: &Surface) -> Result<()> {
    let point = |i: usize| s.nodes[i].0;
    let a = point(hole[0]);
    let mut candidates: Vec<_> = poly
        .iter()
        .enumerate()
        .filter(|&(_, &v)| point(v).x < a.x)
        .collect();
    candidates.sort_unstable_by_key(|&(i, &v)| ((a - point(v)).length_squared().to_bits(), i));
    for (i, &id) in candidates {
        let b = point(id);
        let before = point(poly[(i + poly.len() - 1) % poly.len()]);
        let after = point(poly[(i + 1) % poly.len()]);
        let left = orient(before, b, a) > 0.;
        let right = orient(b, after, a) > 0.;
        // At repeated vertices, pick the occurrence whose interior wedge
        // contains the bridge. Otherwise ear clipping can close the wrong ring.
        let valid = if orient(before, b, after) >= 0. {
            left && right
        } else {
            left || right
        };
        if valid
            && !edges(poly).any(|(p, q)| p != id && q != id && crosses(a, b, point(p), point(q)))
        {
            poly.splice(i + 1..i + 1, hole.iter().copied().chain([hole[0], id]));
            return Ok(());
        }
    }
    Err("E200 cannot connect plate cut. Increase the clearance between contours".into())
}

fn xz(p: Vec3) -> Vec2 {
    Vec2::new(p.x, p.z)
}

fn cap(
    mesh: &mut Mesh,
    outer: &[usize],
    holes: &[Vec<usize>],
    top: bool,
    chart: u32,
) -> Result<()> {
    projected_cap(mesh, outer, holes, top, chart, xz)
}

fn projected_cap(
    mesh: &mut Mesh,
    outer: &[usize],
    holes: &[Vec<usize>],
    top: bool,
    chart: u32,
    project: impl Fn(Vec3) -> Vec2,
) -> Result<()> {
    let mut s = Surface::default();
    let mut ids = Vec::new();
    let mut append = |ring: &[usize]| {
        let start = ids.len();
        ids.extend_from_slice(ring);
        s.nodes
            .extend(ring.iter().map(|&i| (project(mesh.points[i]), 0.)));
        (start..ids.len()).collect::<Vec<_>>()
    };
    let mut poly = append(outer);
    poly.reverse();
    let mut rings: Vec<_> = holes.iter().map(|h| append(h)).collect();
    let (mut lo, mut hi) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    for &i in &poly {
        lo = lo.min(s.nodes[i].0);
        hi = hi.max(s.nodes[i].0);
    }
    let cmp = |&i: &usize, &j: &usize| s.nodes[i].0.x.total_cmp(&s.nodes[j].0.x);
    for hole in &mut rings {
        let left = (0..hole.len())
            .min_by(|&a, &b| cmp(&hole[a], &hole[b]))
            .unwrap();
        hole.rotate_left(left);
    }
    rings.sort_by(|a, b| cmp(&a[0], &b[0]));
    for hole in rings {
        bridge(&mut poly, &hole, &s)?;
    }
    // Unit diagonal keeps the constrained Delaunay flips, without triggering
    // patch-specific edge subdivision. Work in physical coordinates.
    let span = (hi - lo).length();
    triangulate_planar(&mut s, &poly, Vec2::splat(1. / span), 1e-10 * span as f64)?;
    require(
        s.nodes.len() == ids.len(),
        "unexpected extra points in plate triangulation",
    )?;
    for mut t in s.faces {
        if top {
            t.swap(1, 2);
        }
        let uv = t.map(|i| s.nodes[i].0 - lo);
        mesh.charts.push(chart);
        mesh.wrapped.push(uv.map(|p| p / (hi - lo)));
        mesh.face(t.map(|i| ids[i]), uv);
    }
    Ok(())
}

struct Wall {
    bottom: Vec<Vec2>,
    mouth: Vec<Vec2>,
    floor: f32,
    bevel: f32,
    widths: Vec<f32>,
}

impl Wall {
    fn new(
        shape: &Profile,
        center: Vec2,
        height: f32,
        depth: f32,
        bevel: f32,
        n: usize,
        auto_bevel: bool,
    ) -> Result<Self> {
        let cut = depth != 0.;
        require(
            depth >= 0. && depth <= height,
            "plate cut depth exceeds plate thickness or is negative",
        )?;
        let floor = if cut { height - depth } else { 0. };
        let chamfer = if auto_bevel {
            bevel.abs().min(0.98 * (height - floor))
        } else {
            bevel.abs()
        };
        require(
            chamfer < height - floor,
            "plate bevel must be smaller than wall depth",
        )?;
        let bottom: Vec<_> = contour(shape, n)?.into_iter().map(|p| p + center).collect();
        require(simple(&bottom), "plate contour collapses at this position")?;
        let mouth = if auto_bevel && chamfer > 0. {
            bisectors(&bottom, chamfer.copysign(bevel))
        } else {
            offset(&bottom, bevel)?
        };
        require(
            mouth.iter().all(|v| v.is_finite()),
            "plate bevel has a non-finite corner",
        )?;
        Ok(Self {
            widths: vec![chamfer; bottom.len()],
            bottom,
            mouth,
            floor,
            bevel: bevel.abs(),
        })
    }

    // Split corresponding wall and mouth edges together before triangulating
    // either cap. This preserves the miter and avoids T-junctions at the rim.
    fn balance(&mut self, height: f32, remaining: &mut usize) {
        if self.bevel <= 0.
            || height - self.floor > self.bevel * 12.
            || self.widths.iter().any(|&v| v != self.bevel)
        {
            return;
        }
        let step =
            120. * (height - self.floor - self.bevel).min(self.bevel * std::f32::consts::SQRT_2);
        if step <= 0. {
            return;
        }
        let mut bottom = Vec::new();
        let mut mouth = Vec::new();
        for i in 0..self.bottom.len() {
            let j = (i + 1) % self.bottom.len();
            let length = self.bottom[i]
                .distance(self.bottom[j])
                .max(self.mouth[i].distance(self.mouth[j]));
            let n = ((length / step).ceil() as usize).clamp(1, 64);
            for k in 0..n {
                let t = k as f32 / n as f32;
                bottom.push(self.bottom[i].lerp(self.bottom[j], t));
                mouth.push(self.mouth[i].lerp(self.mouth[j], t));
            }
            if bottom.len() > self.bottom.len() + *remaining {
                return;
            }
        }
        *remaining -= bottom.len() - self.bottom.len();
        self.bottom = bottom;
        self.mouth = mouth;
        self.widths.resize(self.bottom.len(), self.bevel);
    }

    fn emit(&self, mesh: &mut Mesh, height: f32, chart: u32) -> (Vec<usize>, Vec<usize>) {
        let ring = |mesh: &mut Mesh, pts: &[Vec2], y| {
            let start = mesh.points.len();
            mesh.points
                .extend(pts.iter().map(|p| Vec3::new(p.x, y, p.y)));
            (start..mesh.points.len()).collect::<Vec<_>>()
        };
        let bottom = ring(mesh, &self.bottom, self.floor);
        let top = ring(mesh, &self.mouth, height);
        let mut rows = vec![(&bottom, vec![0.; bottom.len()])];
        let width = self.widths.iter().copied().fold(0., f32::max);
        let h = height - self.floor - width;
        let mid;
        if self.bevel > 0. {
            mid = ring(mesh, &self.bottom, height - width);
            for (&id, &local) in mid.iter().zip(&self.widths) {
                mesh.points[id].y = height - local;
            }
            let reduced = self.widths.iter().filter(|&&w| w < self.bevel).count();
            if reduced > 0 {
                let min = self.widths.iter().copied().fold(width, f32::min);
                let name = if chart == 0 {
                    "outline".to_owned()
                } else {
                    format!("cut {}", chart - 1)
                };
                mesh.bevel_adjustments.push(format!(
                    "{name}: reduced bevel on {reduced}/{} corners from {:.4} mm to a minimum of {:.4} mm",
                    self.widths.len(), self.bevel * 1000., min * 1000.
                ));
            }
            rows.push((
                &mid,
                self.widths
                    .iter()
                    .map(|w| height - self.floor - w)
                    .collect(),
            ));
        }
        let total = h + std::f32::consts::SQRT_2 * width;
        // Preserve the local developed wall length as the chamfer tapers.
        let lengths = self
            .widths
            .iter()
            .map(|w| height - self.floor - w + std::f32::consts::SQRT_2 * w)
            .collect();
        rows.push((&top, lengths));
        let mut u = vec![0.];
        for (a, b) in edges(&self.bottom) {
            u.push(u.last().unwrap() + a.distance(b));
        }
        let scale = Vec2::new(*u.last().unwrap(), total);
        for span in rows.windows(2) {
            let ((a, y), (b, z)) = (&span[0], &span[1]);
            for i in 0..a.len() {
                let j = (i + 1) % a.len();
                let ids = [a[i], a[j], b[j], b[i]];
                let uv = [
                    Vec2::new(u[i], y[i]),
                    Vec2::new(u[i + 1], y[j]),
                    Vec2::new(u[i + 1], z[j]),
                    Vec2::new(u[i], z[i]),
                ];
                for mut t in [[0, 1, 2], [0, 2, 3]] {
                    if chart != 0 {
                        t.swap(1, 2);
                    }
                    mesh.charts.push(chart);
                    mesh.wrapped.push(t.map(|k| uv[k] / scale));
                    mesh.face(t.map(|k| ids[k]), t.map(|k| uv[k]));
                }
            }
        }
        (bottom, top)
    }
}

impl Plate {
    fn oriented_cut(&self, center: Vec2, shape: &Profile) -> (Vec2, Profile) {
        let sign = Vec2::new(1., self.plane.v(self.reverse));
        let profile = match shape {
            Profile::Polygon(pts) => Profile::Polygon(pts.iter().map(|p| *p * sign).collect()),
            _ => shape.clone(),
        };
        (center * sign, profile)
    }

    pub(crate) fn audit_cut(&self, index: usize, n: usize) -> Result<(Vec<Vec2>, f32, f32)> {
        let (at, shape, depth, _) = self
            .cuts
            .get(index)
            .ok_or("plate cut index out of bounds")?;
        let (at, shape) = self.oriented_cut(*at, shape);
        Ok((
            contour(&shape, n)?.iter().map(|v| *v + at).collect(),
            self.height,
            *depth,
        ))
    }

    fn active_cuts(&self, lod: usize) -> impl Iterator<Item = &(Vec2, Profile, f32, f32)> {
        self.cuts.iter().chain(
            self.detail_cuts
                .iter()
                .filter(move |_| lod <= self.detail_until_lod),
        )
    }

    pub(crate) fn build(&self, n: usize, lod: usize) -> Result<Mesh> {
        require(
            self.height > 0.
                && self.bevel >= 0.
                && self.cuts.len() + self.detail_cuts.len() <= 64
                && self.detail_until_lod <= 1,
            "plate requires positive height, nonnegative bevel, and at most 64 cuts and detail_until_lod 0 or 1",
        )?;
        let (_, outline) = self.oriented_cut(Vec2::ZERO, &self.outline);
        let mut outer = Wall::new(
            &outline,
            Vec2::ZERO,
            self.height,
            0.,
            -self.bevel,
            n,
            self.auto_bevel,
        )?;
        let mut cuts: Vec<Wall> = Vec::new();
        let mut count = outer.mouth.len();
        for (i, (center, shape, depth, bevel)) in self.active_cuts(lod).enumerate() {
            require(*bevel >= 0., "plate cut bevel must be nonnegative")?;
            let (center, shape) = self.oriented_cut(*center, shape);
            let cut = Wall::new(
                &shape,
                center,
                self.height,
                *depth,
                *bevel,
                n,
                self.auto_bevel,
            )
            .map_err(|msg| format!("E200 plate cut {i}: {}", msg.trim_start_matches("E200 ")))?;
            count += cut.mouth.len();
            require(
                count <= 4096,
                "plate exceeds 4096 contour vertices. Reduce segments or split the plate",
            )?;
            cuts.push(cut);
        }
        if self.auto_bevel {
            bevel::adapt(&mut outer, &mut cuts)?;
        }
        for (i, cut) in cuts.iter().enumerate() {
            let a = &cut.mouth;
            if !inside(a[0], &outer.mouth) || intersects(&outer.mouth, a) {
                return Err(format!(
                    "E200 plate cut {i} reaches the edge. Move it inward or reduce bevel"
                ));
            }
            for (j, prior) in cuts[..i].iter().enumerate() {
                let b = &prior.mouth;
                if inside(a[0], b) || inside(b[0], a) || intersects(a, b) {
                    return Err(format!(
                        "E200 plate cuts {j} and {i} touch or overlap. Separate their rims"
                    ));
                }
            }
        }
        let mut mesh = Mesh::default();
        let mut remaining = 4096usize.saturating_sub(count);
        outer.balance(self.height, &mut remaining);
        for cut in &mut cuts {
            cut.balance(self.height, &mut remaining);
        }
        let (bottom, top) = outer.emit(&mut mesh, self.height, 0);
        let mut holes = Vec::new();
        let mut bores = Vec::new();
        let mut chart = cuts.len() as u32 + 1;
        for (i, cut) in cuts.iter().enumerate() {
            let (base, mouth) = cut.emit(&mut mesh, self.height, i as u32 + 1);
            holes.push(mouth);
            if cut.floor == 0. {
                bores.push(base);
            } else {
                cap(&mut mesh, &base, &[], true, chart)?;
                chart += 1;
            }
        }
        cap(&mut mesh, &top, &holes, true, chart)?;
        cap(&mut mesh, &bottom, &bores, false, chart + 1)?;
        Ok(mesh)
    }
}
