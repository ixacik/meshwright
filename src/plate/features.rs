use super::*;
use crate::{
    Frame, Instance, Scene,
    spec::{Form, Part, Uv},
};
use glam::Quat;
use serde_json::json;
use std::{collections::BTreeMap, sync::Arc};

fn top() -> String {
    "top".into()
}

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Pocket {
    pub name: String,
    #[serde(default = "top")]
    pub face: String,
    #[serde(default)]
    pub at: Vec2,
    pub(crate) outline: Profile,
    #[serde(default)]
    pub depth: f32,
    #[serde(default)]
    pub bevel: f32,
    #[serde(default)]
    pub gap: f32,
    pub cover: Option<String>,
    pub liner: Option<String>,
    #[serde(default)]
    pub clearance: f32,
    pub lining: Option<f32>,
    pub thickness: Option<f32>,
}
#[derive(Deserialize, Clone, PartialEq, Default)]
#[serde(deny_unknown_fields, default)]
pub struct EdgeFillet {
    pub plan: Option<f32>,
    pub top: f32,
    pub bottom: f32,
}
impl Pocket {
    fn liner_width(&self) -> f32 {
        self.lining
            .unwrap_or(if self.liner.is_some() { 0.00005 } else { 0. })
    }
    pub(crate) fn contour(&self, n: usize) -> Result<Vec<Vec2>> {
        Ok(offset(&contour(&self.outline, n)?, -self.liner_width())?
            .iter()
            .map(|p| *p + self.at)
            .collect())
    }
    pub(crate) fn audit_frame(&self, host: &Instance) -> Frame {
        host.anchor(&self.face).unwrap_or(host.frame)
    }
    pub(crate) fn generated(&self, parent: &str) -> impl Iterator<Item = String> {
        [("cover", &self.cover), ("liner", &self.liner)]
            .into_iter()
            .filter_map(move |(suffix, m)| {
                m.as_ref()
                    .map(|_| format!("{parent}_{}_{suffix}", self.name))
            })
    }
}

// Use exact signed axes so all new and original rim vertices remain coplanar
// after cutting. The face conventions are the same as Instance::anchor.
#[derive(Clone, Copy)]
struct Face {
    x: Vec3,
    y: Vec3,
    z: Vec3,
    center: Vec3,
    span: f32,
}
impl Face {
    fn new(bounds: [Vec3; 2], name: &str) -> Result<Self> {
        let (x, y, z) = match name {
            "top" => (Vec3::X, Vec3::Y, Vec3::Z),
            "bottom" => (Vec3::X, -Vec3::Y, -Vec3::Z),
            "left" => (Vec3::Y, -Vec3::X, Vec3::Z),
            "right" => (-Vec3::Y, Vec3::X, Vec3::Z),
            "front" => (Vec3::X, Vec3::Z, -Vec3::Y),
            "back" | "rear" => (Vec3::X, -Vec3::Z, Vec3::Y),
            _ => {
                return Err(
                    "E200 pocket face must be top, bottom, left, right, front or back".into(),
                );
            }
        };
        let [lo, hi] = bounds;
        let span = (hi - lo).dot(y.abs());
        let center = (lo + hi) * 0.5 * (Vec3::ONE - y.abs()) + hi * y.max(Vec3::ZERO)
            - lo * y.min(Vec3::ZERO);
        Ok(Self {
            x,
            y,
            z,
            center,
            span,
        })
    }
    fn project(self, p: Vec3) -> Vec2 {
        let d = p - self.center;
        Vec2::new(self.x.dot(d), self.z.dot(d))
    }
    fn world(self, p: Vec3) -> Vec3 {
        self.center + self.x * p.x + self.y * p.y + self.z * p.z
    }
    fn index(self) -> usize {
        match self.y.to_array() {
            [1., _, _] => 0,
            [-1., _, _] => 1,
            [_, 1., _] => 2,
            [_, -1., _] => 3,
            [_, _, 1.] => 4,
            _ => 5,
        }
    }
}

