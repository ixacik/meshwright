//! Smooth volumetric CSG and remeshing of closed meshes.
use crate::{Mesh, Result, contact::Node, geometry::require, solve::Instance};
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use serde::Deserialize;

mod envelope;
mod project;
pub use envelope::Envelope;

#[derive(Default, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    #[default]
    Union,
    Subtract,
    Intersect,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Blend {
    pub parts: Vec<String>,
    #[serde(default)]
    pub radius: f32,
    pub resolution: Option<usize>,
    #[serde(default)]
    pub operation: Operation,
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Sdf {
    pub balls: Vec<Vec<f32>>,
    #[serde(default)]
    pub radius: f32,
    pub resolution: Option<usize>,
    #[serde(default)]
    pub operation: Operation,
}

impl Blend {
    pub fn build(&self, inputs: &[&Instance], n: usize, lod: usize) -> Result<Mesh> {
        require(
            (1..=256).contains(&inputs.len()),
            "blend needs 1..256 resolved solids",
        )?;
        let shapes = inputs
            .iter()
            .map(|p| {
                let pts: Vec<_> = p.mesh.points.iter().map(|&v| p.frame.point(v)).collect();
                let mut tris: Vec<_> = p
                    .mesh
                    .triangles
                    .iter()
                    .zip(&p.mesh.normals)
                    .map(|(t, n)| Facet {
                        points: t.map(|i| pts[i]),
                        normals: n.map(|v| p.frame.q * v),
                    })
                    .collect();
                let tree = Node::new(&mut tris, 0, |t| t.points);
                Shape::Solid(tree, tris)
            })
            .collect::<Vec<_>>();
        build(
            &shapes,
            self.operation,
            self.radius,
            self.resolution,
            n,
            lod,
        )
    }
}
impl Sdf {
    pub fn build(&self, n: usize, lod: usize) -> Result<Mesh> {
        require(
            (1..=256).contains(&self.balls.len()),
            "sdf needs 1..256 spheres or capsules",
        )?;
        let mut shapes = Vec::new();
        for row in &self.balls {
            let (a, b, r, r1) = match *row.as_slice() {
                [x, y, z, r] => (Vec3::new(x, y, z), Vec3::new(x, y, z), r, r),
                [x, y, z, u, v, w, r] => (Vec3::new(x, y, z), Vec3::new(u, v, w), r, r),
                [x, y, z, u, v, w, r, r1] => (Vec3::new(x, y, z), Vec3::new(u, v, w), r, r1),
                _ => return Err(
                    "E200 use [x,y,z,r] spheres, [x,y,z,u,v,w,r] capsules or [x,y,z,u,v,w,r0,r1] tapers".into()
                ),
            };
            require(
                a.is_finite()
                    && b.is_finite()
                    && a.distance(b).is_finite()
                    && r.is_finite()
                    && r > 0.
                    && r1.is_finite()
                    && r1 > 0.,
                "sdf requires finite coordinates and positive radii",
            )?;
            shapes.push(Shape::taper(a, b, r, r1));
        }
        build(
            &shapes,
            self.operation,
            self.radius,
            self.resolution,
            n,
            lod,
        )
    }
}

struct Facet {
    points: [Vec3; 3],
    normals: [Vec3; 3],
}

enum Shape {
    Capsule(Vec3, Vec3, f32),
    Taper(envelope::Taper),
    Solid(Node, Vec<Facet>),
}

impl Shape {
    fn bounds(&self) -> (Vec3, Vec3) {
        match self {
            Self::Taper(t) => t.bounds(),
            Self::Capsule(a, b, r) => (a.min(*b) - *r, a.max(*b) + *r),
            Self::Solid(tree, _) => (tree.lo, tree.hi),
        }
    }
}

impl Node {
    // One +X line per (y,z). The half-open projected edge convention counts
    // a ray hitting a shared edge once, even on a triangulated planar cap.
    fn crossings(&self, ts: &[Facet], p: Vec3, hits: &mut Vec<f32>) {
        if p.y < self.lo.y || p.y >= self.hi.y || p.z < self.lo.z || p.z >= self.hi.z {
            return;
        }
        if let Some(children) = &self.split {
            children[0].crossings(ts, p, hits);
            children[1].crossings(ts, p, hits);
            return;
        }
        for tri in &ts[self.range.clone()] {
            let [a, b, c] = tri.points.map(|v| v.as_dvec3() - p.as_dvec3());
            let mut v = [a, b, c];
            let normal = (b - a).cross(c - a);
            if normal.x == 0. {
                continue;
            }
            if normal.x < 0. {
                v.swap(1, 2);
            }
            let inside = (0..3).all(|i| {
                let (s, t) = (v[i], v[(i + 1) % 3]);
                let d = s.y * t.z - s.z * t.y;
                d > 0. || (d == 0. && (s.z > t.z || (s.z == t.z && s.y < t.y)))
            });
            if inside {
                hits.push((normal.dot(a) / normal.x + p.x as f64) as f32);
            }
        }
    }
}

impl Operation {
    fn join(self, a: f32, b: f32, k: f32) -> f32 {
        let min = |x: f32, y: f32| {
            let h = (k - (x - y).abs()).max(0.);
            x.min(y) - if h > 0. { 0.25 * h * (h / k) } else { 0. }
        };
        match self {
            Self::Union => min(a, b),
            Self::Subtract => -min(-a, b),
            Self::Intersect => -min(-a, -b),
        }
    }
}

struct Grid {
    dims: [usize; 3],
    origin: Vec3,
    pitch: f32,
}

fn build(
    shapes: &[Shape],
    op: Operation,
    k: f32,
    resolution: Option<usize>,
    n: usize,
    lod: usize,
) -> Result<Mesh> {
    require(
        k.is_finite() && k >= 0.,
        "blend radius must be finite and nonnegative",
    )?;
    require(lod <= 2, "use LOD 0..2")?;
    let res = match resolution {
        Some(r) => {
            require((24..=256).contains(&r), "volume resolution must be 24..256")?;
            [r, r * 3 / 4, r / 2][lod].max(24)
        }
        None => (2 * n).clamp(40, 160),
    };
    let (lo, hi) = shapes
        .iter()
        .map(Shape::bounds)
        .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), (a, b)| {
            (l.min(a), h.max(b))
        });
    let pad = if shapes.len() > 1 && matches!(op, Operation::Union) {
        k
    } else {
        0.
    };
    let size = hi - lo + 2. * pad;
    let pitch = size.max_element() / res as f32;
    require(
        pitch > 0.
            && pitch.is_finite()
            && pitch > lo.abs().max(hi.abs()).max_element() * 4. * f32::EPSILON,
        "SDF bounds too small or distant. Build closer to the origin",
    )?;
    let dims = (size / pitch).ceil().to_array().map(|d| d as usize + 5);
    let [nx, ny, nz] = dims;
    let origin =
        (lo + hi) * 0.5 - (Vec3::new(nx as f32, ny as f32, nz as f32) - 1.) * (pitch * 0.5);
    let grid = Grid {
        origin,
        dims,
        pitch,
    };
    let cap = 2. * pitch + k;
    let mut field = vec![cap; nx * ny * nz];
    // Truncation leaves an exact band of width k around every possible
    // zero crossing. Values far from all surfaces only need a reliable sign.
    field
        .par_chunks_mut(nx)
        .enumerate()
        .for_each_init(Vec::new, |hits, (idx, row)| {
            let p = origin + Vec3::new(0., (idx % ny) as f32, (idx / ny) as f32) * pitch;
            for (s, shape) in shapes.iter().enumerate() {
                let (min, max) = shape.bounds();
                let lo = min - cap;
                let hi = max + cap;
                let outside = p.y < lo.y || p.y > hi.y || p.z < lo.z || p.z > hi.z;
                let start = if outside {
                    nx
                } else {
                    (((lo.x - origin.x) / pitch).floor() as usize).min(nx)
                };
                let end = if outside {
                    nx
                } else {
                    (((hi.x - origin.x) / pitch).ceil() as usize).min(nx)
                };
                if matches!(op, Operation::Intersect) && s != 0 {
                    row[..start].fill(cap);
                    row[end..].fill(cap);
                }
                if start >= end {
                    continue;
                }
                hits.clear();
                if let Shape::Solid(node, tris) = shape {
                    node.crossings(tris, p, hits);
                    hits.sort_unstable_by(|a, b| a.total_cmp(b));
                }
                let mut cursor = 0;
                for (i, val) in row.iter_mut().enumerate().take(end).skip(start) {
                    let v = p.with_x(p.x + i as f32 * pitch);
                    let d = match *shape {
                        Shape::Taper(t) => t.sample(v).0,
                        Shape::Capsule(a, b, r) => {
                            let u = b - a;
                            let t = ((v - a).dot(u) / u.length_squared().max(f32::MIN_POSITIVE))
                                .clamp(0., 1.);
                            (v - a - u * t).length() - r
                        }
                        Shape::Solid(ref node, ref tris) => {
                            while cursor < hits.len() && hits[cursor] <= v.x {
                                cursor += 1;
                            }
                            let d = node.nearest2(tris, v, cap * cap, |t| t.points).sqrt();
                            if cursor % 2 == 1 { -d } else { d }
                        }
                    };
                    *val = if s == 0 { d } else { op.join(*val, d, k) };
                }
            }
            // Touching boxes can put an entire layer of samples exactly on
            // their common boundary. A closed union includes that layer.
            // Treat round-off at a planar face consistently across the row.
            if matches!(op, Operation::Union) {
                for v in row.iter_mut() {
                    if v.abs() < 0.00005 * pitch {
                        *v = -0.00005 * pitch;
                    }
                }
            }
        });
    let mut mesh = grid.extract(&field)?;
    project::refine(&mut mesh, shapes, op, k, pitch);
    map_surface(&mut mesh);
    Ok(mesh)
}

