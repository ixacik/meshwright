//! Keep generated parts in the regular assembly and constraint graph. Region
//! coordinates are design coordinates, never a texture or triangle address.
use crate::{
    Frame, Instance, Mesh, Result, Scene,
    geometry::require,
    regions::{self, Region},
    solve::valid_name,
    spec::{Asset, Form, Mount, Part, Uv},
};
use glam::{Vec2, Vec3};
use serde_json::{Value, json};
use std::sync::Arc;

impl Region {
    fn components<'a>(&'a self, host: &'a str) -> impl Iterator<Item = (&'static str, &'a str)> {
        let panel = self.gap.map(|_| host);
        let cover = self.cover.as_deref().or(panel);
        [
            ("rim", self.rim.as_deref().or(panel)),
            ("wall", self.wall.as_deref()),
            ("return", self.gap.and(cover)),
            ("seal", self.seal.as_deref()),
            ("floor", self.floor.as_deref()),
            ("cover", cover),
        ]
        .into_iter()
        .filter_map(|(k, m)| Some((k, m?)))
    }
    fn host_uv(&self, q: Vec2) -> Vec2 {
        let [lo, hi] = self.domain();
        lo + (hi - lo) * q
    }
}

impl Part {
    pub(crate) fn uses_material(&self, name: &str) -> bool {
        self.material == name
            || self
                .pockets
                .iter()
                .any(|q| q.cover.as_deref() == Some(name) || q.liner.as_deref() == Some(name))
            || self
                .lod_material
                .as_ref()
                .is_some_and(|lod| lod.material == name)
            || self.split.as_ref().and_then(|s| s.material.as_deref()) == Some(name)
            || self
                .returns
                .iter()
                .any(|e| e.liner.as_deref() == Some(name) || e.material.as_deref() == Some(name))
            || self.regions.iter().any(|r| {
                r.louvers.as_ref().is_some_and(|bank| {
                    bank.material == name || bank.mounts.as_deref() == Some(name)
                }) || r.baked.as_deref() == Some(name)
                    || r.components(&self.material).any(|(_, m)| m == name)
            })
    }
    pub(crate) fn generated_ids(&self) -> Result<Vec<String>> {
        let mut ids = Vec::new();
        require(self.pockets.len() <= 64, "at most 64 pockets per solid")?;
        for (i, pocket) in self.pockets.iter().enumerate() {
            require(
                valid_name(&pocket.name)
                    && !self.pockets[..i].iter().any(|q| q.name == pocket.name),
                "each pocket needs a distinct valid name",
            )?;
            ids.extend(pocket.generated(&self.id));
        }
        require(
            self.returns.len() <= 64 && (self.returns.is_empty() || self.split.is_none()),
            "use at most 64 edge returns on an unsplit grid",
        )?;
        for (i, e) in self.returns.iter().enumerate() {
            require(valid_name(&e.name), "return_edge needs a valid name")?;
            require(
                !self.returns[..i]
                    .iter()
                    .any(|r| r.edge == e.edge && r.span[0] < e.span[1] && e.span[0] < r.span[1]),
                "return_edge spans cannot overlap on one boundary",
            )?;
            ids.push(format!("{}_return", e.name));
            if e.liner.is_some() {
                ids.push(format!("{}_liner", e.name));
            }
            if e.floor_height.is_some() {
                ids.push(format!("{}_back", e.name));
            }
        }
        if let Some(s) = &self.split {
            require(valid_name(&s.name), "split needs a valid part name")?;
            ids.push(s.name.clone());
        }
        require(self.regions.len() <= 64, "at most 64 regions per part")?;
        for (i, r) in self.regions.iter().enumerate() {
            if !valid_name(&r.name) || self.regions[..i].iter().any(|other| other.name == r.name) {
                return Err(format!(
                    "E003 {}: invalid or duplicate region '{}'",
                    self.id, r.name
                ));
            }
            if let Some(bank) = &r.louvers {
                ids.extend(bank.ids(&r.name)?);
            }
            if r.baked.is_some() && r.floor.is_none() {
                return Err(format!("E004 region '{}': baked requires a floor", r.name));
            }
            ids.extend(
                r.components(&self.material)
                    .map(|(suffix, _)| format!("{}_{suffix}", r.name)),
            );
        }
        Ok(ids)
    }
}

