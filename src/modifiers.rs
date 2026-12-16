//! Operations on the welded mesh, before lightmap packing and normal splitting.
use crate::{Frame, Instance, Mesh, Result, Scene, contact::Node, geometry::require};
use glam::{Quat, Vec2, Vec3};
use serde::Deserialize;
use std::collections::BTreeMap;
mod follow;
pub use follow::Follow;
mod dish;

mod sculpt;
pub(crate) use sculpt::Stroke;

#[derive(Deserialize, serde::Serialize, Clone, PartialEq)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Modifier {
    Subdivide {
        levels: Option<usize>,
        crease: Option<f32>,
    },
    Refine {
        levels: Option<usize>,
    },
    Sculpt {
        center: Vec3,
        radius: BrushRadius,
        delta: Vec3,
        hardness: Option<f32>,
        samples: Option<u8>,
    },
    Dish(dish::Dish),
    Bend(Warp),
    Twist(Warp),
    Taper(Warp),
    Flare(Warp),
    Conform {
        target: String,
        offset: Option<f32>,
        direction: Option<Vec3>,
        strength: Option<f32>,
    },
}

#[derive(Deserialize, serde::Serialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Warp {
    angle: Option<f32>,
    amount: Option<f32>,
    axis: Option<String>,
    region: Option<[f32; 2]>,
    falloff: Option<f32>,
    pivot: Option<String>,
}

#[derive(Deserialize, serde::Serialize, Clone, PartialEq)]
#[serde(untagged)]
pub enum BrushRadius {
    Uniform(f32),
    Axes(Vec3),
}

#[derive(Default)]
struct Edge {
    index: usize,
    opposite: Vec<usize>,
    normals: Vec<Vec3>,
}
fn key(i: usize, j: usize) -> (usize, usize) {
    (i.min(j), i.max(j))
}

// Loop's even and odd stencils. A crease chain uses the cubic B-spline
// boundary stencil. Three or more incident sharp edges pin a corner.
fn subdivide(m: &Mesh, smooth: bool, crease: f32) -> Result<Mesh> {
    require(
        m.triangles.len() <= 150_000,
        "subdivision exceeds 600000 triangles. Lower levels or segments",
    )?;
    let mut edges = BTreeMap::<_, Edge>::new();
    for t in &m.triangles {
        let [a, b, c] = t.map(|i| m.points[i]);
        let normal = (b - a).cross(c - a).normalize_or_zero();
        for j in 0..3 {
            let e = edges.entry(key(t[j], t[(j + 1) % 3])).or_default();
            e.opposite.push(t[(j + 2) % 3]);
            e.normals.push(normal);
        }
    }
    let mut neighbors = vec![Vec::<usize>::new(); m.points.len()];
    let mut sharp = neighbors.clone();
    let mut out = Mesh {
        grid_size: m.grid_size,
        bevel_adjustments: m.bevel_adjustments.clone(),
        points: m.points.clone(),
        ..Mesh::default()
    };
    let cos = crease.to_radians().cos();
    for (&(a, b), e) in &mut edges {
        require(
            e.opposite.len() == 2,
            "subdivision needs a closed two-manifold mesh",
        )?;
        let hard = !smooth || e.normals[0].dot(e.normals[1]) < cos;
        for (u, v) in [(a, b), (b, a)] {
            neighbors[u].push(v);
            if hard {
                sharp[u].push(v);
            }
        }
        let sum = m.points[a] + m.points[b];
        let q = if hard {
            sum * 0.5
        } else {
            sum * 0.375 + (m.points[e.opposite[0]] + m.points[e.opposite[1]]) * 0.125
        };
        e.index = out.points.len();
        out.points.push(q);
    }
    if smooth {
        for (i, n) in neighbors.iter().enumerate() {
            let p = m.points[i];
            out.points[i] = match sharp[i].as_slice() {
                [a, b] => p * 0.75 + (m.points[*a] + m.points[*b]) * 0.125,
                [] | [_] if !n.is_empty() => {
                    let k = n.len() as f32;
                    let beta =
                        (0.625 - (0.375 + 0.25 * (std::f32::consts::TAU / k).cos()).powi(2)) / k;
                    p + n.iter().map(|&j| m.points[j] - p).sum::<Vec3>() * beta
                }
                _ => p,
            }
        }
    }
    for (i, &[a, b, c]) in m.triangles.iter().enumerate() {
        let ids = [
            a,
            b,
            c,
            edges[&key(a, b)].index,
            edges[&key(b, c)].index,
            edges[&key(c, a)].index,
        ];
        let uv = |[a, b, c]: [Vec2; 3]| [a, b, c, (a + b) * 0.5, (b + c) * 0.5, (c + a) * 0.5];
        let src = uv(m.uv[i]);
        let wrap = uv(m.wrapped[i]);
        for t in [[0, 3, 5], [3, 1, 4], [5, 4, 2], [3, 4, 5]] {
            out.charts.push(m.charts[i]);
            out.wrapped.push(t.map(|j| wrap[j]));
            out.face(t.map(|j| ids[j]), t.map(|j| src[j]));
        }
    }
    Ok(out)
}

