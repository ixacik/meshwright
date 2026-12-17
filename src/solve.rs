use crate::{
    Mesh, Result,
    geometry::{build, require},
    spec::{Asset, Form, Part},
};
use glam::{Quat, Vec3};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub p: Vec3,
    pub q: Quat,
}
impl Frame {
    pub fn normal(self) -> Vec3 {
        self.q * Vec3::Y
    }
    pub fn point(self, p: Vec3) -> Vec3 {
        self.p + self.q * p
    }
    pub(crate) fn child(self, p: Vec3, q: Quat) -> Self {
        Self {
            p: self.point(p),
            q: (self.q * q).normalize(),
        }
    }
    pub(crate) fn surface(self, p: Vec3, n: Vec3) -> Self {
        let rot = if n.y < -0.999999 {
            Quat::from_rotation_x(PI)
        } else {
            Quat::from_rotation_arc(Vec3::Y, n)
        };
        self.child(p, rot)
    }
}
mod anchor_ray;
mod cache;
mod landmarks;
mod reflect;
mod rigid;
pub use cache::CompileCache;

#[derive(Clone)]
pub struct Instance {
    pub quality: crate::spec::Quality,
    pub frame: Frame,
    pub mesh: Arc<Mesh>,
    pub material: String,
    pub route: Vec<Vec3>,
    pub source: Option<String>,
    pub parent: Option<String>,
    pub spin: Option<f32>,
    pub collision: Option<crate::spec::Collision>,
}
impl Instance {
    pub fn bounds(&self) -> [Vec3; 2] {
        let mut min = Vec3::splat(f32::INFINITY);
        let mut max = -min;
        for &p in &self.mesh.points {
            let w = self.frame.point(p);
            min = min.min(w);
            max = max.max(w)
        }
        [min, max]
    }
    pub(crate) fn anchor(&self, key: &str) -> Result<Frame> {
        let [lo, hi] = self.mesh.bounds();
        let mid = (lo + hi) * 0.5;
        let f = self.frame;
        match key {
            "origin" => Ok(f),
            "center" => Ok(f.child(mid, Quat::IDENTITY)),
            "bottom" => Ok(f.surface(mid.with_y(lo.y), -Vec3::Y)),
            "top" => Ok(f.surface(mid.with_y(hi.y), Vec3::Y)),
            // Solid face origins follow the local bounds even when a bore
            // removes the center. A skin's named edges remain curve references.
            "left" if self.mesh.skin.is_empty() => Ok(f.surface(mid.with_x(lo.x), -Vec3::X)),
            "right" if self.mesh.skin.is_empty() => Ok(f.surface(mid.with_x(hi.x), Vec3::X)),
            "front" if self.mesh.skin.is_empty() => Ok(f.surface(mid.with_z(hi.z), Vec3::Z)),
            "back" | "rear" if self.mesh.skin.is_empty() => {
                Ok(f.surface(mid.with_z(lo.z), -Vec3::Z))
            }
            "start" | "end" if !self.route.is_empty() => {
                let l = self.route.len();
                let (i, j) = if key == "start" {
                    (0, 1)
                } else {
                    (l - 1, l - 2)
                };
                Ok(f.surface(self.route[i], (self.route[i] - self.route[j]).normalize()))
            }
            s if s.starts_with("edge(") && s.ends_with(')') => {
                crate::fitting::edge(self, &s[5..s.len() - 1])
            }
            s if s.starts_with("surface(") && s.ends_with(')') => crate::bridge::anchor(self, s),
            s if s.starts_with("ray(") && s.ends_with(')') => {
                anchor_ray::cast(self, &s[4..s.len() - 1])
            }
            s if s.starts_with("side(") && s.ends_with(')') => {
                let err = "E105 use side(degrees,fraction) with 0 < fraction < 1";
                let (a, t) = s[5..s.len() - 1].split_once(',').ok_or(err)?;
                let a = a.trim().parse::<f32>().map_err(|_| err)?.to_radians();
                let t = t.trim().parse::<f32>().map_err(|_| err)?;
                if !(t > 0. && t < 1. && a.is_finite()) {
                    return Err(err.into());
                }
                let d = Vec3::new(a.cos(), 0., -a.sin());
                let o = mid.with_y(lo.y + (hi.y - lo.y) * t);
                // Cast from the axis and retain the farthest outward hit, so
                // annular parts expose their outer skin even across a bore.
                let mut hit = None;
                let mut far = 0.;
                for (i, tri) in self.mesh.triangles.iter().enumerate() {
                    let [p, b, c] = tri.map(|k| self.mesh.points[k]);
                    let (u, v) = (b - p, c - p);
                    let h = d.cross(v);
                    let det = u.dot(h);
                    if det >= 0. {
                        continue;
                    }
                    let w = o - p;
                    let x = w.dot(h) / det;
                    let y = d.dot(w.cross(u)) / det;
                    let depth = v.dot(w.cross(u)) / det;
                    if x >= -1e-5 && y >= -1e-5 && x + y <= 1.00001 && depth > far {
                        let [a, b, c] = self.mesh.normals[i];
                        let smooth = (a * (1. - x - y) + b * x + c * y).normalize();
                        // A planar wall stays planar even if adjacent bevels
                        // contribute to the shading normals at its borders.
                        let face = u.cross(v).normalize();
                        let n = if face.y.abs() < 1e-6 {
                            if face.abs().max_element() > 0.999999 {
                                face
                            } else {
                                smooth.with_y(0.).try_normalize().unwrap_or(face)
                            }
                        } else {
                            smooth
                        };
                        hit = Some(f.surface(o + d * depth, n));
                        far = depth;
                    }
                }
                hit.ok_or_else(|| {
                    "E106 side ray missed the surface. Change the angle or fraction".into()
                })
            }
            _ => Err(format!(
                "E104 unknown anchor '{key}'. Use origin, center, top, bottom, solid left/right/front/back, side(angle,fraction), surface(u,v), ray(x,y,z,dx,dy,dz), or a tube's start/end"
            )),
        }
    }
}

