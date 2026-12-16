//! Intersect a constant design-coordinate line with the compiled skin.
//! Work in local doubles until reporting world positions. Near a vertex the
//! crossing can be much shorter than the precision of world-space f32.
use crate::{
    Instance, Result, Scene,
    spec::{Asset, Form},
};
use glam::DVec3;
use serde_json::{Value, json};

#[derive(Clone, Copy)]
struct Point {
    t: f64,
    p: DVec3,
}

impl Point {
    fn toward(self, b: Self, t: f64) -> Self {
        Self {
            t,
            p: self.p.lerp(b.p, (t - self.t) / (b.t - self.t)),
        }
    }
}

fn intersections(
    part: &Instance,
    axis: usize,
    station: f64,
    [start, end]: [f64; 2],
) -> Vec<[Point; 2]> {
    let mesh = &part.mesh;
    let mut segments = Vec::new();
    for &(triangle, uv) in &mesh.skin {
        let d = uv.map(|q| f64::from(q[axis]) - station);
        if d.iter().all(|&x| x > 0.) || d.iter().all(|&x| x < 0.) {
            continue;
        }
        let pts = mesh.triangles[triangle].map(|i| mesh.points[i].as_dvec3());
        let mut hits = [Point {
            t: 0.,
            p: DVec3::ZERO,
        }; 3];
        let mut count = 0;
        for i in 0..3 {
            let j = (i + 1) % 3;
            let a = f64::from(uv[i][1 - axis]);
            let b = f64::from(uv[j][1 - axis]);
            if d[i] == 0. {
                hits[count] = Point { t: a, p: pts[i] };
            } else if d[i] * d[j] < 0. {
                let f = d[i] / (d[i] - d[j]);
                hits[count] = Point {
                    t: a + (b - a) * f,
                    p: pts[i].lerp(pts[j], f),
                };
            } else {
                continue;
            }
            count += 1;
        }
        if count != 2 {
            continue;
        }
        let [mut a, mut b, _] = hits;
        if b.t < a.t {
            std::mem::swap(&mut a, &mut b);
        }
        let lo = a.t.max(start);
        let hi = b.t.min(end);
        if hi - lo > 1e-12 {
            segments.push([a.toward(b, lo), a.toward(b, hi)]);
        }
    }
    segments.sort_by(|[a, _], [b, _]| a.t.total_cmp(&b.t));
    segments
}

// Both adjacent faces contribute the same interval on an exact grid line.
// Union coverage before computing lengths, never bridging an actual hole.
fn spans(segments: Vec<[Point; 2]>, [start, end]: [f64; 2]) -> (Vec<Vec<Point>>, Vec<[f64; 2]>) {
    let mut runs = Vec::<Vec<Point>>::new();
    let mut gaps = vec![];
    let mut last = start;
    for [a, b] in segments {
        if b.t <= last + 1e-12 {
            continue;
        }
        let gap = a.t > last + 1e-9;
        if gap {
            gaps.push([last, a.t]);
        }
        if gap || runs.is_empty() {
            runs.push(vec![a]);
        }
        runs.last_mut().unwrap().push(b);
        last = b.t;
    }
    if last < end - 1e-9 || runs.is_empty() {
        gaps.push([last, end]);
    }
    (runs, gaps)
}

/// Actual trimmed boundary. Do not silently reconnect a missing interval.
pub(crate) fn rail(part: &Instance, side: &str, range: [f64; 2]) -> Result<Vec<(f64, DVec3)>> {
    let (axis, t) = match side {
        "left" => (0, 0.),
        "right" => (0, 1.),
        "front" => (1, 0.),
        "rear" => (1, 1.),
        _ => return Err(format!("unknown rail side '{side}'")),
    };
    let (lines, gaps) = spans(intersections(part, axis, t, range), range);
    if !gaps.is_empty() {
        return Ok(vec![]);
    }
    let q = part.frame.q.as_dquat().normalize();
    Ok(lines[0]
        .iter()
        .map(|p| (p.t, part.frame.p.as_dvec3() + q * p.p))
        .collect())
}