pub(crate) fn edge(p: &Instance, key: &str) -> Result<Frame> {
    let points = &p.mesh.perimeter;
    let err = "E109 use edge(t) on a generated region component or edge return with t in [0,1]";
    let t = key.trim().parse::<f32>().map_err(|_| err)?;
    if !(0. ..=1.).contains(&t) || points.len() < 2 {
        return Err(err.into());
    }
    let edges = points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .take(points.len() - usize::from(p.mesh.open_perimeter));
    let mut left = t * edges.clone().map(|(a, b)| a.0.distance(b.0)).sum::<f32>();
    for (&(a, n), &(b, m)) in edges {
        let d = a.distance(b);
        if left <= d && d > 0. {
            return Ok(p
                .frame
                .surface(a.lerp(b, left / d), n.lerp(m, left / d).normalize()));
        }
        left -= d;
    }
    let &(v, n) = if p.mesh.open_perimeter {
        points.last().unwrap()
    } else {
        &points[0]
    };
    Ok(p.frame.surface(v, n))
}

pub(crate) fn insert(
    scene: &mut Scene,
    p: &Part,
    n: usize,
    lod: usize,
    lightmap: Option<usize>,
    frame: Frame,
    refresh: &[usize],
) -> Result<()> {
    require(
        p.modifiers.is_empty() && p.behind.is_none() && p.radial.is_none(),
        "use patch sculpting before a region or split. Post-cut deformation, radial copies and behind on the host are ambiguous",
    )?;
    require(
        frame.p.is_finite()
            && frame.q.is_finite()
            && p.spin.is_none_or(|v| (0.001..=100000.).contains(&v.abs())),
        "invalid host transform or spin",
    )?;
    let grid;
    let (rows, back, normal) = match &p.form {
        Form::Panel {
            edge_radius: Some(_),
            ..
        }
        | Form::Panel {
            edge_steps: Some(_),
            ..
        } => {
            return Err(
                "E420 panel edge_radius cannot be combined with a region, return or split".into(),
            );
        }
        Form::Panel {
            rows,
            back,
            openings,
            tolerance,
            ..
        } if openings.is_empty() && tolerance.is_none() => (rows, *back, false),
        Form::Patch(patch)
            if patch.openings.is_empty() && (p.split.is_none() || patch.joins.is_empty()) =>
        {
            grid = crate::patch::sample(patch, n, lod, scene)?;
            (&grid, patch.back, patch.normal_offset)
        }
        _ => {
            return Err("E420 region or split needs a patch or panel without legacy openings or whole-row panel tolerance. Keep independent joins off split hosts".into());
        }
    };
    let fitted = regions::fit_panes(&p.regions, rows, back)?;
    let rows = fitted.as_ref().map_or(rows, |f| &f.rows);
    // At the two unrolled shoulders, separately closed meshes have
    // one-sided face averages. Use the same design derivative on both
    // sides of each coincident rail so highlights cross it smoothly.
    let key = |point: Vec3| point.to_array().map(f32::to_bits);
    let mut shoulders = std::collections::HashMap::new();
    for r in p.regions.iter().filter(|r| r.gap.is_some()) {
        for inset in [0., r.inset(back.length())] {
            for uv in regions::perimeter(r, rows, back, inset)? {
                let (point, n) = regions::sample(rows, back, uv);
                shoulders.insert(key(point), n);
            }
        }
    }
    let put = |scene: &mut Scene, name: &str, mut mesh: Mesh, mat: &str, uv: &Uv| -> Result<()> {
        let host = name == p.id;
        if mesh.grid_size.is_some() && (host || p.split.as_ref().is_some_and(|s| s.name == name)) {
            crate::adaptive::simplify(&mut mesh, &p.form, lod)?;
        }
        let textures = scene
            .textures
            .get(mat)
            .ok_or_else(|| format!("E004 {name}: unknown material '{mat}'"))?;
        mesh.finish_shaded(55., p.shading)
            .map_err(|e| format!("{name}: {e}"))?;

        let auto = p.shading == crate::spec::Shading::Auto;
        if auto && matches!(p.form, Form::Panel { .. }) {
            crate::adaptive::shade(&mut mesh);
        }
        if auto && !shoulders.is_empty() {
            for (i, t) in mesh.triangles.iter().enumerate() {
                if mesh.charts[i] != 0 {
                    continue;
                }
                for (&k, n) in t.iter().zip(&mut mesh.normals[i]) {
                    if let Some(&target) = shoulders.get(&key(mesh.points[k]))
                        && n.dot(target) > 0.9
                    {
                        *n = target;
                    }
                }
            }
        }
        if host {
            // A shallow return wall can enter the angle-weighted normal fan
            // of a trimmed boundary. Use the original skin's derivative
            // along the perimeter, before matching a neighboring surface.
            for (i, &chart) in mesh.charts.iter().enumerate() {
                if !auto || chart != 0 {
                    continue;
                }
                for (q, n) in mesh.wrapped[i].into_iter().zip(&mut mesh.normals[i]) {
                    if q.min_element() == 0. || q.max_element() == 1. {
                        *n = regions::sample(rows, back, q).1;
                    }
                }
            }
            crate::patch::shade(p, &mut mesh, scene)?;
        }
        if textures.tile.is_some() {
            if mesh.open_perimeter && mesh.grid_size.is_none() {
                mesh.metric_sweep(0);
            } else if mesh.grid_size.is_some() && !mesh.open_perimeter {
                mesh.metric_sweep(2);
            }
        }
        mesh.classify_thin();
        mesh.report_thin(name, &mut scene.warnings);
        mesh.retain_surface();
        textures
            .map_mesh(&mut mesh, uv, lightmap)
            .map_err(|e| format!("{name}: {e}"))?;
        scene.triangles += mesh.triangles.len();
        require(scene.triangles <= 3_000_000, "scene exceeds 3M triangles")?;
        let parent = if host {
            p.on.as_ref()
                .and_then(|s| s.split_once('.'))
                .map(|(id, _)| id.to_owned())
        } else {
            Some(p.id.clone())
        };
        scene.parts.insert(
            name.to_owned(),
            Instance {
                frame,
                mesh: Arc::new(mesh),
                material: mat.to_owned(),
                route: vec![],
                source: p.source.clone(),
                quality: p.quality,
                parent,
                spin: p.spin.filter(|_| host),
                collision: p.collision.filter(|_| host),
            },
        );
        Ok(())
    };
    let fit_bank = |scene: &mut Scene, r: &Region| {
        r.louvers
            .as_ref()
            .ok_or("missing bank")?
            .fit(r, rows, back, lod, |name, mesh, mat| {
                put(scene, name, mesh, mat, &Uv::default())
            })
            .map_err(|e| format!("E426 {} louvers: {e}", r.name))
    };
    if !refresh.is_empty() {
        for &idx in refresh {
            let r = &p.regions[idx];
            let mut metrics = fit_bank(scene, r)?;
            r.louvers
                .as_ref()
                .ok_or("missing bank")?
                .verify(r, scene, &mut metrics)?;
            let check = scene
                .checks
                .iter_mut()
                .rev()
                .find(|c| c["host"] == p.id && c["region"] == r.name)
                .ok_or("missing cached region")?;
            check["louvers"] = metrics;
        }
        return Ok(());
    }
    let mut result = regions::build_with_width(
        rows,
        back,
        normal,
        &p.regions,
        p.split.as_ref().map(|s| s.gap),
        p.split.as_ref().and_then(|s| s.width),
    )?;
    let host_material = p
        .lod_material
        .as_ref()
        .filter(|l| lod >= l.from_lod as usize)
        .map_or(p.material.as_str(), |l| l.material.as_str());
    put(scene, &p.id, result.host, host_material, &p.uv)?;
    for e in &p.returns {
        let (lip, liner, backing) = e
            .build(rows, back, normal)
            .map_err(|error| format!("return_edge '{}': {error}", e.name))?;
        let stations = lip.perimeter.len();
        let radial = e.check_tyre(back.normalize(), &lip, liner.as_ref(), backing.as_ref())?;
        put(
            scene,
            &format!("{}_return", e.name),
            lip,
            e.material.as_deref().unwrap_or(host_material),
            &Uv::default(),
        )?;
        if let (Some(mesh), Some(mat)) = (liner, e.liner.as_deref()) {
            put(
                scene,
                &format!("{}_liner", e.name),
                mesh,
                mat,
                &Uv::default(),
            )?;
        }
        if let (Some(mesh), Some(mat)) = (backing, e.liner.as_deref()) {
            put(
                scene,
                &format!("{}_back", e.name),
                mesh,
                mat,
                &Uv::default(),
            )?;
        }
        let mut check = json!({"host":p.id,"return_edge":e.name,"edge":e.edge,"span":e.span,
            "stations":stations,"depth_mm":1000.*e.depth,"liner_length_mm":1000.*e.length,"relief_mm":1000.*e.clearance});
        if let Some((_, _, _, margin)) = e.tyre {
            check["required_tyre_margin_mm"] = json!(1000. * margin);
            check["radial_margin_in_padded_width_mm"] = json!(radial.map(|d| 1000. * d));
        }
        scene.checks.push(check);
    }
    if let (Some(s), Some(right)) = (&p.split, result.right) {
        put(
            scene,
            &s.name,
            right,
            s.material.as_deref().unwrap_or(host_material),
            &p.uv,
        )?;
    }
    let mut metric = None;
    for r in &p.regions {
        let mut check = json!({"region":r.name,"host":p.id,"method":"sampled on the untrimmed host and generated shells","depth_mm":1000.*r.depth});
        if let Some(report) = fitted.as_ref().and_then(|f| f.reports.get(&r.name)) {
            check["pane"] = report.clone();
        }
        if let Some(cover) = result.parts.get(&format!("{}_cover", r.name)) {
            measure(
                r,
                rows,
                back,
                cover,
                result
                    .parts
                    .get(&format!("{}_seal", r.name))
                    .filter(|_| r.gap.is_none()),
                &mut check,
            )?;
        }
        if let Some(gap) = r.gap {
            check["target_gap_mm"] = json!(1000. * gap);
            let a = regions::perimeter(r, rows, back, back.length() + r.edge_radius)?;
            let b = regions::perimeter(r, rows, back, back.length() + r.edge_radius + gap)?;
            let mut range = [f32::INFINITY, 0_f32];
            for i in 0..a.len() {
                let at = |q| regions::sample(rows, back, q).0;
                let tangent = (at(a[(i + 1) % a.len()]) - at(a[i])).normalize_or_zero();
                let d = (at(b[i]) - at(a[i])).cross(tangent).length() * 1000.;
                range = [range[0].min(d), range[1].max(d)];
            }
            check["sampled_gap_mm"] = json!(range);
            check["backed"] = json!(r.seal.is_some());
        }
        if r.louvers.is_some() {
            check["louvers"] = fit_bank(scene, r)?;
        }
        for (kind, mut mat) in r.components(host_material) {
            let name = format!("{}_{kind}", r.name);
            let mut mesh = result
                .parts
                .remove(&name)
                .ok_or_else(|| format!("E420 missing generated component '{name}'"))?;
            let (inset, drop) = match kind {
                "cover" => {
                    mesh.inner = mesh
                        .triangles
                        .iter()
                        .zip(&mesh.charts)
                        .filter_map(|(t, &chart)| (chart == 1).then_some(*t))
                        .collect();
                    (r.inset(back.length()), -r.flush)
                }
                "floor" => {
                    if lod == 2 {
                        mat = r.baked.as_deref().unwrap_or(mat)
                    }
                    (0., r.depth)
                }
                "seal" if r.gap.is_some() => (0., r.depth),
                "return" => (r.inset(back.length()), 0.),
                "seal" => (r.lip, 0.0001_f32.min(back.length() * 0.1)),
                "wall" if r.rim.is_some() => (0., back.length()),
                _ => (0., 0.),
            };
            mesh.perimeter = regions::perimeter(r, rows, back, inset)?
                .into_iter()
                .map(|uv| {
                    let (p, n) = regions::sample(rows, back, uv);
                    (p - n * drop, n)
                })
                .collect();
            if scene.textures.get(mat).is_some_and(|t| t.tile.is_some()) {
                let charts = if matches!(kind, "floor" | "cover") {
                    2
                } else {
                    1
                };
                let grid = metric.get_or_insert_with(|| crate::panel::metric(rows));
                mesh.metric_skin(grid, rows[0].len(), r.domain(), charts);
                mesh.metric_sweep(charts);
            }
            put(scene, &name, mesh, mat, &Uv::default())?;
        }
        if let Some(bank) = &r.louvers {
            bank.verify(r, scene, &mut check["louvers"])?;
        }
        scene.checks.push(check);
    }

    Ok(())
}

