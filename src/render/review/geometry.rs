//! Geometric review on the retained LOD. Inferred relationships are leads.
//! Only a named relationship is allowed to reject an asset.
use super::{Plan, Scan, Zone};
use crate::{Instance, Result, Scene, diagnostics};
use glam::{DVec2, Vec3};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{collections::BTreeSet, fs, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Smooth {
    pub edges: [String; 2],
    max_angle: f64,
}

fn full() -> [f64; 2] {
    [0., 1.]
}
fn noise() -> f64 {
    0.05
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Rail {
    edge: String,
    axes: [String; 2],
    #[serde(default = "full")]
    span: [f64; 2],
    #[serde(default)]
    max_inflections: usize,
    #[serde(default = "noise")]
    tolerance_deg: f64,
}

fn part<'a>(scene: &'a Scene, id: &str) -> Result<&'a Instance> {
    scene
        .parts
        .get(id)
        .ok_or_else(|| format!("unknown review part '{id}' at this LOD"))
}

fn angle_limit(x: f64) -> bool {
    (0.0..=180.).contains(&x)
}

impl Rail {
    fn check(&self, scene: &Scene) -> Result<Value> {
        let Some((id, side)) = self.edge.split_once('.') else {
            return Err("rail must name part.edge".into());
        };
        let [lo, hi] = self.span;
        if !(lo >= 0. && hi <= 1. && lo < hi)
            || !angle_limit(self.tolerance_deg)
            || self.axes[0] == self.axes[1]
        {
            return Err(format!(
                "{} needs increasing span in 0..1, distinct axes and tolerance_deg in 0..180",
                self.edge
            ));
        }
        let axis = |a: &str| match a {
            "x" => Ok(0),
            "y" => Ok(1),
            "z" => Ok(2),
            _ => Err(format!("unknown rail axis '{a}'")),
        };
        let (x, y) = (axis(&self.axes[0])?, axis(&self.axes[1])?);
        let points = diagnostics::rail(part(scene, id)?, side, self.span)?;
        let mut sign = 0.;
        let mut count = 0;
        let mut first = None;
        let mut turns = 0;
        let mut collapsed = false;
        for tri in points.windows(3) {
            let chord = |k: usize| {
                let d = tri[k + 1].1 - tri[k].1;
                DVec2::new(d[x], d[y])
            };
            let (a, b) = (chord(0), chord(1));
            if a.length() < 1e-10 || b.length() < 1e-10 {
                collapsed = true;
                continue;
            }
            let angle = a.perp_dot(b).atan2(a.dot(b)).to_degrees();
            turns += 1;
            if angle.abs() <= self.tolerance_deg {
                continue;
            }
            if sign != 0. && angle.signum() != sign {
                count += 1;
                if count > self.max_inflections && first.is_none() {
                    first = Some((tri[1], angle));
                }
            }
            sign = angle.signum();
        }
        let measured = turns > 0 && !collapsed;
        Ok(
            json!({"edge":self.edge,"axes":self.axes,"span":self.span,"ok":measured && count<=self.max_inflections,
           "turns":turns,"inflections":count,"max_inflections":self.max_inflections,"tolerance_deg":self.tolerance_deg,
           "measured":measured,"first_excess_t":first.map(|p|p.0.0),"turn_deg":first.map(|p|p.1),
           "position":first.map(|p|p.0.1)}),
        )
    }
}

/// Look for broad S curves on long rails in an elevation. The domain
/// follows one horizontal direction. Ignore corners, loops and tiny wiggles.
fn possible_inflection(scene: &Scene, edge: &str, min_run: f64) -> Option<Value> {
    let (id, side) = edge.split_once('.')?;
    let points = diagnostics::rail(&scene.parts[id], side, [0., 1.]).ok()?;
    if points.len() < 4 {
        return None;
    }
    let extent = points.last()?.1 - points.first()?.1;
    let x = if extent.x.abs() > extent.z.abs() {
        0
    } else {
        2
    };
    if extent[x].abs() < min_run {
        return None;
    }
    let mut previous = None;
    let mut turn = 0f64;
    let mut established = false;
    let mut start = points[0];
    for pair in points.windows(2) {
        let d = pair[1].1 - pair[0].1;
        if d[x] * extent[x] <= 0. {
            return None;
        }
        let angle = d.y.atan2(d[x].abs()).to_degrees();
        let old = previous.replace(angle);
        let Some(old) = old else { continue };
        let delta = angle - old;
        if delta.abs() > 30. {
            return None;
        }
        if delta.abs() < 0.001 {
            continue;
        }
        if turn * delta < 0. {
            established = turn.abs() >= 3.;
            turn = 0.;
            start = pair[0];
        }
        turn += delta;
        if established && turn.abs() >= 3. {
            return Some(
                json!({"edge":edge,"axes":[if x==0{"x"}else{"z"},"y"],"first_excess_t":start.0,"position":start.1}),
            );
        }
    }
    None
}