fn angle(d: DVec3, up: DVec3) -> (f64, f64, f64) {
    let rise = d.dot(up);
    let run = (d - rise * up).length();
    (rise * 1000., run * 1000., rise.atan2(run).to_degrees())
}

fn profile(line: &[Point], up: DVec3) -> Value {
    let a = line[0];
    let b = *line.last().unwrap();
    let chord = b.p - a.p;
    let (rise, run, slope) = angle(chord, up);
    let mut peak = 0f64;
    let mut interval = [a.t, line[1].t];
    let mut length = 0.;
    let mut deviation = 0.;
    let mut worst = a.t;
    for pair in line.windows(2) {
        let d = pair[1].p - pair[0].p;
        length += d.length();
        let (_, _, local) = angle(d, up);
        if local.abs() > peak.abs() {
            peak = local;
            interval = [pair[0].t, pair[1].t];
        }
        let delta = pair[1].p - a.p;
        let f = (delta.dot(chord) / chord.length_squared().max(1e-30)).clamp(0., 1.);
        let error = (delta - chord * f).length();
        if error > deviation {
            deviation = error;
            worst = pair[1].t;
        }
    }
    json!({"range":[a.t,b.t],"rise_mm":rise,"run_mm":run,"slope_deg":slope,
        "max_slope_deg":peak.abs(),"steepest_deg":peak,"steepest_interval":interval,
        "max_chord_deviation_mm":deviation*1000.,"worst_t":worst,"length_mm":length*1000.})
}

