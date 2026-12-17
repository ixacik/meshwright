//! A screening test for free-standing, rigid assemblies on a horizontal floor.
//! Closed solids have equal density. Overlapping volumes are counted separately.
use super::{Scene, Value, Vec3, issue, json};
use glam::{DVec3, Vec2};

const CONTACT: f32 = 1e-6;
const MAX_TRIANGLES: usize = 2_000_000;

fn estimate(scene: &Scene, ids: &[String]) -> Option<(Vec3, f32, f32, usize, String)> {
    let mut bottom = f32::INFINITY;
    let mut foot = None;
    let mut total = 0.;
    let mut first_moment = DVec3::ZERO;
    for id in ids {
        let p = &scene.parts[id];
        let mesh = &p.mesh;
        // Integrate in local coordinates relative to a nearby reference point.
        let origin = mesh.points.first()?.as_dvec3();
        let mut moment = DVec3::ZERO;
        let mut volume6 = 0.;
        for tri in &mesh.triangles {
            let [a, b, c] = tri.map(|i| mesh.points[i].as_dvec3() - origin);
            let weight = a.dot(b.cross(c));
            volume6 += weight;
            moment += (a + b + c) * weight;
        }
        if !volume6.is_finite() || volume6 == 0. {
            return None;
        }
        let centre = (origin + moment / (4. * volume6)).as_vec3();
        first_moment += p.frame.point(centre).as_dvec3() * volume6.abs();
        total += volume6.abs();
        for &v in &mesh.points {
            let y = p.frame.point(v).y;
            if y < bottom {
                bottom = y;
                foot = Some(id);
            }
        }
    }
    let mut contacts = Vec::new();
    for id in ids {
        let p = &scene.parts[id];
        for &v in &p.mesh.points {
            let w = p.frame.point(v);
            if w.y <= bottom + CONTACT {
                contacts.push(Vec2::new(w.x, w.z));
            }
        }
    }
    let hull = crate::warnings::hull(contacts);
    if hull.len() < 3 {
        return None;
    }
    let center = (first_moment / total).as_vec3();
    let projection = Vec2::new(center.x, center.z);
    // Negative signed distance to a supporting line implies an overturning
    // moment around that edge. A positive margin alone cannot prove stability.
    let margin = hull
        .iter()
        .zip(hull.iter().cycle().skip(1))
        .map(|(&a, &b)| (b - a).normalize().perp_dot(projection - a))
        .reduce(f32::min)?;
    Some((center, bottom, margin, hull.len(), foot?.clone()))
}

pub(super) fn screen(scene: &Scene, rows: &mut Vec<Value>) -> Value {
    let mut budget = MAX_TRIANGLES;
    let mut evaluated = 0;
    let mut omitted = 0;
    let mut worst = None;
    let mut flagged = 0;
    for group in &scene.groups {
        let cost = group
            .iter()
            .map(|id| scene.parts[id].mesh.triangles.len())
            .sum::<usize>();
        if cost > budget {
            omitted += 1;
            continue;
        }
        budget -= cost;
        let Some((center, y, margin, vertices, foot)) = estimate(scene, group) else {
            omitted += 1;
            continue;
        };
        evaluated += 1;
        if worst.as_ref().is_none_or(|(m, _)| margin < *m) {
            worst = Some((
                margin,
                json!({"part":foot,"center_m": center, "floor_y_m":y,
                "support_vertices":vertices,"margin_mm":margin*1000.}),
            ));
        }
        if margin < -0.00005 {
            let mut item = issue(
                scene,
                "possible_tipping",
                &foot,
                None,
                Vec3::new(center.x, y, center.z),
                78,
                "Check the support footprint, ballast or external mounts. Assumes a free-standing rigid group of equal-density solids on a level floor.",
            );
            item["center_m"] = json!(center);
            item["margin_mm"] = json!(margin * 1000.);
            item["support_vertices"] = json!(vertices);
            item["affected"] = json!(group.len());
            rows.push(item);
            flagged += 1;
        }
    }
    json!({"assumptions":"rigid contact groups, uniform density, horizontal floor, no external mounts",
        "measured":evaluated,"unmeasured":omitted,"flagged":flagged,"worst":worst.map(|(_,v)|v)})
}
