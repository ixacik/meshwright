use super::*;
use std::collections::BTreeMap;

// SplitMix64 finalizer. A site's attributes are random access, independent
// of evaluation order and the number of earlier accepted candidates.
fn mix(mut x: u64) -> u64 {
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
fn draw(seed: u64, id: u64, channel: u64) -> f64 {
    let v = mix(seed ^ mix(id.wrapping_add(0x9e3779b97f4a7c15)) ^ mix(channel).rotate_left(31));
    (v >> 11) as f64 / (1_u64 << 53) as f64
}

pub(super) fn rand(mut a: Args) -> Result<Value> {
    number(draw(
        take(&mut a, "seed")?,
        take(&mut a, "index")?,
        option(&mut a, "channel", 0)?,
    ))
}

struct Surface {
    grid: Grid,
    cells: Vec<(f64, [usize; 3])>,
    density: Option<Vec<f64>>,
}

impl Surface {
    fn new(a: &mut Args, budget: &curves::Budget) -> Result<Self> {
        let grid = Grid::new(a, budget)?;
        let w = grid.width;
        let h = grid.height;
        let mut area = 0.;
        let mut cells = vec![];
        for j in 0..h - 1 {
            for i in 0..w - 1 {
                let k = i + j * w;
                for tri in [[k, k + 1, k + w + 1], [k, k + w + 1, k + w]] {
                    let [p, q, r] = tri.map(|k| grid.points[k]);
                    let size = (q - p).cross(r - p).length();
                    if size > 0. {
                        area += size;
                        cells.push((area, tri));
                    }
                }
            }
        }
        if area <= 0. || !area.is_finite() {
            return Err("surface has no finite area".into());
        }
        let density = if a.contains_key("density") {
            let d: Vec<Vec<f64>> = take(a, "density")?;
            if d.len() != h
                || d.iter()
                    .any(|r| r.len() != w || r.iter().any(|v| !(0.0..=1.0).contains(v)))
            {
                return Err("density needs one probability in [0,1] per grid vertex".into());
            }
            Some(d.into_iter().flatten().collect())
        } else {
            None
        };
        Ok(Self {
            grid,
            cells,
            density,
        })
    }

    fn sample(&self, draw: impl Fn(u64) -> f64) -> Option<(DVec3, DVec3, Value)> {
        let w = self.grid.width;
        let h = self.grid.height;
        let pick = draw(0) * self.cells.last()?.0;
        let i = self
            .cells
            .partition_point(|(sum, _)| *sum <= pick)
            .min(self.cells.len() - 1);
        let tri = self.cells[i].1;
        let u = draw(1).sqrt();
        let v = draw(2);
        let weights = DVec3::new(1. - u, u * (1. - v), u * v);
        if let Some(d) = &self.density
            && draw(3) >= weights.dot(DVec3::from_array(tri.map(|k| d[k])))
        {
            return None;
        }
        let [a, b, c] = tri.map(|k| self.grid.points[k]);
        let p = a * weights.x + b * weights.y + c * weights.z;
        let n = (b - a).cross(c - a).normalize();
        let u = weights.dot(DVec3::from_array(tri.map(|k| (k % w) as f64))) / (w - 1) as f64;
        let v = weights.dot(DVec3::from_array(tri.map(|k| (k / w) as f64))) / (h - 1) as f64;
        Some((p, n, json!([u, v])))
    }
}

pub(super) fn scatter(mut a: Args, budget: &curves::Budget) -> Result<Value> {
    let count: usize = take(&mut a, "count")?;
    let radius = option(&mut a, "radius", 0.)?;
    let seed = option(&mut a, "seed", 0)?;
    let [low, high]: [f64; 2] = option(&mut a, "scale", [1., 1.])?;
    if radius < 0. || count > 65536 || low <= 0. || high < low || !(2. * radius * high).is_finite()
    {
        return Err(
            "expected nonnegative radius, at most 65536 sites and ordered positive scale limits"
                .into(),
        );
    }
    let attempts = option(&mut a, "attempts", (count * 64).min(1_000_000))?;
    if attempts < count || attempts > 1_000_000 {
        return Err("attempts must be between count and 1000000".into());
    }
    let mut vessel = None;
    let mut gap = 0.;
    let mut surface = None;
    let mut bounds = [DVec3::ZERO; 2];
    if a.contains_key("exterior") {
        gap = option(&mut a, "clearance", 0.00005)?;
        if radius <= 0. || gap < 0. || !(2. * radius * high + gap).is_finite() {
            return Err("use a positive bounding radius and nonnegative clearance".into());
        }
        vessel = Some(sections::Cavity::parse(&mut a)?);
    } else if a.contains_key("rows") {
        surface = Some(Surface::new(&mut a, budget)?);
    } else {
        bounds = take(&mut a, "bounds")?;
        if !bounds[0].cmplt(bounds[1]).all() {
            return Err("expected increasing XYZ bounds".into());
        }
    }
    let cell = 2. * radius * high + gap;
    let mut bins: BTreeMap<[i64; 3], Vec<(DVec3, f64)>> = BTreeMap::new();
    let mut out = vec![];
    'candidate: for id in 0..attempts {
        if out.len() == count {
            break;
        }
        budget.query(1)?;
        let draw = |channel| draw(seed, id as u64, channel);
        let size = low + (high - low) * draw(4);
        let (p, normal, uv) = if let Some(cavity) = &vessel {
            let outer = radius * size + gap;
            let ceiling = cavity.top - outer;
            let floor = cavity.bottom + outer;
            if ceiling < floor || cavity.radius <= outer {
                continue;
            }
            let angle = draw(0) * std::f64::consts::TAU;
            let rho = draw(1).sqrt() * (cavity.radius - outer);
            let p = DVec3::new(
                rho * angle.cos(),
                floor + draw(2) * (ceiling - floor),
                rho * angle.sin(),
            );
            if !cavity.contains(p, outer, budget)? {
                continue;
            }
            (p, DVec3::Y, Value::Null)
        } else if let Some(s) = &surface {
            let Some(site) = s.sample(draw) else { continue };
            site
        } else {
            let uvw = DVec3::new(draw(0), draw(1), draw(2));
            (
                bounds[0] + (bounds[1] - bounds[0]) * uvw,
                DVec3::Y,
                json!(uvw),
            )
        };
        if cell > 0. {
            let k = (p / cell).floor();
            if k.abs().max_element() > 9e15 {
                return Err("exclusion too small relative to coordinates".into());
            }
            let [x, y, z] = k.to_array().map(|x| x as i64);
            for i in x - 1..=x + 1 {
                for j in y - 1..=y + 1 {
                    for k in z - 1..=z + 1 {
                        if let Some(bin) = bins.get(&[i, j, k]) {
                            budget.query(bin.len())?;
                            if bin
                                .iter()
                                .any(|(q, r)| p.distance(*q) < radius * (size + r) + gap)
                            {
                                continue 'candidate;
                            }
                        }
                    }
                }
            }
            bins.entry([x, y, z]).or_default().push((p, size));
        }
        if vessel.is_some() {
            // XYZ Euler angles in degrees, uniform orientation independent
            // of position, scale and later rejection of other candidates.
            let rotation = [
                360. * draw(5),
                (2. * draw(6) - 1.).asin().to_degrees(),
                360. * draw(7),
            ];
            out.push(json!([p, rotation, size, id]));
        } else {
            out.push(json!([p, normal, size, uv, id]));
        }
    }
    if out.len() != count {
        return Err(format!(
            "placed {} of {count} in {attempts} attempts, reduce radius or count, increase density or attempts",
            out.len()
        ));
    }
    Ok(Value::Array(out))
}