// A cube can contain several disconnected contour loops. Trace those loops
// once for each sign mask. At a saddle, keep the negative corners separate.
// The same rule on both sides of a face makes adjacent cells agree.
struct Template {
    loops: Vec<Vec<(usize, usize)>>,
    labels: [usize; 12],
}

fn edge(axis: usize, base: usize) -> usize {
    let u = (axis + 1) % 3;
    let v = (axis + 2) % 3;
    axis * 4 + ((base >> u) & 1) + 2 * ((base >> v) & 1)
}

impl Template {
    fn new(mask: usize) -> Self {
        let inside = |i: usize| mask & (1 << i) != 0;
        let mut labels: [usize; 12] = std::array::from_fn(|i| i);
        let mut join = |a: usize, b: usize| {
            let (src, dst) = (labels[a], labels[b]);
            for l in &mut labels {
                if *l == src {
                    *l = dst;
                }
            }
        };
        for axis in 0..3 {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            for k in [0, 1 << axis] {
                let corners = [k, k + (1 << u), k + (1 << u) + (1 << v), k + (1 << v)];
                let edges = [
                    edge(u, k),
                    edge(v, corners[1]),
                    edge(u, corners[3]),
                    edge(v, k),
                ];
                let crossings = (0..4)
                    .filter(|&j| inside(corners[j]) != inside(corners[(j + 1) % 4]))
                    .collect::<Vec<_>>();
                match *crossings.as_slice() {
                    [a, b] => join(edges[a], edges[b]),
                    [_, _, _, _] => {
                        for j in 0..4 {
                            if inside(corners[j]) {
                                join(edges[j], edges[(j + 3) % 4]);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        let mut loops: Vec<Vec<(usize, usize)>> = Vec::new();
        let mut compact = [usize::MAX; 12];
        for axis in 0..3 {
            for i in 0..8 {
                let j = i | (1 << axis);
                if inside(i) == inside(j) {
                    continue;
                }
                let id = edge(axis, i);
                let label = &mut compact[labels[id]];
                if *label == usize::MAX {
                    *label = loops.len();
                    loops.push(Vec::new());
                }
                labels[id] = *label;
                loops[*label].push((i, j));
            }
        }
        Self { loops, labels }
    }
}

fn fraction(a: f32, b: f32) -> f32 {
    // Clamp only the last 2% of a voxel to avoid coincident vertices
    // when an input surface passes exactly through a lattice sample.
    (a / (a - b)).clamp(0.02, 0.98)
}

impl Grid {
    fn extract(&self, d: &[f32]) -> Result<Mesh> {
        self.extract_on_axes(d, None)
    }

    fn extract_on_axes(&self, d: &[f32], axes: Option<&[Vec<f32>; 3]>) -> Result<Mesh> {
        let [nx, ny, nz] = self.dims;
        let stride = [1, nx, nx * ny];
        let corner: [Vec3; 8] = std::array::from_fn(|i| {
            Vec3::new((i & 1) as f32, ((i >> 1) & 1) as f32, (i >> 2) as f32)
        });
        let offset = corner.map(|v| v.x as usize + nx * (v.y as usize + ny * v.z as usize));
        let templates: Vec<_> = (0..256).map(Template::new).collect();
        let mut cells = vec![0u32; d.len()];
        let mut active = Vec::new();
        let mut mesh = Mesh::default();
        for z in 0..nz - 1 {
            for y in 0..ny - 1 {
                for x in 0..nx - 1 {
                    let i = x + nx * (y + ny * z);
                    let mut mask = 0;
                    for (bit, &s) in offset.iter().enumerate() {
                        mask |= usize::from(d[i + s] < 0.) << bit;
                    }
                    if mask == 0 || mask == 255 {
                        continue;
                    }
                    require(
                        x > 0 && y > 0 && z > 0 && x + 2 < nx && y + 2 < ny && z + 2 < nz,
                        "SDF reaches volume boundary. Check input solids",
                    )?;
                    let p = self.origin + Vec3::new(x as f32, y as f32, z as f32) * self.pitch;
                    cells[i] = ((mesh.points.len() << 8) | mask) as u32;
                    active.push(i);
                    for ring in &templates[mask].loops {
                        let mut q = Vec3::ZERO;
                        for &(a, b) in ring {
                            q += corner[a]
                                .lerp(corner[b], fraction(d[i + offset[a]], d[i + offset[b]]));
                        }
                        mesh.points.push(p + q * (self.pitch / ring.len() as f32));
                    }
                    require(
                        mesh.points.len() <= 1_400_000,
                        "too many SDF vertices. Reduce resolution",
                    )?;
                }
            }
        }
        require(
            !active.is_empty(),
            "empty SDF result. Check overlaps, thicken features or raise resolution",
        )?;
        let mut saddles = std::collections::HashMap::new();
        for i in active {
            for axis in 0..3 {
                let a = stride[axis];
                if (d[i] < 0.) == (d[i + a] < 0.) {
                    continue;
                }
                let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                let (su, sv) = (stride[u], stride[v]);
                let mut ids = [0; 8];
                let mut count = 0;
                for (j, cell) in [i, i - su, i - su - sv, i - sv].into_iter().enumerate() {
                    let code = cells[cell] as usize;
                    ids[count] =
                        (code >> 8) + templates[code & 255].labels[axis * 4 + [0, 1, 3, 2][j]];
                    count += 1;
                    // A checkerboard face has *two* dual connections. Insert
                    // a distinct vertex per branch so these edges cannot alias.
                    let other = [i + sv, i - su, i - sv, i + su][j];
                    if (d[i] < 0.) != (d[other] < 0.) && (d[i + a] < 0.) != (d[other + a] < 0.) {
                        let negative = if d[i] < 0. { 0 } else { a };
                        let origin = i + negative;
                        let key = (i.min(other), [u, v, u, v][j], origin);
                        ids[count] = *saddles.entry(key).or_insert_with(|| {
                            let p = self.origin
                                + Vec3::new(
                                    (origin % nx) as f32,
                                    (origin / nx % ny) as f32,
                                    (origin / (nx * ny)) as f32,
                                ) * self.pitch;
                            let first = Vec3::AXES[axis]
                                * fraction(d[origin], d[i + a - negative])
                                * if negative == 0 { 1. } else { -1. };
                            let second = Vec3::AXES[[v, u, v, u][j]]
                                * fraction(d[origin], d[other + negative])
                                * if other > i { 1. } else { -1. };
                            mesh.points.push(p + (first + second) * (0.5 * self.pitch));
                            mesh.points.len() - 1
                        });
                        count += 1;
                    }
                }
                let ids = &mut ids[..count];
                if d[i] >= 0. {
                    ids.reverse();
                }
                if count == 4 {
                    let distance = |x: usize, y: usize| {
                        mesh.points[ids[x]].distance_squared(mesh.points[ids[y]])
                    };
                    if distance(0, 2) > distance(1, 3) {
                        ids.rotate_left(1);
                    }
                    mesh.triangles
                        .extend([[ids[0], ids[1], ids[2]], [ids[0], ids[2], ids[3]]]);
                } else {
                    let center = mesh.points.len();
                    mesh.points
                        .push(ids.iter().map(|&id| mesh.points[id]).sum::<Vec3>() / count as f32);
                    for j in 0..count {
                        mesh.triangles.push([center, ids[j], ids[(j + 1) % count]]);
                    }
                }
            }
        }
        if let Some(axes) = axes {
            // Contour topology is built in lattice space. Convert to physical
            // distances before fairing to avoid seams at a change of density.
            for p in &mut mesh.points {
                for (i, axis) in axes.iter().enumerate() {
                    let j = (p[i] as usize).min(axis.len() - 2);
                    p[i] = axis[j] + (axis[j + 1] - axis[j]) * (p[i] - j as f32);
                }
            }
        }
        finish_surface(&mut mesh);
        Ok(mesh)
    }
}

pub(crate) fn extract_field(axes: &[Vec<f32>; 3], samples: &[f32]) -> Result<Mesh> {
    let grid = Grid {
        dims: axes.each_ref().map(Vec::len),
        origin: Vec3::ZERO,
        pitch: 1.,
    };
    grid.extract_on_axes(samples, Some(axes))
}

pub(crate) use project::apply_targets;

fn finish_surface(mesh: &mut Mesh) {
    // A Taubin pass attenuates sampling ripples without bulk shrinkage.
    let mut sums = vec![(Vec3::ZERO, 0u32); mesh.points.len()];
    for factor in [0.45, -0.47] {
        sums.fill((Vec3::ZERO, 0));
        for &[a, b, c] in &mesh.triangles {
            for (i, j) in [(a, b), (b, c), (c, a)] {
                sums[i].0 += mesh.points[j] - mesh.points[i];
                sums[i].1 += 1;
            }
        }
        for (i, p) in mesh.points.iter_mut().enumerate() {
            *p += sums[i].0 * (factor / sums[i].1 as f32);
        }
    }
}

pub(crate) fn map_surface(mesh: &mut Mesh) {
    // Natural UVs use a dominant-axis projection in metres. A closed
    // implicit surface has no authoring seam: allocate a distinct texel
    // region per triangle for the optional non-overlapping chart.
    let side = (mesh.triangles.len() as f32).sqrt().ceil() as usize;
    for (i, t) in mesh.triangles.iter().enumerate() {
        let [a, b, c] = t.map(|j| mesh.points[j]);
        let n = (b - a).cross(c - a).abs();
        let axis = if n.x > n.y.max(n.z) {
            0
        } else if n.y > n.z {
            1
        } else {
            2
        };
        mesh.uv.push(t.map(|j| {
            let p = mesh.points[j];
            Vec2::new(p[(axis + 1) % 3], p[(axis + 2) % 3])
        }));
        let cell = Vec2::new((i % side) as f32, (i / side) as f32);
        mesh.charts.push(0);
        mesh.wrapped
            .push([Vec2::ZERO, Vec2::X, Vec2::Y].map(|p| (cell + 0.07 + 0.86 * p) / side as f32));
    }
}

/// Low pass for the normals on an implicit surface reconstructed at finite
/// spacing. Exclude creases at unresolved thin walls from the filter kernel.
pub fn fair_normals(mesh: &mut Mesh) {
    fair_join_normals(mesh, false);
}

pub(crate) fn fair_join_normals(mesh: &mut Mesh, smooth_join: bool) {
    let mut normals = vec![Vec3::ZERO; mesh.points.len()];
    for (tri, ns) in mesh.triangles.iter().zip(&mesh.normals) {
        for (&idx, &n) in tri.iter().zip(ns) {
            normals[idx] += n;
        }
    }
    for n in &mut normals {
        *n = n.normalize_or_zero();
    }
    // Estimate how well the grid resolves the local bend. Trust the
    // generating normal on well-sampled surfaces. Across a fillet narrower
    // than a couple of cells its swings would alias with the grid.
    let mut turns = vec![0.0f32; mesh.points.len()];
    let geometric = normals.clone();
    for &tri in &mesh.triangles {
        let [a, b, c] = tri.map(|i| mesh.points[i]);
        let face = (b - a).cross(c - a).normalize_or_zero();
        for i in tri {
            turns[i] = turns[i].max(face.distance_squared(normals[i]));
        }
    }
    let mut sums = vec![Vec3::ZERO; mesh.points.len()];
    for _ in 0..2 {
        sums.fill(Vec3::ZERO);
        for &[a, b, c] in &mesh.triangles {
            for (i, j) in [(a, b), (b, c), (c, a)] {
                let t = ((normals[i].dot(normals[j]) - 0.5) * 2.).clamp(0., 1.);
                sums[i] += normals[i] + normals[j] * t;
            }
        }
        for (n, &s) in normals.iter_mut().zip(&sums) {
            *n = s.try_normalize().unwrap_or(*n);
        }
    }
    for (i, filtered) in normals.iter_mut().enumerate() {
        let Some(&target) = mesh.implicit_normals.get(i) else {
            continue;
        };
        let smooth = |t: f32| {
            let u = t.clamp(0., 1.);
            u * u * (3. - 2. * u)
        };
        let turn = turns[i].sqrt();
        let delta = geometric[i].distance(target);
        // A sparse cap can inherit roll-over normals from a distant
        // bevel. On planes the face normal is exact. Use interpolated
        // normals for resolved curvature where both estimates agree.
        let source = geometric[i].lerp(
            target,
            smooth(turn / 0.035) * (1. - smooth((delta - 0.012) / 0.022)),
        );
        let confidence =
            (1. - smooth((turn - 0.08) / 0.18)) * (1. - smooth((delta - 0.075) / 0.16));
        *filtered = filtered.lerp(source, confidence).normalize_or_zero();
    }
    mesh.implicit_normals = Vec::new();
    // At a tight smooth join the 60 degree guard can reject just *one*
    // corner, leaving a seam through an otherwise welded fan. Seek a common
    // normal inside the incident front hemispheres. Never flatten a fold
    // whose faces admit no such normal, or an intentional zero-radius crease.
    let mut shared = vec![false; normals.len()];
    if smooth_join {
        for (tri, ns) in mesh.triangles.iter().zip(&mesh.normals) {
            for (&i, n) in tri.iter().zip(ns) {
                shared[i] |= n.dot(normals[i]) <= 0.5;
            }
        }
    }
    if shared.iter().any(|&v| v) {
        let mut fans = std::collections::BTreeMap::<usize, Vec<Vec3>>::new();
        for &tri in &mesh.triangles {
            if !tri.iter().any(|&i| shared[i]) {
                continue;
            }
            let [a, b, c] = tri.map(|i| mesh.points[i]);
            let face = (b - a).cross(c - a).normalize_or_zero();
            for i in tri {
                if shared[i] {
                    fans.entry(i).or_default().push(face);
                }
            }
        }
        for (i, fan) in fans {
            if let Some(n) = shared_normal(normals[i], &fan) {
                normals[i] = n;
            } else {
                shared[i] = false;
            }
        }
    }
    for (tri, ns) in mesh.triangles.iter().zip(&mut mesh.normals) {
        for (&i, n) in tri.iter().zip(ns) {
            if shared[i] || n.dot(normals[i]) > 0.5 {
                *n = normals[i];
            }
        }
    }
}

// Alternating projections onto offset half-spaces. A small positive
// margin avoids a grazing or back-facing shading normal at any corner.
fn shared_normal(seed: Vec3, faces: &[Vec3]) -> Option<Vec3> {
    let mut n = seed;
    for _ in 0..12 {
        for &face in faces {
            n += face * (0.12 - n.dot(face)).max(0.);
        }
        let candidate = n.try_normalize()?;
        if faces.iter().all(|face| candidate.dot(*face) > 0.05) {
            return Some(candidate);
        }
    }
    None
}

#[test]
fn every_sign_mask_has_a_closed_surface_including_saddles() {
    let grid = Grid {
        dims: [6; 3],
        origin: Vec3::ZERO,
        pitch: 1.,
    };
    for mask in 1..256 {
        let mut d = vec![1.; 216];
        for i in 0..8 {
            if mask & (1 << i) != 0 {
                d[86 + (i & 1) + 6 * ((i >> 1) & 1) + 36 * (i >> 2)] = -1.;
            }
        }
        let mut m = grid.extract(&d).unwrap();
        m.finish(120.)
            .unwrap_or_else(|e| panic!("mask {mask:08b}: {e}"));
    }
}

#[cfg(test)]
mod tests;