#[derive(Default)]
pub(super) struct Audit {
    pub issues: Vec<Value>,
    pub coverage: Value,
    pub checks: Vec<Value>,
    pub inferred: Vec<Value>,
    pub failures: usize,
    pub candidates: usize,
}

impl Audit {
    /// Record the controlling part even if no camera can see the witness.
    pub(super) fn push(
        &mut self,
        (scene, plan): (&Scene, &Plan),
        kind: &str,
        id: &str,
        other: Option<&str>,
        mut evidence: Value,
        advice: &str,
    ) {
        let failed = evidence["ok"] == false;
        if !failed {
            self.candidates += 1;
        }
        let part = &scene.parts[id];
        let related=other.map(|name|json!({"part":name,"source":scene.parts[name].source,"guide":plan.guides.get(name)}));
        let position = evidence.as_object_mut().unwrap().remove("position");
        self.issues.push(json!({"kind":kind,"state":if failed {"failed"}else{"candidate"},
            "part":id,"source":part.source,"guide":plan.guides.get(id),"parent":part.parent,"position":position,
            "related":related.into_iter().collect::<Vec<_>>(),"repair":advice,"measurement":evidence}));
    }
    pub(super) fn check(&mut self, kind: &str, mut check: Value) {
        if check["ok"] == false {
            self.failures += 1;
        }
        check["kind"] = json!(kind);
        self.checks.push(check);
    }
    fn normal(&mut self, scene: &Scene, plan: &Plan, s: &Value, limit: Option<f64>) {
        let Some(angle) = s["max_normal_angle_deg"].as_f64() else {
            return;
        };
        let facet = s["max_facet_angle_deg"].as_f64().unwrap_or(180.);
        if angle <= limit.unwrap_or(1.) || (limit.is_none() && (facet > 5. || angle <= facet + 0.5))
        {
            return;
        }
        self.push((scene,plan),"normal_jump",s["part"].as_str().unwrap(),s["other"].as_str(),
          json!({"ok":limit.map(|_|false),"edges":[s["from"],s["to"]],"normal_deg":angle,"facet_deg":facet,
               "limit_deg":limit,"t":s["worst_normal_t"],"max_gap_mm":s["max_gap_mm"],"position":s["worst_normal_position"]}),
          "Inspect the parent skin derivative at this station and exclude backing walls from smoothing. Declare a crease if intentional.");
    }
}