pub struct Scene {
    pub(crate) joins: Vec<crate::diagnostics::Joint>,
    pub(crate) textures: BTreeMap<String, Arc<crate::texture::Textures>>,
    pub parts: BTreeMap<String, Instance>,
    pub warnings: Vec<String>,
    pub triangles: usize,
    pub checks: Vec<Value>,
    pub groups: Vec<Vec<String>>,
}
fn split(reference: &str) -> Result<(&str, &str)> {
    reference
        .split_once('.')
        .ok_or_else(|| format!("E101 expected part.anchor, got '{reference}'"))
}
impl Scene {
    pub fn anchor(&self, r: &str) -> Result<Frame> {
        let (id, key) = split(r)?;
        if self.parts.contains_key(id)
            && ["ink(", "floor(", "mouth(", "inset("]
                .iter()
                .any(|prefix| key.starts_with(prefix))
            && key.ends_with(')')
        {
            return self.landmark(id, key);
        }
        self.parts
            .get(id)
            .ok_or_else(|| {
                format!("E102 missing part '{id}'. Check spelling, radial index or LOD")
            })?
            .anchor(key)
    }
    pub fn colliders(&self) -> Vec<Value> {
        use crate::spec::Collision;
        self.parts
            .iter()
            .filter_map(|(id, p)| {
                let shape = p.collision?;
                let [lo, hi] = p.mesh.bounds();
                let center = (hi + lo) * 0.5;
                let mut item = match shape {
                    Collision::Box => json!({"shape":"box","size":hi-lo}),
                    Collision::Cylinder => {
                        let radius = p
                            .mesh
                            .points
                            .iter()
                            .map(|&v| (v - center).with_y(0.).length())
                            .fold(0., f32::max);
                        json!({"shape":"cylinder","radius":radius,"height":hi.y-lo.y})
                    }
                    Collision::Sphere => {
                        let radius = p
                            .mesh
                            .points
                            .iter()
                            .map(|&v| v.distance(center))
                            .fold(0., f32::max);
                        json!({"shape":"sphere","radius":radius})
                    }
                };
                item["node"] = json!(id);
                item["local_center"] = json!(center);
                item["world_center"] = json!(p.frame.point(center));
                item["world_rotation_xyzw"] = json!(p.frame.q);
                Some(item)
            })
            .collect()
    }
    pub fn seams(&self) -> Vec<Value> {
        crate::diagnostics::joins(self, &self.joins)
    }
    /// Identity of immutable compile-cache inputs, including external map bytes.
    pub fn changed_since(&self, before: &Scene) -> Vec<String> {
        self.parts
            .keys()
            .filter(|id| {
                let p = &self.parts[*id];
                before.parts.get(*id).is_none_or(|old| {
                    p.frame.p != old.frame.p
                        || p.frame.q != old.frame.q
                        || p.material != old.material
                        || !Arc::ptr_eq(&p.mesh, &old.mesh)
                        || !Arc::ptr_eq(&self.textures[&p.material], &before.textures[&p.material])
                })
            })
            .cloned()
            .collect()
    }
    /// Shallow geometry snapshot for non-destructive isolation or depth peeling.
    pub fn inspection_copy(&self) -> Scene {
        Scene {
            parts: self.parts.clone(),
            textures: self.textures.clone(),
            triangles: self.triangles,
            warnings: vec![],
            checks: vec![],
            groups: vec![],
            joins: vec![],
        }
    }
    pub fn report(&self) -> Value {
        let parts=self.parts.iter().enumerate().map(|(index,(id,p))|{
            let mut anchors=BTreeMap::new();
            for key in ["origin","top","bottom","center","start","end"]{
                if let Ok(f)=p.anchor(key){anchors.insert(key,json!({"position":f.p,"normal":f.normal()}));}
            }
            let (min,max)=p.mesh.uv.iter().flatten().fold((glam::Vec2::INFINITY,glam::Vec2::NEG_INFINITY),|(a,b),&v|(a.min(v),b.max(v)));
            json!({"id":id,"id_color":crate::render::id_hex(index),"source":p.source,"quality":p.quality,"uv_bounds":[min,max],"spin_rpm":p.spin,"material":p.material,"bounds":p.bounds(),"triangles":p.mesh.triangles.len(),"anchors":anchors})
        }).collect::<Vec<_>>();
        json!({"ok":true,"costs":crate::diagnostics::costs(self),"seams":self.seams(),"colliders":self.colliders(),"sculpts":self.sculpts(),"triangles":self.triangles,"warnings":self.warnings,"checks":self.checks,"parts":parts,"contact_groups":self.groups})
    }
    pub fn measure(&self, from: &str, to: &str) -> Result<Value> {
        let a = self.anchor(from)?;
        let b = self.anchor(to)?;
        Ok(
            json!({"from":from,"to":to,"metres":a.p.distance(b.p),"delta":b.p-a.p,"normal_dot":a.normal().dot(b.normal()).clamp(-1.,1.)}),
        )
    }
}

fn route(a: Frame, b: Frame, lead: f32, bend: f32) -> Result<Vec<Vec3>> {
    require(lead > 0., "lead must be positive")?;
    let (u, v) = (a.normal(), b.normal());
    let delta = b.p - a.p;
    require(delta.length() > 1e-6, "pipe endpoints coincide")?;
    let d = delta.normalize();
    if u.dot(d) > 0.999999 && v.dot(d) < -0.999999 {
        return Ok(vec![a.p, b.p]);
    }
    // Parallel, outward ports can share a bridge plane beyond both faces.
    if u.dot(v) > 0.99999 {
        let start = a.p + u * (lead + delta.dot(u).max(0.));
        let end = b.p + v * (lead + (-delta.dot(v)).max(0.));
        // Prefer a level run with a vertical drop if both bends fit.
        let up = Vec3::Y - u * u.y;
        if let Some(axis) = up.try_normalize() {
            let corner = end - axis * (end - start).dot(axis);
            if start.distance(corner) > 2.01 * bend && end.distance(corner) > 2.01 * bend {
                return Ok(vec![a.p, start, corner, end, b.p]);
            }
        }
        return Ok(vec![a.p, start, end, b.p]);
    }
    let start = a.p + u * lead;
    let end = b.p + v * lead;
    // Wrap an orthogonal pair of outward ports around their outside corner.
    // A diagonal bridge here could slice through the housing.
    if u.dot(v).abs() < 0.1
        && delta.dot(u) < 0.
        && delta.dot(v) > 0.
        && delta.dot(u.cross(v)).abs() < 1e-4
    {
        return Ok(vec![a.p, start, start + v * (end - start).dot(v), end, b.p]);
    }
    Ok(vec![a.p, start, end, b.p])
}