fn measure(
    r: &Region,
    rows: &[Vec<Vec3>],
    back: Vec3,
    cover: &Mesh,
    seal: Option<&Mesh>,
    record: &mut Value,
) -> Result<()> {
    let mut lo = f32::INFINITY;
    let mut hi = -lo;
    let mut min_thickness = lo;
    let count = cover.points.len() / 2;
    let [lo_uv, hi_uv] = r.domain();
    let mut reflection = (0f32, Vec2::ZERO);
    let mut worst = 0f32;
    let mut at = Vec2::ZERO;
    for (i, t) in cover
        .triangles
        .iter()
        .enumerate()
        .filter(|(i, _)| cover.charts[*i] == 0)
    {
        let uv = cover.wrapped[i];
        let points = t.map(|k| cover.points[k]);
        for &k in t {
            min_thickness = min_thickness.min(cover.points[k].distance(cover.points[k + count]));
        }
        for weights in [
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::splat(1. / 3.),
            Vec3::new(0.5, 0.5, 0.),
            Vec3::new(0.5, 0., 0.5),
            Vec3::new(0., 0.5, 0.5),
        ] {
            let q = lo_uv
                + (hi_uv - lo_uv) * (uv[0] * weights.x + uv[1] * weights.y + uv[2] * weights.z);
            let (base, normal) = regions::sample(rows, back, q);
            let p = points[0] * weights.x + points[1] * weights.y + points[2] * weights.z;
            if r.pane.is_some() && weights == Vec3::splat(1. / 3.) {
                // Directional error of the actual faceted cover relative to
                // the continuous design normal at this triangle's centroid.
                let incident = back.normalize();
                let ray = |n: Vec3| incident - 2. * n.dot(incident) * n;
                let [a, b, c] = points;
                let actual = ray((b - a).cross(c - a).normalize_or_zero());
                let design = ray(normal);
                let angle = actual
                    .cross(design)
                    .length()
                    .atan2(actual.dot(design))
                    .to_degrees();
                if angle > reflection.0 {
                    reflection = (angle, q);
                }
            }
            let flush = (p - base).dot(normal);
            lo = lo.min(flush);
            hi = hi.max(flush);
            if (flush - r.flush).abs() > worst {
                worst = (flush - r.flush).abs();
                at = q;
            }
        }
    }
    require(
        min_thickness.is_finite() && min_thickness > 0.,
        "missing cover thickness",
    )?;
    if r.pane.is_some() {
        record["pane"]["max_facet_reflection_error_deg"] = json!(reflection.0);
        record["pane"]["worst_reflection_host_uv"] = json!(reflection.1);
    }
    record["signed_flush_mm"] = json!([1000. * lo, 1000. * hi]);
    record["max_deviation_mm"] = json!(1000. * worst);
    record["worst_host_uv"] = json!(at);
    record["min_thickness_mm"] = json!(1000. * min_thickness);
    if let Some(seal) = seal {
        let mut tris = seal
            .triangles
            .iter()
            .map(|t| t.map(|i| seal.points[i]))
            .collect::<Vec<_>>();
        let tree = crate::contact::Node::new(&mut tris, 0, |t| *t);
        let d = cover
            .points
            .iter()
            .fold(f32::INFINITY, |best, &p| {
                tree.nearest2(&tris, p, best, |t| *t)
            })
            .sqrt();
        record["seal_clearance_mm"] = json!(1000. * d);
        record["target_clearance_mm"] = json!(1000. * r.clearance);
    }
    Ok(())
}