fn filleted(w: f32, h: f32, d: f32, f: &EdgeFillet, n: usize) -> Result<Mesh> {
    let plan = f.plan.unwrap_or(f.top.max(f.bottom));
    require(
        w > 0.
            && d > 0.
            && f.top >= 0.
            && f.bottom >= 0.
            && f.top + f.bottom < h
            && plan >= 0.
            && plan <= w.min(d) * 0.5
            && f.top.max(f.bottom) < w.min(d) * 0.5,
        "fillet needs nonnegative radii, top + bottom < height and radii fitting the plan",
    )?;
    let mut rows = vec![];
    let steps = n.div_ceil(8).clamp(4, 16);
    for (r, high) in [(f.bottom, false), (f.top, true)] {
        let count = if r == 0. { 0 } else { steps };
        for j in 0..=count {
            let i = if high { j } else { count - j };
            let (s, c) = if i == steps {
                (1., 0.)
            } else {
                (std::f32::consts::FRAC_PI_2 * i as f32 / steps as f32).sin_cos()
            };
            let inset = r * (1. - c);
            let y = if high { h - r * (1. - s) } else { r * (1. - s) };
            let width = w - 2. * inset;
            let depth = d - 2. * inset;
            // Keep the plan and vertical radii independent. Preserve a small
            // positive radius where a roll consumes a rounded plan corner.
            let radius = if plan == 0. {
                0.
            } else if plan == w.min(d) * 0.5 {
                width.min(depth) * 0.5
            } else {
                (plan - inset).max(plan * 0.02).min(width.min(depth) * 0.49)
            };
            let path = contour(&Profile::Rounded([width, depth, radius]), n)?;
            require(
                rows.first()
                    .is_none_or(|row: &Vec<Vec3>| row.len() == path.len()),
                "fillet collapses a corner. Increase the plan radius",
            )?;
            rows.push(path.into_iter().map(|p| Vec3::new(p.x, y, p.y)).collect());
        }
    }
    let mut m = crate::geometry::skin(rows, false)?;
    // The cap centroid is averaged in single precision. Snap its ordinate
    // to the exact station before identifying planar faces.
    m.points.last_mut().unwrap().y = h;
    Ok(m)
}

fn stock(p: &Part, n: usize, lod: usize) -> Result<Mesh> {
    let mut form = p.form.clone();
    if let Form::Plate(plate) = &mut form {
        require(
            plate.cuts.len() + plate.detail_cuts.len() + p.pockets.len() <= 64
                && plate.detail_until_lod <= 1,
            "plate uses at most 64 total cuts and detail_until_lod 0 or 1",
        )?;
        plate.cuts.clear();
        plate.detail_cuts.clear();
    }
    if let Some(f) = &p.edge_fillet {
        let (w, h, d) = match form {
            Form::Box {
                width,
                height,
                depth,
                bevel: 0.,
            } => (width, height, depth),
            Form::Plate(Plate {
                outline: Profile::Rounded([w, d, r]),
                height,
                bevel: 0.,
                ..
            }) => {
                let mut options = f.clone();
                options.plan = Some(f.plan.unwrap_or(r));
                return filleted(w, height, d, &options, n);
            }
            _ => return Err(
                "E200 independent fillets need a box or rectangular plate without a uniform bevel"
                    .into(),
            ),
        };
        return filleted(w, h, d, f, n);
    }
    require(
        matches!(
            form,
            Form::Box { .. } | Form::Plate(_) | Form::Cylinder { .. } | Form::Extrude { .. }
        ),
        "pockets require a box, plate, cylinder or extruded polygon",
    )?;
    let mut m = crate::geometry::build(&form, n, &[], lod)?.0;
    if let Form::Cylinder { height, .. } | Form::Extrude { height, .. } = form {
        m.points.last_mut().unwrap().y = height;
    }
    Ok(m)
}