pub(crate) fn valid_name(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}
pub fn dependencies(p: &Part) -> Vec<&str> {
    let mut refs: Vec<_> = p.on.as_deref().into_iter().collect();
    if let Some(span) = &p.between {
        refs.extend([span.from.as_str(), span.to.as_str()]);
    }
    if let Form::Patch(patch) = &p.form {
        refs.extend(patch.dependencies());
    }
    if let Form::Bridge(b) = &p.form {
        refs.extend([b.from.as_str(), b.to.as_str()])
    }
    if let Form::Pipe { from, to, .. } = &p.form {
        refs.extend([from.as_str(), to.as_str()])
    }
    refs
}

// Exact instance references and entire radial patterns are both valid operands.
fn instances<'a>(scene: &'a Scene, name: &str) -> Vec<(&'a String, &'a Instance)> {
    if let Some(pair) = scene.parts.get_key_value(name) {
        return vec![pair];
    }
    let mut group = vec![];
    while let Some(pair) = scene
        .parts
        .get_key_value(&format!("{name}[{}]", group.len()))
    {
        group.push(pair)
    }
    group
}

fn record_joints(scene: &mut Scene, p: &Part, id: &str) {
    let joint = |edge: &str, other: &str, target| {
        crate::diagnostics::Joint::new(format!("{id}.{edge}"), other.to_owned(), target)
    };
    match &p.form {
        Form::Bridge(b) => {
            scene.joins.push(joint("front", &b.from, b.continuity));
            let mut rear = joint("rear", &b.to, b.continuity);
            rear.reverse = b.reverse;
            scene.joins.push(rear);
        }
        Form::Patch(patch) => {
            for (edge, r) in patch.boundary_references() {
                if !patch.joins.iter().any(|j| j.edge == edge && j.target == r) {
                    scene
                        .joins
                        .push(joint(edge, r, crate::bridge::Continuity::G0));
                }
            }
            for j in &patch.joins {
                let mut request = joint(&j.edge, &j.target, j.continuity);
                request.span = j.span;
                request.gap = j.gap;
                request.sharp = j.sharp;
                request.limits = Some(j.limits(patch));
                scene.joins.push(request);
            }
        }
        _ => (),
    }
}