fn warp(m: &mut Mesh, path: &mut [Vec3], op: &Modifier, w: &Warp) -> Result<serde_json::Value> {
    let centered = match (op, w.pivot.as_deref()) {
        (_, None) | (Modifier::Bend(_), Some("start")) => false,
        (Modifier::Bend(_), Some("center")) => true,
        _ => return Err("E200 pivot only applies to bend, use start or center".into()),
    };
    let (a, b) = match w.axis.as_deref().unwrap_or("y") {
        "x" => (Vec3::X, Vec3::Y),
        "y" => (Vec3::Y, Vec3::X),
        "z" => (Vec3::Z, Vec3::X),
        _ => return Err("E200 use local axis x, y or z".into()),
    };
    let [lo, hi] = m.bounds();
    let [start, end] = w.region.unwrap_or([0., 1.]);
    let falloff = w.falloff.unwrap_or(if matches!(op, Modifier::Flare(_)) {
        1.
    } else {
        0.
    });
    require(
        start >= 0. && start < end && end <= 1. && (0.0..=1.).contains(&falloff),
        "use an increasing region and falloff in 0..1",
    )?;
    let len = a.dot(hi - lo) * (end - start);
    let pivot = (hi + lo) * 0.5 + a * (a.dot(hi - lo) * (start - 0.5));
    let ramp = |t: f32| t + falloff * (t * t * (3. - 2. * t) - t);
    let angle = w.angle.unwrap_or(0.).to_radians();
    let amount = w.amount.unwrap_or(0.);
    require(
        len > 0.
            && match op {
                Modifier::Flare(_) | Modifier::Taper(_) => {
                    w.amount.is_some()
                        && w.angle.is_none()
                        && amount >= 0.
                        && (amount < 1. || matches!(op, Modifier::Flare(_)))
                }
                _ => w.angle.is_some() && w.amount.is_none() && angle.is_finite(),
            },
        "bend/twist need angle, taper needs amount in [0,1), flare needs nonnegative amount",
    )?;
    let mut arc = Vec::new();
    let orient = |t: f32| Quat::from_axis_angle(a.cross(b), angle * ramp(t));
    if matches!(op, Modifier::Bend(_)) {
        require(
            angle.abs() * (1. + 0.5 * falloff) * b.dot(hi - lo) * 0.5 < len,
            "bend folds the inner edge. Increase the region or reduce the angle",
        )?;
        // Integrate unit tangent instead of interpolating positions, so the
        // neutral axis keeps its length even for a varying curvature profile.
        arc.push(Vec3::ZERO);
        for i in 0..256 {
            arc.push(arc[i] + orient((i as f32 + 0.5) / 256.) * a * (len / 256.));
        }
    }
    let mut peak = Vec3::ZERO;
    let mut origin = Vec3::ZERO;
    let vertices = m.points.len();
    for (i, p) in m.points.iter_mut().chain(path).enumerate() {
        let before = *p;
        let q = *p - pivot;
        let d = q.dot(a);
        if d <= 0. && !centered {
            continue;
        }
        let t = (d / len).clamp(0., 1.);
        let r = ramp(t);
        let side = q - a * d;
        *p = pivot
            + match op {
                Modifier::Twist(_) => Quat::from_axis_angle(a, r * angle) * q,
                Modifier::Bend(_) => {
                    let k = (t * 256.) as usize;
                    let bent = arc[k] + orient(t) * (side + a * (d - len * k as f32 / 256.));
                    if centered {
                        // Keep the neutral point and tangent of the middle of
                        // the interval fixed. Both outer arms move rigidly.
                        a * (len * 0.5) + orient(0.5).conjugate() * (bent - arc[128])
                    } else {
                        bent
                    }
                }
                Modifier::Flare(_) => q + side * (amount * r),
                _ => q - side * (amount * r),
            };
        if i < vertices && p.distance_squared(before) > peak.length_squared() {
            peak = *p - before;
            origin = before;
        }
    }
    Ok(
        serde_json::json!({"interval_m":[a.dot(pivot),a.dot(pivot)+len],"axis":w.axis.as_deref().unwrap_or("y"),
        "max_displacement_mm":peak.length()*1000.,"delta_mm":peak*1000.,"from_mm":origin*1000.}),
    )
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
fn conform(
    m: &mut Mesh,
    path: &mut [Vec3],
    frame: Frame,
    target: &Instance,
    dir: Vec3,
    offset: f32,
    strength: f32,
) -> Result<()> {
    let z = dir
        .try_normalize()
        .ok_or("E200 conform direction must be nonzero")?;
    require(
        (0.0..=1.).contains(&strength),
        "conform strength must be in 0..1",
    )?;
    let x = z.any_orthonormal_vector();
    let y = z.cross(x);
    let basis = |p: Vec3| Vec3::new(p.dot(x), p.dot(y), p.dot(z));
    let mut tris = target
        .mesh
        .triangles
        .iter()
        .map(|t| t.map(|k| basis(target.frame.point(target.mesh.points[k]))))
        .collect::<Vec<_>>();
    let tree = Node::new(&mut tris, 0, |t| *t);
    let base = m
        .points
        .iter()
        .map(|&p| frame.point(p).dot(z))
        .fold(f32::INFINITY, f32::min);
    for p in m.points.iter_mut().chain(path) {
        let mut height = f32::NEG_INFINITY;
        project(&tree, &tris, basis(frame.point(*p)), &mut height);
        require(
            height.is_finite(),
            "conform misses target surface. Check direction and footprint",
        )?;
        *p += frame.q.conjugate() * z * ((height + offset - base) * strength);
    }
    Ok(())
}

pub(crate) fn apply(
    ops: &[Modifier],
    m: &mut Mesh,
    path: &mut [Vec3],
    frame: Frame,
    scene: &Scene,
    lod: usize,
    crease: &mut f32,
) -> Result<()> {
    require(ops.len() <= 32, "at most 32 mesh modifiers per part")?;
    // The implicit gradient belongs to the original, undeformed surface.
    if !ops.is_empty() {
        m.implicit_normals.clear();
    }
    let mut strokes = Vec::new();
    let mut deformation = Vec::new();
    for (index, op) in ops.iter().enumerate() {
        match op {
            Modifier::Subdivide { levels, .. } | Modifier::Refine { levels } => {
                let levels = levels.unwrap_or(1);
                require((1..=6).contains(&levels), "use 1..6 subdivision levels")?;
                let smooth = matches!(op, Modifier::Subdivide { .. });
                let threshold = if let Modifier::Subdivide { crease, .. } = op {
                    crease.unwrap_or(180.)
                } else {
                    0.
                };
                require(
                    (0.0..=180.).contains(&threshold),
                    "crease must be in 0..180 degrees",
                )?;
                let steps = levels.saturating_sub(lod).max(1);
                for _ in 0..steps {
                    *m = subdivide(m, smooth, threshold)?;
                }
                if smooth {
                    *crease = threshold.clamp(0.5, 120.);
                }
            }
            Modifier::Dish(d) => {
                let mut measure = d.apply(m, path, lod)?;
                measure["modifier_index"] = serde_json::json!(index);
                deformation.push(measure);
            }
            Modifier::Sculpt {
                center,
                radius,
                delta,
                hardness,
                samples,
            } => {
                let brush = sculpt::Brush {
                    center: *center,
                    radii: match *radius {
                        BrushRadius::Uniform(value) => Vec3::splat(value),
                        BrushRadius::Axes(r) => r,
                    },
                    delta: *delta,
                    hardness: hardness.unwrap_or(0.),
                    samples: *samples,
                };
                strokes.push(brush.apply(m, path, index + 1 == ops.len())?);
            }
            Modifier::Bend(w) | Modifier::Twist(w) | Modifier::Taper(w) | Modifier::Flare(w) => {
                let mut measure = warp(m, path, op, w)?;
                measure["modifier_index"] = serde_json::json!(index);
                deformation.push(measure);
            }
            Modifier::Conform {
                target,
                offset,
                direction,
                strength,
            } => conform(
                m,
                path,
                frame,
                &scene.parts[target],
                direction.unwrap_or(Vec3::Y),
                offset.unwrap_or(0.),
                strength.unwrap_or(1.),
            )?,
        }
    }
    m.sculpts = strokes;
    m.deformation = deformation;
    Ok(())
}