// A rigid mount slides along one mounting axis. Intersect each projected
// insert triangle with the projected inner skin. The separation is affine
// inside each overlap, so its minimum is at a clipped polygon vertex.
#[derive(Clone, Copy)]
struct Face {
    tri: [Vec3; 3],
    lo: Vec2,
    hi: Vec2,
}
fn xz(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}
impl Face {
    fn new(tri: [Vec3; 3]) -> Self {
        let [a, b, c] = tri.map(xz);
        Self {
            tri,
            lo: a.min(b).min(c),
            hi: a.max(b).max(c),
        }
    }
    fn overlaps(&self, other: &Self) -> bool {
        self.lo.cmple(other.hi).all() && other.lo.cmple(self.hi).all()
    }
    fn clip(&self, other: &Self, sign: f32, best: &mut (f32, Vec3)) -> f32 {
        let [a, b, c] = self.tri;
        let normal = (b - a).cross(c - a);
        if normal.y.abs() < 1e-14 {
            return 0.;
        }
        let mut poly = [Vec3::ZERO; 8];
        poly[..3].copy_from_slice(&other.tri);
        let mut n = 3;
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let d = |p: Vec3| (v - u).cross(p - u).y * normal.y.signum();
            let from = poly;
            let mut last = from[n - 1];
            let mut dl = d(last);
            let mut end = 0;
            for &p in &from[..n] {
                let dp = d(p);
                if (dp < 0.) != (dl < 0.) {
                    poly[end] = last.lerp(p, dl / (dl - dp));
                    end += 1;
                }
                if dp >= 0. {
                    poly[end] = p;
                    end += 1;
                }
                last = p;
                dl = dp;
            }
            n = end;
            if n == 0 {
                return 0.;
            }
        }
        let mut area = 0.;
        let mut prev = poly[n - 1];
        for &p in &poly[..n] {
            let distance = sign * (a - p).dot(normal) / normal.y;
            if distance < best.0 {
                *best = (distance, p)
            }
            area += (prev - poly[0]).cross(p - poly[0]).y;
            prev = p;
        }
        area.abs()
    }
}