fn insert(
    scene: &mut Scene,
    p: &Part,
    n: usize,
    lod: usize,
    lightmap: Option<usize>,
    shared: Option<Arc<Mesh>>,
    refresh: &[usize],
) -> Result<()> {
    if let Some(band) = &p.band {
        let host = scene.parts.get(&band.host).ok_or("band host missing")?;
        let [lo, hi] = host.mesh.bounds();
        let mid = (lo + hi) * 0.5;
        let radius = host
            .mesh
            .points
            .iter()
            .map(|p| (p.x - mid.x).hypot(p.z - mid.z))
            .fold(0., f32::max);
        let mut resolved = p.clone();
        if let Form::Ring {
            inner,
            outer,
            height,
            ..
        } = &mut resolved.form
        {
            let thickness = *outer - *inner;
            *inner = radius + band.gap;
            *outer = *inner + thickness;
            resolved.offset.y -= *height * 0.5;
        }
        resolved.band = None;
        return insert(scene, &resolved, n, lod, lightmap, None, refresh);
    }
    if let Some(span) = &p.between {
        let resolved = span.resolve(p, scene)?;
        return insert(scene, &resolved, n, lod, lightmap, None, refresh);
    }
    require(
        p.rigid.is_none()
            || (p.pockets.is_empty()
                && p.edge_fillet.is_none()
                && p.regions.is_empty()
                && p.split.is_none()
                && p.returns.is_empty()
                && !matches!(p.form, Form::Reflect(_) | Form::PrintOn(_))),
        "E429 .rigid needs a single source mesh. Protect the original part before reflecting or mounting it",
    )?;
    if let Form::Reflect(plane) = &p.form {
        return reflect::insert(scene, p, plane, lod, shared);
    }
    let base = if let Some(mount) = &p.behind {
        require(
            p.on.is_none()
                && p.radial.is_none()
                && !matches!(p.form, Form::Pipe { .. } | Form::Bridge(_) | Form::Blend(_)),
            "behind needs a single rigid part without an additional attachment",
        )?;
        scene
            .anchor(&format!(
                "{}.surface({},{})",
                mount.cover, mount.at.x, mount.at.y
            ))
            .map_err(|e| format!("E421 cannot mount behind '{}': {e}", mount.cover))?
    } else {
        match &p.on {
            Some(r) => scene.anchor(r).map_err(|e| {
                if e.starts_with("E108") {
                    format!("{e} at {r}. Move the opening or place the whole mounting footprint on intact skin")
                } else {
                    e
                }
            })?,
            None => Frame {
                p: Vec3::ZERO,
                q: Quat::IDENTITY,
            },
        }
    };
    let mut path = match &p.form {
        Form::Pipe {
            from,
            to,
            bend,
            lead,
            ..
        } => {
            require(
                p.on.is_none()
                    && p.radial.is_none()
                    && p.offset == Vec3::ZERO
                    && p.rotate == Vec3::ZERO,
                "pipes derive their world transform from endpoints. Remove on, offset, rotate and radial",
            )?;
            route(
                scene.anchor(from)?,
                scene.anchor(to)?,
                lead.unwrap_or(2.5 * bend),
                *bend,
            )?
        }
        Form::Sweep { path, .. } => path.clone(),
        Form::ProfileSweep(sweep) => sweep.path.clone(),
        Form::Indexed(indexed) => indexed.route.clone().unwrap_or_default(),
        _ => vec![],
    };
    let (count, r, phase) = p
        .radial
        .as_ref()
        .map(|g| (g.count, g.radius, g.phase.to_radians()))
        .unwrap_or((1, 0., 0.));
    require(
        (1..=256).contains(&count) && (r > 0. || p.radial.is_none()),
        "radial needs count 1..256 and positive radius",
    )?;
    let rot = Quat::from_euler(
        glam::EulerRot::XYZ,
        p.rotate.x.to_radians(),
        p.rotate.y.to_radians(),
        p.rotate.z.to_radians(),
    );
    let rot = match &p.form {
        Form::Plate(plate) => rot * plate.plane.rotation(plate.reverse),
        Form::Extrude { plane, reverse, .. } => rot * plane.rotation(*reverse),
        _ => rot,
    };
    let locate = |error| {
        let spin = Quat::from_rotation_y(phase);
        let frame = base.child(p.offset + spin * Vec3::X * r, spin * rot);
        crate::diagnostics::locate(error, p, frame, lod)
    };
    if !p.pockets.is_empty() || p.edge_fillet.is_some() {
        return crate::plate::insert(scene, p, n, lod, lightmap, base.child(p.offset, rot))
            .map_err(locate);
    }
    if !p.regions.is_empty() || p.split.is_some() || !p.returns.is_empty() {
        crate::fitting::insert(
            scene,
            p,
            n,
            lod,
            lightmap,
            base.child(p.offset, rot),
            refresh,
        )
        .map_err(locate)?;
        if p.split.is_none() {
            record_joints(scene, p, &p.id);
        }
        return Ok(());
    }
    let material = p
        .lod_material
        .as_ref()
        .filter(|alt| lod >= usize::from(alt.from_lod))
        .map_or(&p.material, |alt| &alt.material);
    let mesh = if let Form::PrintOn(mark) = &p.form {
        require(
            p.radial.is_none()
                && p.behind.is_none()
                && p.offset == Vec3::ZERO
                && p.rotate == Vec3::ZERO
                && p.modifiers.is_empty()
                && p.uv == crate::spec::Uv::default(),
            "print_on uses its host frame and its own UVs. Set at and right on the projector",
        )?;
        let mut mesh = mark.build(
            &scene
                .parts
                .get(&mark.host)
                .ok_or("missing print host")?
                .mesh,
        )?;
        scene.textures[material].map_mesh(&mut mesh, &p.uv, lightmap)?;
        Arc::new(mesh)
    } else if let Some(mesh) = shared {
        mesh
    } else {
        let (mut mesh, mut crease) = match &p.form {
            Form::Bridge(b) => (b.build(scene, n).map_err(locate)?, 55.),
            Form::Patch(patch) => (
                crate::patch::build(patch, n, lod, scene).map_err(locate)?,
                55.,
            ),
            Form::Blend(blend) => {
                require(
                    !blend.parts.is_empty() && blend.parts.len() <= 256,
                    "blend needs 1..256 input names",
                )?;
                let mut ids = BTreeSet::new();
                let mut inputs = vec![];
                for name in &blend.parts {
                    for (id, instance) in instances(scene, name) {
                        require(ids.insert(id.clone()), "duplicate blend input")?;
                        inputs.push(instance);
                    }
                }
                (blend.build(&inputs, n, lod)?, 120.)
            }
            _ => build(&p.form, n, &path, lod).map_err(locate)?,
        };
        let mut sample_lod = lod;
        let mut rigid_check;
        loop {
            let mut rest = p.rigid.as_ref().map(|_| mesh.points.clone());
            if !p.modifiers.is_empty() {
                require(
                    p.radial.is_none()
                        || p.modifiers.iter().all(|op| {
                            op.inputs().is_empty()
                                && !matches!(op, crate::modifiers::Modifier::FollowEdge(_))
                        }),
                    "target fitting needs an individual instance. Expand radial copies with for",
                )?;
                crate::modifiers::apply_tracked(
                    &p.modifiers,
                    &mut mesh,
                    &mut path,
                    base.child(p.offset, rot),
                    scene,
                    lod,
                    &mut crease,
                    rest.as_mut(),
                )?;
                mesh.modifier_resolution = Some((n, lod));
            }
            rigid_check = match (&p.rigid, rest) {
                (Some(guard), Some(rest)) => Some(guard.check(&p.id, &rest, &mesh.points)?),
                _ => None,
            };
            mesh.finish_shaded(crease, p.shading).map_err(locate)?;
            let auto = p.shading == crate::spec::Shading::Auto;
            if auto && p.modifiers.is_empty() {
                crate::geometry::shade(&p.form, &mut mesh, crease);
            }
            if matches!(p.form, Form::Box { .. }) {
                mesh.implicit_normals = Vec::new();
            }
            if p.regions.is_empty() {
                crate::patch::shade(p, &mut mesh, scene)?;
            }
            if auto {
                match &p.form {
                    Form::Blend(b) => crate::blend::fair_join_normals(&mut mesh, b.radius > 0.),
                    Form::Envelope(e) => crate::blend::fair_join_normals(&mut mesh, e.radius > 0.),
                    Form::Sdf(s) => crate::blend::fair_join_normals(&mut mesh, s.radius > 0.),
                    Form::Implicit(_) => crate::blend::fair_join_normals(&mut mesh, true),
                    _ => (),
                }
            }
            if matches!(
                p.form,
                Form::Panel { .. } | Form::Patch(_) | Form::Bridge(_)
            ) {
                mesh.retain_surface();
            }
            mesh.classify_thin();
            // A subdivision step can flatten a wall triangle against a cap
            // even when all of the input triangles have healthy proportions.
            // Retry with finer rings only. Material, modifier and scene levels
            // remain unchanged, and each retry strictly decreases sample_lod.
            if mesh.thin.count > 0
                && let Form::ProfileLoft(loft) = &p.form
                && let Some(level) = loft.finer_level(sample_lod)
                && p.modifiers
                    .iter()
                    .any(|op| matches!(op, crate::modifiers::Modifier::Subdivide { .. }))
            {
                sample_lod = level;
                mesh = loft.build_lod(n, level).map_err(locate)?;
                crease = 55.;
                path.clear();
                continue;
            }
            break;
        }
        if let Some(check) = rigid_check {
            scene.checks.push(check);
        }
        scene.textures[material].map_mesh(&mut mesh, &p.uv, lightmap)?;
        Arc::new(mesh)
    };
    if (matches!(p.form, Form::PrintOn(_)) || matches!(p.uv.mapping, crate::spec::Mapping::Top))
        && let Some(ink) = &scene.textures[material].ink
    {
        ink.check(&mesh, &p.id, &mut scene.warnings, &p.uv);
    }
    for (_, issue) in &mesh.slope_issues {
        scene.warnings.push(format!("W317 {} {issue}", p.id));
    }
    mesh.report_sculpts(&p.id, &mut scene.warnings);
    mesh.report_bevels(&p.id, &mut scene.warnings);
    mesh.report_thin(&p.id, &mut scene.warnings);
    scene.triangles += mesh.triangles.len() * count;
    require(scene.triangles <= 3_000_000, "scene exceeds 3M triangles")?;
    let placement = match &p.distribute {
        Some(d) => d.position(scene, base, rot, &mesh, p.offset)?,
        None => p.offset,
    };
    for i in 0..count {
        let id = if p.radial.is_some() {
            format!("{}[{i}]", p.id)
        } else {
            p.id.clone()
        };
        let spin = Quat::from_rotation_y(phase + TAU * i as f32 / count as f32);
        let mut frame = base.child(placement + spin * Vec3::X * r, spin * rot);
        if let Some(mount) = &p.behind {
            crate::fitting::seat(scene, &id, &mesh, mount, &mut frame, base, p.offset.y)?;
        }
        require(
            frame.p.is_finite() && frame.q.is_finite(),
            "non-finite transform",
        )?;
        record_joints(scene, p, &id);
        scene.parts.insert(
            id,
            Instance {
                frame,
                mesh: mesh.clone(),
                material: material.clone(),
                route: path.clone(),
                source: p.source.clone(),
                quality: p.quality,
                parent: p
                    .on
                    .as_deref()
                    .map(split)
                    .transpose()?
                    .map(|(name, _)| name.to_owned())
                    .or_else(|| p.behind.as_ref().map(|m| m.cover.clone())),
                spin: p.spin,
                collision: p.collision,
            },
        );
    }
    Ok(())
}