// Replace one planar cap by its original boundary plus the cut rims. Adjacent
// sidewalls keep their exact vertex indices. Interior vertices are pruned once.
fn recut(mesh: &mut Mesh, face: Face, holes: &[Vec<usize>], chart: u32) -> Result<()> {
    let mut edgeset = BTreeMap::new();
    let mut keep = 0;
    for i in 0..mesh.triangles.len() {
        let t = mesh.triangles[i];
        if t.iter()
            .all(|&id| (mesh.points[id] - face.center).dot(face.y) == 0.)
        {
            for (a, b) in edges(&t) {
                if edgeset.remove(&(b, a)).is_none() {
                    edgeset.insert((a, b), ());
                }
            }
        } else {
            mesh.triangles[keep] = t;
            mesh.uv[keep] = mesh.uv[i];
            mesh.wrapped[keep] = mesh.wrapped[i];
            mesh.charts[keep] = mesh.charts[i];
            keep += 1;
        }
    }
    mesh.triangles.truncate(keep);
    mesh.uv.truncate(keep);
    mesh.wrapped.truncate(keep);
    mesh.charts.truncate(keep);
    let count = edgeset.len();
    let mut links: BTreeMap<_, _> = edgeset.into_keys().collect();
    let err = "E200 pocket needs a single planar face. Move it off the roundover or use a plate";
    let mut id = *links.keys().next().ok_or(err)?;
    let mut rim = Vec::new();
    for _ in 0..count {
        rim.push(id);
        id = links.remove(&id).ok_or(err)?;
    }
    let project = |p| face.project(p);
    let outline: Vec<_> = rim.iter().map(|&i| project(mesh.points[i])).collect();
    require(count >= 3 && id == rim[0] && simple(&outline), err)?;
    require(
        count + holes.iter().map(Vec::len).sum::<usize>() <= 4096,
        "plate face exceeds 4096 contour vertices",
    )?;
    let mut checked: Vec<Vec<Vec2>> = vec![];
    for hole in holes {
        let q: Vec<_> = hole.iter().map(|&i| project(mesh.points[i])).collect();
        require(
            inside(q[0], &outline) && !intersects(&q, &outline),
            "pocket reaches the edge or roundover. Move inward or reduce lip",
        )?;
        for prior in &checked {
            require(
                !intersects(prior, &q) && !inside(q[0], prior) && !inside(prior[0], &q),
                "pocket rims overlap or touch. Increase spacing",
            )?;
        }
        checked.push(q);
    }
    super::projected_cap(mesh, &rim, holes, true, chart, project)
}

fn prune(mesh: &mut Mesh) {
    let mut ids = vec![usize::MAX; mesh.points.len()];
    let mut points = vec![];
    for i in mesh.triangles.iter_mut().flatten() {
        if ids[*i] == usize::MAX {
            ids[*i] = points.len();
            points.push(mesh.points[*i]);
        }
        *i = ids[*i];
    }
    mesh.points = points;
}