pub(super) fn evaluate(
    scene: &Scene,
    plan: &Plan,
    seams: &[Value],
    unverified: &mut Vec<String>,
    cache: Option<&mut super::ClearanceCache>,
) -> Result<Audit> {
    let mut result = Audit::default();
    super::clearance::evaluate(scene, plan, &mut result, cache)?;
    let mut failed = BTreeSet::new();
    let mut intentional = BTreeSet::new();
    let mut verified = BTreeSet::new();
    let total = scene
        .parts
        .values()
        .filter(|p| !p.mesh.skin.is_empty())
        .count()
        * 4;
    for key in &plan.free_edges {
        if !unverified.contains(key)
            || !intentional.insert(key.clone())
            || seams.iter().any(|s| s["from"] == *key || s["to"] == *key)
        {
            return Err(format!(
                "free_edges must name distinct, undeclared skin edges. Check '{key}'"
            ));
        }
    }
    for s in seams {
        let edges = [s["from"].as_str().unwrap(), s["to"].as_str().unwrap()];
        let smooth = plan
            .smooth
            .iter()
            .find(|rule| rule.edges == edges || rule.edges == [edges[1], edges[0]]);
        if s["status"] != "complete" {
            failed.extend(edges.map(String::from));
            continue;
        }
        let exempt = s["continuity_exempt"] == true;
        if let Some(rule) = smooth {
            if exempt || !angle_limit(rule.max_angle) || s["span"] != json!([0., 1.]) {
                return Err("smooth requires a full, zero-gap seam without an intentional crease and max_angle in 0..180".into());
            }
            let ok = s["max_normal_angle_deg"]
                .as_f64()
                .is_some_and(|a| a <= rule.max_angle);
            result.check("smooth",json!({"edges":edges,"ok":ok,"normal_deg":s["max_normal_angle_deg"],"limit_deg":rule.max_angle}));
            if !ok {
                failed.extend(edges.map(String::from));
            }
        }
        if !exempt {
            result.normal(scene, plan, s, smooth.map(|r| r.max_angle));
        }
        if s["span"] == json!([0., 1.]) {
            if exempt {
                intentional.extend(edges.map(String::from));
            } else {
                verified.extend(edges.map(String::from));
            }
        }
    }
    verified.retain(|k| !failed.contains(k) && !intentional.contains(k));
    intentional.retain(|k| !failed.contains(k));
    unverified.retain(|k| !failed.contains(k) && !intentional.contains(k));
    let (inferred, truncated) = if plan.scan_geometry.unwrap_or(true) {
        diagnostics::adjacent(scene, unverified)
    } else {
        (vec![], false)
    };
    for s in &inferred {
        result.normal(scene, plan, s, None);
    }
    result.inferred = inferred;
    result.coverage = json!({"skin_edges":total,"verified":verified.len(),"failed":failed.len(),
        "intentional":intentional.len(),"unverified":unverified.len(),"inferred_pairs":result.inferred.len(),
        "discovery_truncated":truncated});
    for rail in &plan.rails {
        let check = rail.check(scene)?;
        if check["ok"] == false {
            let advice = if check["measured"] == false {
                "Resolve the interrupted or collapsed projected rail. Choose an untrimmed span, a different projection or higher resolution."
            } else {
                "Inspect the signed turn at this station. Adjust the adjacent controls or interpolate with a shape-preserving curve."
            };
            result.push(
                (scene, plan),
                "rail_inflection",
                rail.edge.split_once('.').unwrap().0,
                None,
                check.clone(),
                advice,
            );
        }
        result.check("rail", check);
    }
    for (pairs, touch) in [(&plan.contact, true), (&plan.separate, false)] {
        for [a, b] in pairs {
            if a == b {
                return Err("a contact or separation test requires two different parts".into());
            }
            let (x, y) = (part(scene, a)?, part(scene, b)?);
            let witness = crate::contact::witness(x, y);
            let ok = witness.is_some() == touch;
            let position = witness.map(|[t, _]| (t[0] + t[1] + t[2]) / 3.);
            let check = json!({"ok":ok,"parts":[a,b],"touching":witness.is_some(),"witness_triangles":witness,"position":position});
            if !ok {
                let (kind, advice) = if touch {
                    (
                        "missing_contact",
                        "Inspect relative frames and fit this part to the intended mounting surface.",
                    )
                } else {
                    (
                        "surface_contact",
                        "Separate the two surfaces. Inspect the witness triangles before reducing thickness.",
                    )
                };
                result.push((scene, plan), kind, a, Some(b), check.clone(), advice);
            }
            result.check(if touch { "contact" } else { "separate" }, check);
        }
    }
    for id in &plan.no_self_intersections {
        let p = part(scene, id)?;
        let mut check = diagnostics::self_intersections(p);
        check["part"] = json!(id);
        check["ok"] = json!(check["triangle_pairs"] == 0);
        if let Some(i) = check["examples"][0][0].as_u64() {
            check["position"] = json!(center(p, i as usize));
            result.push((scene,plan),"self_intersection",id,None,check.clone(),"Inspect the paired triangle indices. Reduce the offset or re-space sections near the fold.");
        }
        result.check("no_self_intersections", check);
    }
    if plan.scan_geometry.unwrap_or(true) {
        let (lo, hi) =
            scene
                .parts
                .values()
                .fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(lo, hi), p| {
                    let [a, b] = p.bounds();
                    (lo.min(a), hi.max(b))
                });
        let min_run = f64::from((hi - lo).max_element()) * 0.1;
        for key in unverified.iter() {
            if !plan.rails.iter().any(|r| r.edge == *key)
                && let Some(check) = possible_inflection(scene, key, min_run)
            {
                result.push((scene,plan),"possible_inflection",key.split_once('.').unwrap().0,None,check,
                    "Inspect this projected rail in elevation. If the S bend is unwanted, constrain the guide and add a rails test.");
            }
        }
        let min_width = (hi - lo).max_element() * 0.002;
        let mut scanned = BTreeSet::new();
        for (id, p) in &scene.parts {
            if scanned.insert(std::sync::Arc::as_ptr(&p.mesh))
                && let Some(check) = faceting(p, min_width)
            {
                result.push((scene,plan),"possible_faceting",id,None,check,
                    "Adjacent smooth-shaded triangles turn sharply across a broad span. Check the silhouette and increase sampling along the bend.");
            }
            let thin = p.mesh.thin;
            if thin.count > 0 && (!id.ends_with(']') || id.ends_with("[0]")) {
                result.push((scene,plan),"thin_triangle",id,None,json!({"count":thin.count,"ratio":thin.ratio,"triangle":thin.worst,"position":center(p,thin.worst)}),
                   "Inspect the worst altitude with check --explain W301. Redistribute samples along the longer edge.");
            }
        }
        for group in scene.groups.iter().skip(1) {
            let id = group
                .iter()
                .max_by_key(|name| scene.parts[*name].mesh.triangles.len())
                .unwrap();
            result.push((scene,plan),"separate_group",id,None,json!({"members":group.len(),"position":center(&scene.parts[id],0)}),
                "Check the mounting point against the largest contact group. Declare a direct contact test if a connection is required.");
        }
    }
    result.issues.sort_by_key(|v| v["state"] != "failed");
    Ok(result)
}