pub fn compile(asset: &Asset, lod: u8) -> Result<Scene> {
    Compiler::new(asset)?.lod(lod)
}

/// Assets are immutable for the duration of a build. Share decoded and encoded
/// textures between levels without a global cache that can become stale.
pub struct Compiler<'a> {
    asset: &'a Asset,
    textures: BTreeMap<String, Arc<crate::texture::Textures>>,
}
impl<'a> Compiler<'a> {
    pub fn new(asset: &'a Asset) -> Result<Self> {
        use rayon::prelude::*;
        // Keep validation and error selection deterministic. Independent image
        // decoders and procedural materials can run on separate workers.
        let active = Self::active_materials(asset)?;
        let decoded: Vec<_> = active
            .par_iter()
            .map(|(name, m)| {
                crate::texture::Textures::prepare(m)
                    .map(|t| ((*name).clone(), Arc::new(t)))
                    .map_err(|e| format!("E020 material '{name}': {e}"))
            })
            .collect();
        Ok(Self {
            asset,
            textures: decoded.into_iter().collect::<Result<_>>()?,
        })
    }
    fn active_materials(asset: &'a Asset) -> Result<Vec<(&'a String, &'a crate::spec::Material)>> {
        crate::appearance::validate(asset)?;
        let valid_color = |s: &str| {
            s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|c| c.is_ascii_hexdigit())
        };
        if let Some(size) = asset.lightmap {
            require(
                size.is_power_of_two() && (64..=8192).contains(&size),
                "lightmap must be a power of two between 64 and 8192",
            )?
        }
        let mut active = Vec::new();
        for (name, m) in &asset.materials {
            m.validate_optics()
                .map_err(|e| format!("E002 material '{name}': {e}"))?;
            if let Some(source) = &m.runoff_from
                && !asset.materials.contains_key(source)
            {
                return Err(format!(
                    "E002 material '{name}': unknown runoff_from material '{source}'"
                ));
            }
            if !valid_name(name)
                || !valid_color(&m.color)
                || m.sheen_color.as_deref().is_some_and(|s| !valid_color(s))
                || m.tint.as_deref().is_some_and(|s| !valid_color(s))
                || m.emissive.as_deref().is_some_and(|s| !valid_color(s))
                || ![
                    m.roughness,
                    m.metallic,
                    m.grain,
                    m.dust,
                    m.wear,
                    m.ao_strength,
                    m.alpha_cutoff.unwrap_or(0.),
                ]
                .into_iter()
                .all(|x| (0.0..=1.0).contains(&x))
                || !(0.0..=32.).contains(&m.normal_scale)
                || !(64..=2048).contains(&m.resolution)
                || !m.resolution.is_power_of_two()
            {
                return Err(format!(
                    "E002 material '{name}' needs a valid name, #RRGGBB, factors within 0..1, normal_scale 0..32 and power-of-two resolution 64..2048"
                ));
            }
            if asset.parts.iter().any(|p| p.uses_material(name)) {
                active.push((name, m));
            }
        }
        Ok(active)
    }
    pub fn lod(&self, lod: u8) -> Result<Scene> {
        self.assemble(lod, None)
    }
    fn assemble(&self, lod: u8, cache: Option<&mut cache::Generation>) -> Result<Scene> {
        if let Some(target) = self.asset.silhouette
            && lod == 0
        {
            require(
                target.0.is_finite() && target.0 > 0. && target.1.is_finite() && target.1 > 0.,
                "silhouette needs [positive error in pixels, positive pixels per metre]",
            )?;
            require(
                target.2.is_none_or(Vec3::is_finite),
                "silhouette eye must be finite",
            )?;
            let reference =
                if target.2.is_some() || self.asset.parts.iter().any(|p| p.band.is_some()) {
                    Some(self.tessellate(lod, None, &BTreeMap::new())?)
                } else {
                    None
                };
            let adaptive: Vec<_> = self
                .asset
                .parts
                .iter()
                .filter_map(|p| {
                    target
                        .segments(p, reference.as_ref())
                        .map(|(n, r)| (&p.id, n, r))
                })
                .collect();
            let mut counts: BTreeMap<_, _> = adaptive
                .iter()
                .map(|(id, n, _)| ((*id).clone(), *n))
                .collect();
            // Projected size may depend on other parts in the preliminary pass.
            let mut scene =
                self.tessellate(lod, if reference.is_some() { None } else { cache }, &counts)?;
            if let Some(limit) = self.asset.triangle_budget {
                for _ in 0..4 {
                    if scene.triangles <= limit {
                        break;
                    }
                    let scale = (limit as f32 / scene.triangles as f32).sqrt().min(0.9);
                    let mut changed = false;
                    for v in counts.values_mut() {
                        let next = ((*v as f32 * scale) as usize / 4 * 4).max(12);
                        changed |= next < *v;
                        *v = next;
                    }
                    if !changed {
                        break;
                    }
                    scene = self.tessellate(lod, None, &counts)?;
                }
            }
            let mut misses = 0;
            let mut examples = Vec::new();
            for (id, _, px) in &adaptive {
                let segments = counts[*id];
                let error = px * (1. - (PI / segments as f32).cos());
                if error > target.0 + 1e-5 {
                    misses += 1;
                    if examples.len() < 6 {
                        examples.push(json!({"part":id,"segments":segments,"error_px":error}));
                    }
                }
            }
            if misses > 0 {
                scene.warnings.push(format!("W318 {misses} silhouette targets missed at segment or triangle limit. Inspect silhouette checks"));
            }
            scene.checks.push(json!({"silhouette":{"target_px":target.0,"eye":target.2,"scale":target.1,"scale_unit":if target.2.is_some(){"focal_px"}else{"pixels_per_metre"},"tested":adaptive.len(),"missed":misses,"examples":examples}}));
            return Ok(scene);
        }
        let Some(width) = self.asset.visibility_lod else {
            return self.tessellate(lod, cache, &BTreeMap::new());
        };
        require(
            (64..=1536).contains(&width),
            "visibility_lod width must be 64..1536 pixels",
        )?;
        // Only cache the ordinary coarse scene. Any edit can change the
        // visibility (and thus the sampling) of an unrelated declaration.
        let mut scene = self.tessellate(lod, cache, &BTreeMap::new())?;
        if lod == 0 {
            return Ok(scene);
        }
        let width = (width >> (lod - 1)).max(64);
        let before = scene.triangles;
        let counts = crate::review::allocation(self.asset, &scene, lod, width)?;
        if !counts.is_empty() {
            scene = self.tessellate(lod, None, &counts)?;
        }
        scene
            .checks
            .push(json!({"visibility_lod":{"width":width,"before":before,
            "after":scene.triangles,"resampled":counts.len()}}));
        Ok(scene)
    }
    fn tessellate(
        &self,
        lod: u8,
        mut cache: Option<&mut cache::Generation>,
        counts: &BTreeMap<String, usize>,
    ) -> Result<Scene> {
        let asset = self.asset;
        require(
            lod <= 2 && (12..=192).contains(&asset.segments),
            "use LOD 0..2 and segments 12..192",
        )?;
        require(
            valid_name(&asset.name),
            "asset name must contain only letters, numbers, - or _",
        )?;
        let mut scene = Scene {
            joins: vec![],
            textures: self.textures.clone(),
            parts: BTreeMap::new(),
            warnings: vec![],
            triangles: 0,
            checks: vec![],
            groups: vec![],
        };
        let mut ids = BTreeSet::new();
        let mut pending = Vec::new();
        for p in &asset.parts {
            if p.radial.is_some() {
                require(
                    p.joint.is_none() && p.access.is_none() && p.reach.is_none(),
                    "use individual instances or review selectors for radial fit checks",
                )?;
            }
            if let Some(s) = &p.slide {
                s.validate().map_err(|e| format!("{}: {e}", p.id))?;
                require(
                    p.spin.is_none()
                        && p.hinge.is_none()
                        && p.behind.is_none()
                        && p.radial.is_none()
                        && !matches!(
                            p.form,
                            Form::Pipe { .. } | Form::Bridge(_) | Form::Blend(_) | Form::PrintOn(_)
                        ),
                    "slide requires a single rigid root without spin or hinge",
                )?;
            }
            if let Some(h) = &p.hinge {
                h.validate().map_err(|e| {
                    format!("{} {}: {e}", p.source.as_deref().unwrap_or("part"), p.id)
                })?;
                require(
                    p.spin.is_none()
                        && p.behind.is_none()
                        && !matches!(
                            &p.form,
                            Form::Pipe { .. } | Form::Bridge(_) | Form::Blend(_)
                        ),
                    "hinge requires a rigid part without spin or rear mount",
                )?;
            }
            if p.spin
                .is_some_and(|rpm| !(0.001..=100000.).contains(&rpm.abs()))
            {
                return Err(format!(
                    "{} {}: spin speed must be ±0.001..100000 rpm",
                    p.source.as_deref().unwrap_or("part"),
                    p.id
                ));
            }
            if !valid_name(&p.id) || !ids.insert(p.id.clone()) {
                return Err(format!("E003 invalid or duplicate id '{}'", p.id));
            }
            for id in p.generated_ids()? {
                if !ids.insert(id.clone()) {
                    return Err(format!("E003 duplicate generated id '{id}' on {}", p.id));
                }
            }
            if let Some(alt) = &p.lod_material
                && (!(1..=2).contains(&alt.from_lod)
                    || !asset.materials.contains_key(&alt.material))
            {
                return Err(format!(
                    "E004 {}: lod_material needs an existing material and from_lod 1 or 2",
                    p.id
                ));
            }
            if !asset.materials.contains_key(&p.material) {
                return Err(format!("E004 {}: unknown material '{}'", p.id, p.material));
            }
            if matches!(p.form, Form::PrintOn(_)) {
                let mat = &asset.materials[&p.material];
                require(
                    mat.alpha_cutoff.is_some_and(|cut| cut > 0.)
                        && mat.tile.is_none()
                        && mat.orientation == 0.
                        && p.lod_material.is_none(),
                    "print_on needs an untiled alpha-masked material. Chain .label or .decal, or supply a transparent ink mask with alpha_cutoff",
                )?;
            }
            let bake = p.behind.as_ref().is_some_and(|m| m.bake);
            if bake && !p.detail {
                return Err(format!(
                    "E423 {}: use .detail() on a mount with bake=true",
                    p.id
                ));
            }
            if lod < 2 || !p.detail || bake {
                pending.push(p)
            }
        }
        require(!pending.is_empty(), "provide at least one retained part")?;
        let mut active = BTreeSet::new();
        for p in &pending {
            active.insert(p.id.clone());
            active.extend(p.generated_ids()?);
        }
        let n = (asset.segments >> lod).max(12);
        let mut consumed = BTreeSet::new();
        // A small bounded table captures runs of identical placed geometry
        // without using float hashes or sharing between different compiles.
        let mut prototypes: std::collections::VecDeque<(&Part, usize, Arc<Mesh>)> =
            Default::default();
        while !pending.is_empty() {
            let mut blocked = Vec::new();
            let before = pending.len();
            for p in pending {
                let mut ready = true;
                let mut refs = dependencies(p)
                    .into_iter()
                    .map(|r| split(r).map(|(name, _)| (name, false)))
                    .collect::<Result<Vec<_>>>()?;
                if let Form::Reflect(plane) = &p.form {
                    refs.push((&plane.source, false));
                    if let Some(ref anchor) = plane.anchor {
                        refs.push((split(anchor)?.0, false))
                    }
                }
                if let Some(mount) = &p.behind {
                    refs.push((&mount.cover, false));
                }
                if let Form::Blend(blend) = &p.form {
                    refs.extend(blend.parts.iter().map(|s| (s.as_str(), true)));
                }
                for op in &p.modifiers {
                    refs.extend(op.dependencies().map(|name| (name, false)));
                }
                for &(name, group) in &refs {
                    if !(scene.parts.contains_key(name)
                        || group && scene.parts.contains_key(&format!("{name}[0]")))
                    {
                        let root = name.split('[').next().unwrap();
                        if !active.contains(root) {
                            return Err(format!(
                                "E102 {}: missing dependency '{name}'. Check spelling or detail flags",
                                p.id
                            ));
                        }
                        ready = false;
                    }
                }
                if ready {
                    // The receiver uses its final LOD chart, but capture the
                    // full-resolution insert before discarding its geometry.
                    let capture = lod == 2 && p.behind.as_ref().is_some_and(|m| m.bake);
                    // Construction solids must be consumed even on a cache hit.
                    // Keep them available for other users until every part is solved.
                    for &(name, group) in &refs {
                        if group {
                            consumed.extend(
                                instances(&scene, name)
                                    .into_iter()
                                    .map(|(id, _)| id.clone()),
                            );
                        }
                    }
                    let segments = if let Some([error, scale]) = p.sampling {
                        require(
                            error.is_finite() && error > 0. && scale.is_finite() && scale > 0.,
                            "sampling needs positive error_px and px_per_m",
                        )?;
                        let (sides, radius) = crate::assembly::Silhouette(error, scale, None)
                            .segments(p, None)
                            .ok_or("sampling requires a round form without explicit sides")?;
                        if !radius.is_finite()
                            || radius * (1. - (PI / sides as f32).cos()) > error + 1e-5
                        {
                            return Err(format!("{} sampling exceeds the 192 segment limit", p.id));
                        }
                        // A global silhouette or stricter local target can only increase detail.
                        let local = if capture {
                            sides
                        } else {
                            (sides >> lod).max(12)
                        };
                        counts.get(&p.id).copied().unwrap_or(0).max(local)
                    } else if capture {
                        asset.segments
                    } else {
                        counts.get(&p.id).copied().unwrap_or(n)
                    };
                    let share = p.between.is_none()
                        && p.rigid.is_none()
                        && p.band.is_none()
                        && p.modifiers.is_empty()
                        && p.pockets.is_empty()
                        && p.edge_fillet.is_none()
                        && p.behind.is_none()
                        && p.radial.is_none()
                        && p.regions.is_empty()
                        && p.returns.is_empty()
                        && p.split.is_none()
                        && matches!(
                            p.form,
                            Form::Box { .. }
                                | Form::Cylinder { .. }
                                | Form::Ring { .. }
                                | Form::Loft { .. }
                                | Form::Revolve { .. }
                                | Form::Ellipsoid { .. }
                                | Form::Extrude { .. }
                                | Form::Plate(_)
                                | Form::ProfileLoft(_)
                                | Form::Reflect(_)
                        );
                    let shared = share
                        .then(|| {
                            prototypes
                                .iter()
                                .rev()
                                .find(|(q, k, _)| {
                                    *k == segments
                                        && p.material == q.material
                                        && p.lod_material == q.lod_material
                                        && p.shading == q.shading
                                        && p.uv == q.uv
                                        && match (&p.form, &q.form) {
                                            // A plane's origin and orientation only affect the
                                            // instance frame. The local mirror is keyed by axis.
                                            (Form::Reflect(a), Form::Reflect(b)) => {
                                                a.axis == b.axis
                                                    && Arc::ptr_eq(
                                                        &scene.parts[&a.source].mesh,
                                                        &scene.parts[&b.source].mesh,
                                                    )
                                            }
                                            _ => p.form == q.form,
                                        }
                                })
                                .map(|(_, _, mesh)| mesh.clone())
                        })
                        .flatten();
                    let build_part = |scene: &mut Scene, refresh: &[usize]| {
                        insert(
                            scene,
                            p,
                            segments,
                            if capture { 0 } else { lod as usize },
                            asset.lightmap,
                            shared.clone(),
                            refresh,
                        )
                    };
                    match cache.as_deref_mut() {
                        Some(c) => c.insert(&mut scene, p, &refs, build_part),
                        None => build_part(&mut scene, &[]),
                    }
                    .map_err(|e| {
                        format!("{} {}: {e}", p.source.as_deref().unwrap_or("part"), p.id)
                    })?;
                    if share {
                        // Canonicalize cache hits too, including a member moved
                        // from a previous prototype group by an incremental edit.
                        let current = scene.parts.get_mut(&p.id).unwrap();
                        if let Some(mesh) = shared {
                            current.mesh = mesh;
                        } else {
                            if prototypes.len() == 128 {
                                prototypes.pop_front();
                            }
                            prototypes.push_back((p, segments, current.mesh.clone()));
                        }
                    }
                } else {
                    blocked.push(p)
                }
            }
            if before == blocked.len() {
                let names = blocked
                    .iter()
                    .map(|p| p.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                return Err(format!(
                    "E103 cycle or invalid radial reference among {names}. Break the cycle or use a valid zero-based index"
                ));
            }
            pending = blocked;
        }
        if lod == 2 {
            crate::bake::bake_mounts(
                asset,
                &mut scene,
                cache.as_deref_mut().map(cache::Generation::bake_inputs),
            )?;
            for p in &asset.parts {
                if p.behind.as_ref().is_some_and(|m| m.bake) {
                    let part = scene
                        .parts
                        .remove(&p.id)
                        .ok_or("E423 missing detail for baking")?;
                    scene.triangles -= part.mesh.triangles.len();
                    if scene
                        .parts
                        .values()
                        .any(|other| other.parent.as_deref() == Some(&p.id))
                    {
                        return Err(format!(
                            "E423 {}: retained child needs a retained parent. Mark the child as detail",
                            p.id
                        ));
                    }
                }
            }
        }
        crate::review::validate_inline(asset)?;
        if lod == 0 && !asset.sectors.is_empty() {
            let counts = crate::world::validate(asset, &scene)?;
            scene.checks.push(json!({"sectors":counts}));
        }
        for rule in &asset.topology {
            let instance = scene
                .parts
                .get(&rule.part)
                .ok_or_else(|| format!("E401 topology unknown part '{}'", rule.part))?;
            scene.checks.push(instance.mesh.topology(rule)?);
        }
        for c in &asset.checks {
            require(
                c.distance >= 0. && c.tolerance >= 0.,
                "distance and tolerance must be nonnegative",
            )?;
            if let Some(seam) = crate::diagnostics::edge_check(&scene, c)? {
                scene.checks.push(seam);
                continue;
            }
            let actual = scene.anchor(&c.from)?.p.distance(scene.anchor(&c.to)?.p);
            if (actual - c.distance).abs() > c.tolerance {
                return Err(format!(
                    "E401 {} to {}: measured {:.3} mm, expected {:.3} ± {:.3} mm. Adjust offset or attachment",
                    c.from,
                    c.to,
                    actual * 1000.,
                    c.distance * 1000.,
                    c.tolerance * 1000.
                ));
            }
            scene.checks.push(scene.measure(&c.from, &c.to)?)
        }
        // Keep construction geometry available until all constraints and forward
        // references resolve. Reparent retained children in world coordinates.
        for id in &consumed {
            if let Some(input) = scene.parts.remove(id) {
                scene.triangles -= input.mesh.triangles.len();
            }
        }
        for part in scene.parts.values_mut() {
            if part.parent.as_ref().is_some_and(|id| consumed.contains(id)) {
                part.parent = None
            }
        }
        if let Some(b) = asset.triangle_budget
            && scene.triangles > b
        {
            scene.warnings.push(format!(
                "W402 {} triangles exceed budget {b}. Reduce segments or use a coarser LOD",
                scene.triangles
            ))
        }
        for joint in &mut scene.joins {
            joint.sample_base(asset);
        }
        for (joint, seam) in scene.joins.iter().zip(scene.seams()) {
            if let Some(warning) = joint.verify(&seam)? {
                scene.warnings.push(warning);
            }
            if seam["status"] != "complete" {
                scene.warnings.push(format!("W404 {} to {} seam {}. Inspect unmatched spans {} and the gap in the build report",
                    seam["from"],seam["to"],seam["status"],seam["unmatched_spans"]));
            }
        }
        scene.groups = match cache {
            Some(c) => crate::contact::groups(&scene.parts, &mut c.trees),
            None => crate::contact::groups(&scene.parts, &mut Default::default()),
        };
        // A specified clearance intentionally separates an insert from the host.
        // Keep all physical groups in the report. Warn about gaps only between
        // assemblies that have no declared fit relationship.
        if scene.groups.len() > 1 {
            let mut labels = std::collections::BTreeMap::new();
            for (i, group) in scene.groups.iter().enumerate() {
                for name in group {
                    labels.insert(name.as_str(), i);
                }
            }
            for (name, instance) in &scene.parts {
                if let Some(parent) = instance.parent.as_deref()
                    && (!instance.mesh.perimeter.is_empty()
                        || !scene.parts[parent].mesh.inner.is_empty()
                            && asset
                                .parts
                                .iter()
                                .any(|p| p.id == *name && p.behind.is_some())
                        || asset
                            .parts
                            .iter()
                            .any(|p| p.split.as_ref().is_some_and(|s| s.name == *name)))
                {
                    let a = labels[name.as_str()];
                    let b = labels[parent];
                    if a != b {
                        for i in labels.values_mut() {
                            if *i == a {
                                *i = b;
                            }
                        }
                    }
                }
            }
            let mut seen = BTreeSet::new();
            let groups = scene
                .groups
                .iter()
                .filter(|g| seen.insert(labels[g[0].as_str()]))
                .collect::<Vec<_>>();
            if groups.len() > 1 {
                let sample = groups
                    .iter()
                    .skip(1)
                    .take(4)
                    .map(|g| g[0].as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                scene.warnings.push(format!("W403 {} separate surface groups. Check offsets near {sample}. Use inspect for all contact_groups",groups.len()))
            }
        }
        crate::texture::weather::apply(&mut scene, asset)?;
        crate::appearance::apply(&mut scene, asset)?;
        Ok(scene)
    }
}