struct Child {
    id: String,
    mat: String,
    mesh: Mesh,
    face: Face,
    offset: Vec3,
}
fn fitted(
    q: &Pocket,
    depth: f32,
    face: Face,
    p: &Part,
    n: usize,
    scene: &mut Scene,
    children: &mut Vec<Child>,
) -> Result<()> {
    let lining = q.liner_width();
    require(
        q.gap >= 0.
            && q.clearance >= 0.
            && q.bevel >= 0.
            && q.bevel < depth
            && (q.lining.is_none() || q.liner.is_some() && lining > 0.),
        "pocket requires a positive liner thickness with liner material, nonnegative gap, clearance and bevel below depth",
    )?;
    let outline = contour(&q.outline, n)?;
    let inner = offset(&outline, -lining)?;
    let mut make = |suffix: &str, mat: &str, mesh: Mesh, y: f32| {
        children.push(Child {
            id: format!("{}_{}_{suffix}", p.id, q.name),
            mat: mat.into(),
            mesh,
            face,
            offset: Vec3::new(q.at.x, y, q.at.y),
        })
    };
    if let Some(mat) = &q.liner {
        let liner = Plate {
            outline: Profile::Polygon(outline),
            height: depth - q.bevel,
            cuts: vec![(Vec2::ZERO, Profile::Polygon(inner.clone()), 0., 0.)],
            bevel: 0.,
            detail_cuts: vec![],
            detail_until_lod: 0,
            plane: Plane::Xz,
            reverse: false,
            auto_bevel: false,
        };
        make("liner", mat, liner.build(n, 0)?, -depth);
    }
    let mut floor = None;
    if let Some(mat) = &q.cover {
        let thickness = q.thickness.unwrap_or(depth - q.clearance);
        require(
            q.gap > 0.
                && thickness > 0.
                && thickness + q.clearance <= depth + 1e-8
                && thickness <= depth,
            "fitted cover needs a positive gap and thickness plus clearance within pocket depth",
        )?;
        let path = offset(&inner, -q.gap)?;
        let cover = Plate {
            outline: Profile::Polygon(path),
            height: thickness,
            cuts: vec![],
            bevel: 0.,
            detail_cuts: vec![],
            detail_until_lod: 0,
            plane: Plane::Xz,
            reverse: false,
            auto_bevel: false,
        };
        make("cover", mat, cover.build(n, 0)?, -thickness);
        if depth < face.span {
            floor = Some((depth - thickness) * 1000.);
        } else {
            require(
                q.clearance == 0.,
                "through openings have no floor clearance",
            )?;
        }
    } else {
        require(
            q.thickness.is_none() && q.clearance == 0. && q.gap == 0.,
            "only a fitted cover accepts thickness, clearance or gap",
        )?;
    }
    scene.checks.push(json!({
        "host":p.id, "pocket":q.name, "face":q.face, "depth_mm":depth*1000.,
        "gap_mm":q.gap*1000., "clearance_mm":floor, "lining_mm":lining*1000.,
        "through":depth==face.span
    }));
    Ok(())
}
pub(crate) fn insert(
    scene: &mut Scene,
    p: &Part,
    n: usize,
    lod: usize,
    lightmap: Option<usize>,
    frame: Frame,
) -> Result<()> {
    require(
        p.modifiers.is_empty()
            && p.behind.is_none()
            && p.radial.is_none()
            && p.returns.is_empty()
            && p.regions.is_empty()
            && p.split.is_none(),
        "machined solids cannot also be deformed, placed behind a region, split, or copied radially",
    )?;
    require(
        frame.p.is_finite()
            && frame.q.is_finite()
            && p.spin.is_none_or(|v| (0.001..=100000.).contains(&v.abs())),
        "invalid solid transform or spin",
    )?;
    let mut mesh = stock(p, n, lod)?;
    let bounds = mesh.bounds();
    let mut anon = Vec::new();
    if let Form::Plate(plate) = &p.form {
        let center = xz((bounds[0] + bounds[1]) * 0.5);
        for (i, (at, shape, depth, bevel)) in plate.active_cuts(lod).enumerate() {
            let (at, outline) = plate.oriented_cut(*at, shape);
            anon.push(Pocket {
                name: format!("cut_{i}"),
                face: top(),
                at: at - center,
                outline,
                depth: *depth,
                bevel: *bevel,
                gap: 0.,
                cover: None,
                liner: None,
                clearance: 0.,
                lining: None,
                thickness: None,
            });
        }
    }
    let stock_tris = mesh.triangles.len();
    let mut chart = mesh.charts.iter().copied().max().unwrap_or(0) + 1;
    let mut children = vec![];
    let mut faces: [Vec<Vec<usize>>; 6] = Default::default();
    let mut volumes = Vec::new();
    for q in p.pockets.iter().chain(&anon) {
        let face = Face::new(bounds, &q.face)?;
        let depth = if q.depth == 0. { face.span } else { q.depth };
        require(
            depth > 0. && depth <= face.span,
            "pocket depth must fit within the host",
        )?;
        let through = depth == face.span;
        if !q.name.is_empty() {
            let at = |p: Vec2, d: f32| face.world(Vec3::new(p.x, -d, p.y));
            mesh.pockets.insert(
                q.name.clone(),
                crate::mesh::PocketFrame {
                    normal: face.y,
                    mouth: at(q.at, 0.),
                    floor: (!through).then(|| at(q.at, depth)),
                    inset: q.contour(n)?.into_iter().map(|p| at(p, q.bevel)).collect(),
                },
            );
        }
        // A bore is built in face space first, then mapped exactly onto its
        // parent. Blind floors use the same planar triangulator as the caps.
        let wall = Wall::new(&q.outline, q.at, depth, depth, q.bevel, n, false)?;
        // The entire bore must stay inside the stock, including at the
        // far-side roundover and any reentrant corners of a concave plate.
        let (min, max) = bounds_2d(&wall.bottom);
        let mut section = Vec::with_capacity(4);
        for t in &mesh.triangles[..stock_tris] {
            let tri = t.map(|i| mesh.points[i]);
            let level = tri.map(|v| face.y.dot(face.center - v));
            if level.iter().all(|&h| h == 0.)
                || level.iter().all(|&h| h == face.span)
                || level.iter().all(|&h| h > depth)
            {
                continue;
            }
            let (low, high) = bounds_2d(&tri.map(|v| face.project(v)));
            if high.cmplt(min).any() || low.cmpgt(max).any() {
                continue;
            }
            section.clear();
            for (i, j) in [(0, 1), (1, 2), (2, 0)] {
                if level[i] <= depth {
                    section.push(face.project(tri[i]));
                }
                if (level[i] < depth && level[j] > depth) || (level[j] < depth && level[i] > depth)
                {
                    section.push(
                        face.project(
                            tri[i].lerp(tri[j], (depth - level[i]) / (level[j] - level[i])),
                        ),
                    );
                }
            }
            if !section.is_empty()
                && (intersects(&wall.bottom, &section)
                    || inside(section[0], &wall.bottom)
                    || inside(wall.bottom[0], &section))
            {
                return Err(format!(
                    "E200 pocket '{}' breaks out of an edge. Reduce its depth or move it inward",
                    q.name
                ));
            }
        }
        let start = mesh.points.len();
        let (mut base, mouth) = wall.emit(&mut mesh, depth, chart);
        chart += 1;
        if !through {
            cap(&mut mesh, &base, &[], true, chart)?;
            chart += 1;
        }
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        for v in &mut mesh.points[start..] {
            *v = face.world(*v - Vec3::Y * depth);
            lo = lo.min(*v);
            hi = hi.max(*v);
        }
        let k = face.index();
        // Openings on different walls must leave material between them.
        for &(other, a, b) in &volumes {
            if other != k && hi.cmpge(a).all() && lo.cmple(b).all() {
                return Err(format!(
                    "E200 pocket '{}' overlaps another face's cut envelope. Reduce depth or move the pocket",
                    q.name
                ));
            }
        }
        volumes.push((k, lo, hi));
        faces[k].push(mouth);
        if through {
            base.reverse();
            faces[k ^ 1].push(base);
        }
        fitted(q, depth, face, p, n, scene, &mut children).map_err(|e| {
            format!(
                "E200 pocket '{}': {}",
                q.name,
                e.trim_start_matches("E200 ")
            )
        })?;
    }
    for name in ["top", "bottom", "left", "right", "front", "back"] {
        let face = Face::new(bounds, name)?;
        let holes = &faces[face.index()];
        if !holes.is_empty() {
            recut(&mut mesh, face, holes, chart)
                .map_err(|e| format!("E200 face {name}: {}", e.trim_start_matches("E200 ")))?;
            chart += 1;
        }
    }
    if !p.pockets.is_empty() || !anon.is_empty() {
        prune(&mut mesh);
    }
    let mut put =
        |id: String, mat: &str, mut mesh: Mesh, transform: Frame, host: bool| -> Result<()> {
            let textures = scene
                .textures
                .get(mat)
                .ok_or_else(|| format!("E004 {id}: unknown material '{mat}'"))?;
            mesh.finish_shaded(36., p.shading)?;
            mesh.report_bevels(&id, &mut scene.warnings);
            if host && p.edge_fillet.is_some() && p.shading == crate::spec::Shading::Auto {
                // Keep stock flats tangent to the roll without allowing
                // interpolated side normals to warp an entire planar cap.
                for (t, normals) in mesh.triangles.iter().zip(&mut mesh.normals) {
                    let [a, b, c] = t.map(|i| mesh.points[i]);
                    for axis in 0..3 {
                        if a[axis] == b[axis]
                            && a[axis] == c[axis]
                            && bounds.iter().any(|v| v[axis] == a[axis])
                        {
                            *normals = [(b - a).cross(c - a).normalize(); 3];
                            break;
                        }
                    }
                }
            }
            mesh.classify_thin();
            mesh.report_thin(&id, &mut scene.warnings);
            let uv = Uv::default();
            textures.map_mesh(&mut mesh, if host { &p.uv } else { &uv }, lightmap)?;
            scene.triangles += mesh.triangles.len();
            require(
                scene.triangles <= 3_000_000 && scene.parts.len() < 4096,
                "scene exceeds 3M triangles or 4096 instances",
            )?;
            let parent = if host {
                p.on.as_deref()
                    .and_then(|s| s.split_once('.'))
                    .map(|(id, _)| id.to_owned())
            } else {
                Some(p.id.clone())
            };
            scene.parts.insert(
                id,
                Instance {
                    frame: transform,
                    mesh: Arc::new(mesh),
                    material: mat.into(),
                    route: vec![],
                    source: p.source.clone(),
                    quality: p.quality,
                    parent,
                    spin: host.then_some(p.spin).flatten(),
                    collision: if host { p.collision } else { None },
                },
            );
            Ok(())
        };
    let mat = p
        .lod_material
        .as_ref()
        .filter(|alt| lod >= usize::from(alt.from_lod))
        .map_or(&p.material, |alt| &alt.material);
    put(p.id.clone(), mat, mesh, frame, true)?;
    for child in children {
        let f = frame.surface(child.face.center, child.face.y);
        put(
            child.id,
            &child.mat,
            child.mesh,
            f.child(child.offset, Quat::IDENTITY),
            false,
        )?;
    }
    Ok(())
}