/// Measure line segments of the actual retained triangulation, including trim
/// boundaries. Station fixes one UV axis and range bounds the other.
pub fn inspect_section(
    asset: &Asset,
    scene: &Scene,
    id: &str,
    axis: &str,
    station: f64,
    range: [f64; 2],
) -> Result<Value> {
    let bad = "E206 use u=STATION or v=STATION with 0..1 coordinates and START < END";
    let fixed = match axis {
        "u" => 0,
        "v" => 1,
        _ => return Err(bad.into()),
    };
    if !(0. ..=1.).contains(&station)
        || !(0. ..=1.).contains(&range[0])
        || !(range[0]..=1.).contains(&range[1])
        || range[1] <= range[0]
    {
        return Err(bad.into());
    }
    let part = scene
        .parts
        .get(id)
        .ok_or_else(|| format!("unknown instance '{id}'"))?;
    if part.mesh.skin.is_empty() {
        return Err(format!(
            "E206 '{id}' has no retained surface. Select a patch, panel or bridge"
        ));
    }
    let base = id.split('[').next().unwrap();
    let decl = asset.parts.iter().find(|p| p.id == base).or_else(|| {
        asset
            .parts
            .iter()
            .find(|p| Some(&p.id) == part.parent.as_ref())
    });
    let orientation = part.frame.q.as_dquat().normalize();
    let back = match decl.map(|p| &p.form) {
        Some(Form::Patch(p)) => Some(p.back),
        Some(Form::Panel { back, .. }) => Some(*back),
        _ => None,
    };
    let up = back.map_or_else(
        || orientation.conjugate() * DVec3::Y,
        |b| -b.as_dvec3().normalize(),
    );
    let (runs, gaps) = spans(intersections(part, fixed, station, range), range);
    let mut report = if gaps.is_empty() {
        profile(&runs[0], up)
    } else {
        let summaries = runs
            .iter()
            .map(|line| profile(line, up))
            .collect::<Vec<_>>();
        let peak = |field: &str| {
            summaries
                .iter()
                .filter_map(|s| s[field].as_f64())
                .reduce(f64::max)
        };
        json!({"range":range,"rise_mm":null,"run_mm":null,"slope_deg":null,
        "max_slope_deg":peak("max_slope_deg"),"max_chord_deviation_mm":peak("max_chord_deviation_mm"),
        "spans":summaries})
    };
    let samples = (0..=8)
        .map(|i| {
            let t = range[0] + (range[1] - range[0]) * (i as f64 / 8.);
            for line in &runs {
                if t < line[0].t - 1e-9 || t > line.last().unwrap().t + 1e-9 {
                    continue;
                }
                let k = line.partition_point(|p| p.t <= t).clamp(1, line.len() - 1);
                let (a, b) = (line[k - 1], line[k]);
                let p = a.toward(b, t.clamp(a.t, b.t)).p;
                let world = part.frame.p.as_dvec3() + orientation * p;
                let rounded = |x: f64| (x * 1000.).round() / 1000.;
                return json!({
                    "t":t, "world_mm":(1000.*world).to_array().map(rounded),
                    "slope_deg":rounded(angle(b.p-a.p,up).2)
                });
            }
            json!({"t":t,"world_mm":null,"slope_deg":null})
        })
        .collect::<Vec<_>>();
    report["ok"] = json!(true);
    report["surface"] = json!(id);
    report["source"] = json!(part.source);
    report["axis"] = json!(axis);
    report["station"] = json!(station);
    report["world_up"] = json!(orientation * up);
    report["samples"] = json!(samples);
    report["gaps"] = json!(gaps);
    report["status"] = json!(if runs.is_empty() {
        "unmeasured"
    } else if gaps.is_empty() {
        "complete"
    } else {
        "partial"
    });
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{compile, parse};

    #[test]
    fn distinguishes_flat_and_steep_on_a_rotated_skin() {
        let asset = parse(
            r#"asset Test:
    paint = material()
    shape = panel([[[0,0,0],[1,0,0],[2,1,0]],[[0,0,1],[1,0,1],[2,1,1]]],[0,-0.01,0])
        .rotate(x=90deg).material(paint)"#,
        )
        .unwrap();
        let scene = compile(&asset, 0).unwrap();
        let section = |v, r| inspect_section(&asset, &scene, "shape", "v", v, r).unwrap();
        let flat = section(0., [0., 0.5]);
        assert_eq!(flat["max_slope_deg"], 0.);
        let steep = section(1., [0.5, 0.75]);
        assert_eq!(steep["rise_mm"], 500.);
        assert_eq!(steep["run_mm"], 500.);
        assert_eq!(steep["slope_deg"], 45.);
        let full = section(0.37, [0., 1.]);
        assert_eq!(full["status"], "complete");
        assert!(
            (full["max_chord_deviation_mm"].as_f64().unwrap() - 1000. / 5f64.sqrt()).abs() < 1e-5
        );
        assert!((full["max_slope_deg"].as_f64().unwrap() - 45.).abs() < 1e-5);
        assert!(inspect_section(&asset, &scene, "shape", "v", 0.5, [0.9, 0.1]).is_err());
    }

    #[test]
    fn skips_trimmed_intervals_and_does_not_count_grid_edges_twice() {
        let asset=parse(r#"asset Test:
    paint = material()
    host = patch([[[-1,-1,0],[1,-1,0]],[[-1,1,0],[1,1,0]]],[0,0,-0.01],resolution=[16,16])
        .region("port",[[0.2,0.2],[0.8,0.2],[0.8,0.8],[0.2,0.8]],0.04,floor=paint).material(paint)"#).unwrap();
        for lod in 0..=2 {
            let scene = compile(&asset, lod).unwrap();
            let measure = |u, r| inspect_section(&asset, &scene, "host", "u", u, r).unwrap();
            let outside = measure(0., [0., 1.]);
            assert!((outside["length_mm"].as_f64().unwrap() - 2000.).abs() < 0.001);
            let cut = measure(0.5, [0., 1.]);
            assert_eq!(cut["status"], "partial");
            assert_eq!(cut["spans"].as_array().unwrap().len(), 2);
            assert_eq!(cut["gaps"].as_array().unwrap().len(), 1);
            assert!((cut["gaps"][0][0].as_f64().unwrap() - 0.2).abs() < 1e-5);
            assert!(cut["samples"][4]["world_mm"].is_null());
            assert_eq!(measure(0.5, [0.4, 0.5])["status"], "unmeasured");
        }
    }
}