// Query only the secondary surface triangles that share the projected
// footprint. For the floor, reverse the separation so positive means clear.
fn clearance(mesh: &Mesh, insert: &[Vec3], mut shell: Vec<Face>, sign: f32) -> Option<(f32, Vec3)> {
    fn visit(
        tree: &crate::contact::Node,
        shell: &[Face],
        face: &Face,
        sign: f32,
        best: &mut (f32, Vec3),
    ) -> f64 {
        if xz(tree.lo).cmpgt(face.hi).any() || xz(tree.hi).cmplt(face.lo).any() {
            return 0.;
        }
        if let Some(children) = &tree.split {
            return children
                .iter()
                .map(|n| visit(n, shell, face, sign, best))
                .sum();
        }
        shell[tree.range.clone()]
            .iter()
            .filter(|s| s.overlaps(face))
            .map(|s| s.clip(face, sign, best) as f64)
            .sum()
    }
    if shell.is_empty() {
        return None;
    }
    let tree = crate::contact::Node::new(&mut shell, 0, |s| s.tri.map(|p| p.with_y(0.)));
    let mut best = (f32::INFINITY, Vec3::ZERO);
    let mut error = 0f64;
    let mut expected = 0f64;
    for t in &mesh.triangles {
        let face = Face::new(t.map(|k| insert[k]));
        let [a, b, c] = face.tri;
        let area = (b - a).cross(c - a).y.abs() as f64;
        let covered = visit(&tree, &shell, &face, sign, &mut best);
        expected += area;
        error += (area - covered).abs();
    }
    (best.0.is_finite() && error <= 1e-5 * expected.max(1e-10)).then_some(best)
}

