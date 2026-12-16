//! Boundary overlay of two simple contours. Split at every crossing, classify
//! each resulting open interval and link its endpoints at mesh precision.
use super::{LIMIT, Point, Result, Value, points};
use crate::profiles::simple;
use glam::Vec2;
use std::collections::BTreeMap;

fn edges<T: Copy>(p: &[T]) -> impl Iterator<Item = (T, T)> + '_ {
    p.iter().copied().zip(p.iter().copied().cycle().skip(1))
}

fn area(p: &[Vec2]) -> f64 {
    edges(p)
        .map(|(a, b)| a.as_dvec2().perp_dot(b.as_dvec2()))
        .sum()
}

fn validated(input: &Value) -> Result<Vec<Vec2>> {
    let p: Vec<_> = points(input)?.into_iter().map(|q| q.as_vec2()).collect();
    if !(3..=256).contains(&p.len()) || !simple(&p) || area(&p) == 0. {
        return Err("use a simple polygon of 3..256 distinct vertices".into());
    }
    Ok(p)
}

pub(super) fn offset(input: &Value, distance: f64) -> Result<Value> {
    let mut p = validated(input)?;
    let reverse = area(&p) > 0.;
    if reverse {
        p.reverse();
    }
    let mut out = crate::plate::offset(&p, distance as f32)?;
    if reverse {
        out.reverse();
    }
    serde_json::to_value(out).map_err(|e| e.to_string())
}

fn polygon(input: &Value) -> Result<Vec<Point>> {
    let mut p = validated(input)?;
    if area(&p) < 0. {
        p.reverse();
    }
    Ok(p.into_iter().map(|q| q.as_dvec2()).collect())
}

fn on(a: Point, b: Point, q: Point) -> bool {
    a.min(b).cmple(q).all() && q.cmple(a.max(b)).all() && (b - a).perp_dot(q - a) == 0.
}

type SplitEdges = Vec<Vec<Point>>;

fn split(a: &[Point], b: &[Point]) -> Result<(SplitEdges, SplitEdges)> {
    let mut sa: Vec<_> = edges(a).map(|(p, q)| vec![p, q]).collect();
    let mut sb: Vec<_> = edges(b).map(|(p, q)| vec![p, q]).collect();
    let mut hits = 0;
    for (i, (p, q)) in edges(a).enumerate() {
        for (j, (r, s)) in edges(b).enumerate() {
            if p.min(q).cmpgt(r.max(s)).any() || r.min(s).cmpgt(p.max(q)).any() {
                continue;
            }
            let mut touching = false;
            for x in [r, s] {
                if on(p, q, x) {
                    sa[i].push(x);
                    touching = true;
                }
            }
            for x in [p, q] {
                if on(r, s, x) {
                    sb[j].push(x);
                    touching = true;
                }
            }
            if !touching {
                let d = q - p;
                let e = s - r;
                let det = d.perp_dot(e);
                if det == 0. {
                    continue;
                }
                let t = (r - p).perp_dot(e) / det;
                let u = (r - p).perp_dot(d) / det;
                if !(t > 0. && t < 1. && u > 0. && u < 1.) {
                    continue;
                }
                let x = p + d * t;
                sa[i].push(x);
                sb[j].push(x);
            }
            hits += 1;
            if hits > LIMIT {
                return Err("too many polygon intersections".into());
            }
        }
    }
    Ok((sa, sb))
}

enum Location {
    Inside,
    Outside,
    Along(bool),
}
fn classify(p: Point, q: Point, other: &[Point]) -> Location {
    let mid = (p + q) * 0.5;
    let mut inside = false;
    for (a, b) in edges(other) {
        if on(a, b, mid) {
            return Location::Along((b - a).dot(q - p) > 0.);
        }
        if (a.y > mid.y) != (b.y > mid.y) && ((b - a).perp_dot(mid - a) > 0.) == (b.y > a.y) {
            inside = !inside;
        }
    }
    if inside {
        Location::Inside
    } else {
        Location::Outside
    }
}

type Key = [u32; 2];
fn key(q: Vec2) -> Key {
    (q + Vec2::ZERO).to_array().map(f32::to_bits)
}
const PINCH: &str =
    "profile boundaries pinch or meet at a single point. Move the cutting contour slightly";

pub(super) fn apply(op: &str, a: &Value, b: &Value) -> Result<Value> {
    let (a, b) = (polygon(a)?, polygon(b)?);
    let (sa, sb) = split(&a, &b)?;
    let mut next = BTreeMap::new();
    for (mut segments, other, first) in [(sa, &b, true), (sb, &a, false)] {
        for line in &mut segments {
            let origin = line[0];
            let dir = line[1] - origin;
            line.sort_by(|x, y| dir.dot(*x - origin).total_cmp(&dir.dot(*y - origin)));
            line.dedup();
            for pair in line.windows(2) {
                let (p, q) = (pair[0], pair[1]);
                let keep = match classify(p, q, other) {
                    // A shared edge can only contribute once. Opposing directions
                    // mean the two polygon interiors lie on opposite sides.
                    Location::Along(same) => first && (same != (op == "subtract2")),
                    Location::Inside => op == "intersect2" || (op == "subtract2" && !first),
                    Location::Outside => op == "union2" || (op == "subtract2" && first),
                };
                if !keep {
                    continue;
                }
                let (p, q) = if !first && op == "subtract2" {
                    (q, p)
                } else {
                    (p, q)
                };
                let (from, to) = (key(p.as_vec2()), q.as_vec2());
                if from == key(to) || next.insert(from, to).is_some() {
                    return Err(PINCH.into());
                }
                if next.len() > LIMIT {
                    return Err("clipping exceeds 4096 vertices".into());
                }
            }
        }
    }
    let mut loops = vec![];
    while let Some(&start) = next.keys().next() {
        let mut path = vec![];
        let mut from = start;
        loop {
            let to = next.remove(&from).ok_or(PINCH)?;
            path.push(to);
            from = key(to);
            if from == start {
                break;
            }
        }
        let n = path.len();
        let path: Vec<_> = (0..n)
            .filter_map(|i| {
                let (a, b, c) = (path[(i + n - 1) % n], path[i], path[(i + 1) % n]);
                ((b.as_dvec2() - a.as_dvec2()).perp_dot(c.as_dvec2() - b.as_dvec2()) != 0.)
                    .then_some(b)
            })
            .collect();
        if path.len() < 3 || !simple(&path) || area(&path) == 0. {
            return Err(PINCH.into());
        }
        loops.push(path);
    }
    loops.sort_by(|a, b| area(b).total_cmp(&area(a)));
    serde_json::to_value(loops).map_err(|e| e.to_string())
}