fn center(p: &Instance, i: usize) -> Vec3 {
    let [a, b, c] = p.mesh.triangles[i].map(|j| p.frame.point(p.mesh.points[j]));
    (a + b + c) / 3.
}

/// Associate the nearest visible sample with a geometric witness. An occluded
/// location remains in the report but never points to an unrelated pixel.
pub(super) fn crops(
    issues: &mut [Value],
    zone: &Zone,
    scan: &Scan,
    parts: &[(&String, &Instance)],
    output: &Path,
) -> Result<()> {
    let n = zone.view.width;
    let [x, y, w, h] = zone.view.region();
    for (number, issue) in issues.iter_mut().take(12).enumerate() {
        if !issue["crop"].is_null() {
            continue;
        }
        let Ok(point) = serde_json::from_value::<Vec3>(issue["position"].clone()) else {
            continue;
        };
        let projected = scan.cam.project(point);
        if !projected.is_finite() || scan.cam.focal.is_some_and(|f| projected.z >= f) {
            continue;
        }
        let (u, v) = (projected.x.floor() as usize, projected.y.floor() as usize);
        let mut closest = None;
        let mut best = 3.0;
        for row in v.saturating_sub(2).max(y)..v.saturating_add(3).min(y + h) {
            for col in u.saturating_sub(2).max(x)..u.saturating_add(3).min(x + w) {
                let i = row * n + col;
                let Some(id) = scan.id(i) else { continue };
                if issue["part"] != *parts[id].0 {
                    continue;
                }
                let delta = projected.distance(Vec3::new(
                    col as f32 + 0.5,
                    row as f32 + 0.5,
                    scan.depth[i],
                ));
                if delta < best {
                    best = delta;
                    closest = Some((col, row, i));
                }
            }
        }
        let Some((u, v, i)) = closest else { continue };
        let left = u.saturating_sub(48);
        let top = v.saturating_sub(48);
        let rect = [left, top, (u + 49).min(n) - left, (v + 49).min(n) - top];
        let mut saved = zone.view.clone();
        saved.crop = Some(rect);
        let base = output.join(format!(".pending-{:03}", number + 1));
        let path = base.with_extension("png");
        let view = base.with_extension("json");
        fs::write(&path, scan.crop(rect, &[], i)?).map_err(|e| e.to_string())?;
        saved.save(view.to_str().ok_or("non-UTF8 output path")?)?;
        issue["view"] = json!(view);
        issue["crop"] = json!(path);
        issue["crop_pixel"] = json!([u - left, v - top]);
        issue["zone"] = json!(zone.name);
        issue["through_glass"] = json!(zone.through_glass);
    }
    Ok(())
}

/// Only inspect edges with a continuous shading fan. At a designed crease
/// the geometric turn is expected. Require appreciable width on *both*
/// faces so a narrow support bevel is not mistaken for a faceted skin.
fn faceting(p: &Instance, min_width: f32) -> Option<Value> {
    let m = &p.mesh;
    let mut pending = std::collections::HashMap::<(usize, usize), (usize, usize)>::new();
    let mut best = 10.0_f32.to_radians().cos();
    let mut hit = None;
    let mut count = 0;
    for (i, t) in m.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let Some((j, l)) = pending.remove(&(b, a)) else {
                pending.insert((a, b), (i, k));
                continue;
            };
            let edge = m.points[b] - m.points[a];
            if edge.length_squared() < min_width * min_width
                || m.normals[i][k].dot(m.normals[j][(l + 1) % 3]) < 0.99999
                || m.normals[i][(k + 1) % 3].dot(m.normals[j][l]) < 0.99999
            {
                continue;
            }
            let x = edge.cross(m.points[t[(k + 2) % 3]] - m.points[a]);
            let y = (m.points[m.triangles[j][(l + 2) % 3]] - m.points[b]).cross(edge);
            let area = x.length_squared().min(y.length_squared());
            if area < min_width * min_width * edge.length_squared() {
                continue;
            }
            let cosine = x.normalize().dot(y.normalize());
            if cosine < 10.0_f32.to_radians().cos() {
                count += 1;
                if cosine < best {
                    best = cosine;
                    hit = Some((
                        [i, j],
                        p.frame.point((m.points[a] + m.points[b]) * 0.5),
                        (area / edge.length_squared()).sqrt(),
                    ));
                }
            }
        }
    }
    hit.map(|(pair,position,width)|json!({"position":position,"triangles":pair,"angle_deg":best.clamp(-1.,1.).acos().to_degrees(),"eligible_edges":count,"min_face_width_mm":width*1000.}))
}