pub(crate) fn seat(
    scene: &mut Scene,
    id: &str,
    mesh: &Mesh,
    m: &Mount,
    frame: &mut Frame,
    base: Frame,
    adjust: f32,
) -> Result<()> {
    if (m.samples.is_some() || m.ao_radius.is_some())
        && (!m.bake
            || !matches!(m.samples, None | Some(1 | 4 | 16))
            || m.ao_radius.is_some_and(|r| r < 0. || !r.is_finite()))
    {
        return Err(format!(
            "E423 {id}: bake options require bake=true, samples=1, 4 or 16 and nonnegative ao_radius"
        ));
    }
    let cover = &scene.parts[&m.cover];
    if let Some(aim) = m.aim {
        let target = aim
            .try_normalize()
            .ok_or_else(|| format!("E423 {id}: aim needs a finite nonzero world direction"))?;
        // Keep the seat's position and depth axis in cover space. Orient the
        // rigid assembly before measuring its projected footprint.
        frame.q = (glam::Quat::from_rotation_arc(Vec3::Y, target) * (base.q.conjugate() * frame.q))
            .normalize();
    }
    let inner = &cover.mesh.inner;
    require(
        !inner.is_empty() && m.clearance >= 0. && m.clearance.is_finite(),
        "behind requires a generated cover and nonnegative clearance",
    )?;
    let local = |v: Vec3| base.q.conjugate() * (v - base.p);
    let insert = mesh
        .points
        .iter()
        .map(|&p| local(frame.point(p)))
        .collect::<Vec<_>>();
    let bounds = insert
        .iter()
        .map(|&p| xz(p))
        .fold([Vec2::INFINITY, Vec2::NEG_INFINITY], |[a, b], p| {
            [a.min(p), b.max(p)]
        });
    let rect = Face {
        tri: [Vec3::ZERO; 3],
        lo: bounds[0],
        hi: bounds[1],
    };
    let points = cover
        .mesh
        .points
        .iter()
        .map(|&p| local(cover.frame.point(p)))
        .collect::<Vec<_>>();
    let shell = inner
        .iter()
        .map(|t| Face::new(t.map(|k| points[k])))
        .filter(|s| s.overlaps(&rect))
        .collect::<Vec<_>>();
    let Some(best) = clearance(mesh, &insert, shell, 1.) else {
        return Err(format!(
            "E421 {id}: footprint at {:?} extends beyond or folds under '{}'. Move the mount inside the outline or reduce its size",
            m.at.to_array(),
            m.cover
        ));
    };
    let shift = best.0 - m.clearance + adjust;
    frame.p += base.normal() * shift;
    let gap = best.0 - shift;
    let world = base.point(best.1 + Vec3::Y * shift);
    let mut check = json!({"part":id,"behind":m.cover,"at":m.at,"side":"inside","method":"projected triangle clearance along mounting normal","axis":base.normal(),"world":world,"signed_clearance_mm":1000.*gap,"required_mm":m.clearance*1000.,"penetration_mm":(-gap*1000.).max(0.)});
    if m.aim.is_some() {
        check["aim"] = json!(frame.normal());
    }
    if gap < m.clearance - 1e-6 {
        check["side"] = json!(if gap < 0. {
            "crosses inner surface"
        } else {
            "insufficient clearance"
        });
        return Err(format!(
            "E422 {id} behind {} at {:?}, world {:?}: signed inner clearance {:.3} mm, required {:.3} mm, penetration {:.3} mm. Remove the outward offset or move the insert deeper\nFit: {check}",
            m.cover,
            m.at.to_array(),
            world.to_array(),
            gap * 1000.,
            m.clearance * 1000.,
            (-gap * 1000.).max(0.)
        ));
    }
    if let Some(region) = m.cover.strip_suffix("_cover")
        && let Some(floor) = scene.parts.get(&format!("{region}_floor"))
        && floor.parent == cover.parent
        && !floor.mesh.perimeter.is_empty()
    {
        let points = floor
            .mesh
            .points
            .iter()
            .map(|&v| local(floor.frame.point(v)))
            .collect::<Vec<_>>();
        let bed = floor
            .mesh
            .skin
            .iter()
            .map(|(i, _)| Face::new(floor.mesh.triangles[*i].map(|k| points[k])))
            .filter(|s| s.overlaps(&rect))
            .collect();
        let Some((initial, position)) = clearance(mesh, &insert, bed, -1.) else {
            return Err(format!(
                "E421 {id}: footprint is not fully over {region}_floor at {:?}. Move the mount away from the perimeter",
                m.at.to_array()
            ));
        };
        let rear_gap = initial + shift;
        check["floor_clearance_mm"] = json!(rear_gap * 1000.);
        check["floor_world"] = json!(base.point(position + Vec3::Y * shift));
        if rear_gap < -1e-6 {
            check["side"] = json!("behind floor");
            check["penetration_mm"] = json!(-1000. * rear_gap);
            return Err(format!(
                "E424 {id} penetrates {region}_floor by {:.3} mm at {:?}. Deepen the pocket or shorten the insert\nFit: {check}",
                -1000. * rear_gap,
                m.at.to_array()
            ));
        }
    }
    scene.checks.push(check);
    Ok(())
}

pub(crate) fn provenance(
    asset: &Asset,
    name: &str,
    p: &Instance,
    triangle: usize,
    world: Vec3,
) -> Value {
    let mesh = &p.mesh;
    let local = p.frame.q.conjugate() * (world - p.frame.p);
    let design = mesh
        .skin
        .iter()
        .find(|(t, _)| *t == triangle)
        .and_then(|(_, uv)| {
            let [a, b, c] = mesh.triangles[triangle].map(|i| mesh.points[i]);
            let n = (b - a).cross(c - a);
            let w = n.length_squared();
            if w == 0. {
                return None;
            }
            let x = (local - a).cross(c - a).dot(n) / w;
            let y = (b - a).cross(local - a).dot(n) / w;
            Some(uv[0] + (uv[1] - uv[0]) * x + (uv[2] - uv[0]) * y)
        });
    let mut info = json!({"local_position":local,"surface_uv":design});
    let id = name.split('[').next().unwrap();
    for host in &asset.parts {
        let mut q = design;
        if let Some(e) = host.returns.iter().find(|e| {
            id == format!("{}_return", e.name)
                || id == format!("{}_liner", e.name)
                || id == format!("{}_back", e.name)
        }) {
            info["return_edge"] = json!(e.name);
            info["boundary"] = json!(e.edge);
            q = design.map(|uv| e.host_uv(uv.x));
        } else if host.id != id && !host.split.as_ref().is_some_and(|s| s.name == id) {
            // Blade UVs parameterize the blade itself. Never reinterpret
            // them as coordinates in the bounding rectangle of the pocket.
            if let Some((r, bank, member)) = host.regions.iter().find_map(|r| {
                let bank = r.louvers.as_ref()?;
                let member = id.strip_prefix(&r.name)?.strip_prefix("_blade_")?;
                (p.parent.as_deref() == Some(&host.id)).then_some((r, bank, member))
            }) {
                let (index, support) = member
                    .split_once('_')
                    .map_or((member, None), |(i, s)| (i, Some(s)));
                info["host"] = json!(host.id);
                info["region"] = json!(r.name);
                info["louvers"] = json!({"index":index.parse::<usize>().ok(),"support":support,
                    "count":bank.count,"origin":bank.origin});
                return info;
            }
            let Some(r) = host.regions.iter().find(|r| {
                r.components(&host.material)
                    .any(|(suffix, _)| id == format!("{}_{suffix}", r.name))
            }) else {
                continue;
            };
            info["region"] = json!(r.name);
            q = design.map(|uv| r.host_uv(uv));
            if let Some(q) = q {
                let path = r.authored_path();
                let samples = path.len() / r.outline.len();
                let (_, i) = path
                    .iter()
                    .zip(path.iter().cycle().skip(1))
                    .enumerate()
                    .map(|(i, (&a, &b))| {
                        let ab = b - a;
                        (
                            q.distance_squared(
                                a + ab * ((q - a).dot(ab) / ab.length_squared()).clamp(0., 1.),
                            ),
                            i,
                        )
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .unwrap();
                info["nearest_outline_segment"] = json!(i / samples);
            }
        }
        info["host"] = json!(host.id);
        info["host_uv"] = json!(q);
        if let Form::Implicit(field) = &host.form {
            info["field"] = if host.modifiers.is_empty() && host.follow.is_none() {
                field.program.trace(local)
            } else {
                json!({"unavailable":"post-extraction deformation changes field coordinates"})
            };
        }
        if let (Form::Patch(patch), Some(uv)) = (&host.form, q) {
            info["patch"] = crate::patch::provenance(patch, uv);
        }
        break;
    }
    info
}
