//! Small, revision-local answers about built geometry.
use crate::agent::Model;
use glam::Vec3;
use meshwright::{Instance, Result, construction_refs};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn base(id: &str) -> &str {
    id.split('[').next().unwrap()
}
fn family(id: &str) -> &str {
    let root = base(id).trim_end_matches(|c: char| c.is_ascii_digit());
    root.split('_')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or(id)
}
fn limit(n: Option<usize>) -> Result<usize> {
    n.unwrap_or(12)
        .checked_sub(1)
        .filter(|v| *v < 100)
        .map(|v| v + 1)
        .ok_or("use limit 1..100".into())
}

impl Model<'_> {
    fn part(&self, id: &str) -> Result<&Instance> {
        self.scene
            .parts
            .get(id)
            .ok_or_else(|| format!("unknown instance '{id}'"))
    }
    pub fn explain(&self, id: &str) -> Result<Value> {
        let p = self.part(id)?;
        let mut result = json!({"ok":true,"id":id,"material":p.material,"source":p.source,"parent":p.parent,"bounds_m":p.bounds()});
        self.annotate(&mut result);
        let mut users = Vec::new();
        for part in &self.asset.parts {
            let refs = construction_refs(part);
            if part.id == base(id) {
                result["references"] = json!(refs);
            }
            if refs.iter().any(|r| r.split('.').next() == Some(id)) {
                users.push(&part.id);
            }
        }
        result["referenced_by"] = json!(&users[..users.len().min(32)]);
        result["reference_count"] = json!(users.len());
        let mut frames = BTreeMap::new();
        for key in [
            "origin", "center", "top", "bottom", "left", "right", "front", "back", "start", "end",
        ] {
            if let Ok(frame) = self.scene.anchor(&format!("{id}.{key}")) {
                frames.insert(key, json!({"world_m":frame.p,"normal":frame.normal()}));
            }
        }
        result["anchors"] = json!(frames);
        result["local_axes_world"] = json!(Vec3::AXES.map(|axis| p.frame.q * axis));
        Ok(result)
    }
    pub fn understand(
        &self,
        part: Option<&str>,
        group: Option<&str>,
        count: Option<usize>,
    ) -> Result<Value> {
        let n = limit(count)?;
        if let Some(id) = part {
            if group.is_some() {
                return Err("select either part or group".into());
            }
            let mut answer = self.explain(id)?;
            answer["neighbors"] = self.neighbors(id, Some(n))?["neighbors"].take();
            return Ok(answer);
        }
        // Collapse common assembly roots so a file containing a single
        // component can still expose its immediately useful subassemblies.
        let mut selected = self
            .scene
            .parts
            .keys()
            .filter(|id| group.is_none_or(|s| id.starts_with(s)));
        let first = selected.next().ok_or("no matching parts")?;
        let last = selected.next_back().unwrap_or(first);
        let shared = first
            .bytes()
            .zip(last.bytes())
            .take_while(|(a, b)| a == b)
            .count();
        let common = first.as_bytes()[..shared]
            .iter()
            .rposition(|&b| b == b'_')
            .map_or(0, |i| i + 1);
        let mut rows = BTreeMap::new();
        let mut lo = Vec3::splat(f32::INFINITY);
        let mut hi = -lo;
        let mut total = 0;
        for (id, p) in &self.scene.parts {
            if group.is_some_and(|s| !id.starts_with(s)) {
                continue;
            }
            let [a, b] = p.bounds();
            lo = lo.min(a);
            hi = hi.max(b);
            total += 1;
            let key = if group.is_some() && common <= group.unwrap_or_default().len() {
                id.as_str()
            } else {
                &id[..common + family(&id[common..]).len()]
            };
            let row = rows.entry(key).or_insert((0, a, b, id, 0.0));
            row.0 += 1;
            row.1 = row.1.min(a);
            row.2 = row.2.max(b);
            let area = (b - a).length_squared();
            if area > row.4 {
                row.3 = id;
                row.4 = area;
            }
        }
        if total == 0 {
            return Err("no matching parts".into());
        }
        let mut rows = rows.into_iter().collect::<Vec<_>>();
        rows.sort_by(|a, b| b.1.4.total_cmp(&a.1.4));
        let omitted = rows.len().saturating_sub(n);
        let items=rows.into_iter().take(n).map(|(key,(count,a,b,id,_))|{
            let p=&self.scene.parts[id];
            json!({"prefix":key,"instances":count,"representative":id,"material":p.material,"bounds_m":[a,b],"parent":p.parent})
        }).collect::<Vec<_>>();
        Ok(
            json!({"ok":true,"name":self.asset.name,"instances":total,"bounds_m":[lo,hi],"size_mm":(hi-lo)*1000.,"groups":items,"omitted":omitted,"scene_warnings":self.scene.warnings.len(),"scene_checks":self.scene.checks.len(),"next":"understand --group PREFIX to drill down or --part ID for local axes, controls and contacts"}),
        )
    }
    pub fn neighbors(&self, id: &str, count: Option<usize>) -> Result<Value> {
        let n = limit(count)?;
        let p = self.part(id)?;
        let [a, b] = p.bounds();
        let mut rows = Vec::new();
        for (other, q) in &self.scene.parts {
            if other == id {
                continue;
            }
            let [c, d] = q.bounds();
            let delta = (c - b).max(a - d).max(Vec3::ZERO);
            rows.push((
                delta.length(),
                ((a + b) - (c + d)).length_squared(),
                other,
                q,
                c,
                d,
            ));
        }
        rows.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let omitted = rows.len().saturating_sub(n);
        let rows=rows.into_iter().take(n).map(|(dist,_,name,q,c,d)|{
            json!({"id":name,"bounds_gap_mm":dist*1000.,"surfaces_touch":meshwright::surfaces_touch(p,q),"local_center_delta_mm":p.frame.q.inverse()*((c+d)-(a+b))*500.,"material":q.material})
        }).collect::<Vec<_>>();
        Ok(
            json!({"ok":true,"part":id,"neighbors":rows,"omitted":omitted,"metric":"World box gap is a lower bound. Surface contact uses 0.05 mm tolerance and excludes full containment. Use review for clearance."}),
        )
    }
    pub fn space(
        &self,
        id: &str,
        anchor: Option<&str>,
        axis: Option<[f32; 3]>,
        distance: Option<f32>,
    ) -> Result<Value> {
        self.part(id)?;
        let f = self
            .scene
            .anchor(&format!("{id}.{}", anchor.unwrap_or("origin")))?;
        let max = distance.unwrap_or(f32::MAX);
        if !max.is_finite() || max <= 0. {
            return Err("distance must be positive and finite".into());
        }
        let directions = match axis {
            Some(v) => vec![
                Vec3::from_array(v)
                    .try_normalize()
                    .ok_or("invalid direction")?,
            ],
            None => Vec3::AXES
                .into_iter()
                .flat_map(|v| [f.q * v, f.q * (-v)])
                .collect(),
        };
        let mut rays = vec![];
        for direction in directions {
            let mut nearest = None;
            let mut best = max;
            for (name, q) in &self.scene.parts {
                if name == id {
                    continue;
                }
                let rot = q.frame.q.inverse();
                let origin = rot * (f.p - q.frame.p);
                let dir = rot * direction;
                for tri in &q.mesh.triangles {
                    let [a, b, c] = tri.map(|i| q.mesh.points[i]);
                    let e = b - a;
                    let g = c - a;
                    let h = dir.cross(g);
                    let det = e.dot(h);
                    if det.abs() <= f32::EPSILON * e.length() * g.length() {
                        continue;
                    }
                    let s = origin - a;
                    let u = s.dot(h) / det;
                    if !(0.0..=1.0).contains(&u) {
                        continue;
                    }
                    let k = s.cross(e);
                    let v = dir.dot(k) / det;
                    if v < 0. || u + v > 1. {
                        continue;
                    }
                    let t = g.dot(k) / det;
                    if t >= -1e-7 && t <= best {
                        best = t.max(0.);
                        nearest = Some(name);
                    }
                }
            }
            rays.push(json!({"direction":direction,"hit":nearest.map(|name| json!({"id":name,"distance_m":best,"point_m":f.p+best*direction}))}));
        }
        Ok(
            json!({"ok":true,"origin_m":f.p,"rays":rays,"range_m":distance,"scope":"First other surface on each ray. No volume or containment test."}),
        )
    }
}

use meshwright::matching::experiments::{self, Step, Study};
use std::path::Path;
pub fn run(model: &Model, file: &Path, cmd: &str, args: &[String]) -> Result<Value> {
    let mut args = args.to_vec();
    let mut option = |flag: &str| -> Result<Option<String>> {
        let Some(i) = args.iter().position(|v| v == flag) else {
            return Ok(None);
        };
        args.remove(i);
        if i >= args.len() || args[i].starts_with("--") {
            return Err(format!("missing {flag} value"));
        }
        Ok(Some(args.remove(i)))
    };
    let limit = if matches!(cmd, "understand" | "neighbors") {
        option("--limit")?
            .map(|s| s.parse::<usize>().map_err(|_| "invalid limit"))
            .transpose()?
    } else {
        None
    };
    let anchor = if matches!(cmd, "space" | "influence") {
        option("--anchor")?
    } else {
        None
    };
    if cmd == "understand" {
        let part = option("--part")?;
        let group = option("--group")?;
        if !args.is_empty() {
            return Err("use --part ID or --group PREFIX".into());
        }
        return model.understand(part.as_deref(), group.as_deref(), limit);
    }
    if matches!(cmd, "explore" | "influence" | "nudge" | "apply") {
        let width =
            option("--width")?.map_or(Ok(900), |s| s.parse().map_err(|_| "invalid width"))?;
        let view = crate::agent::view(
            model.scene,
            option("--view")?.as_deref().unwrap_or("hero"),
            width,
        )?;
        let out = if cmd != "influence" {
            option("--out")?
        } else {
            None
        };
        let pass = if cmd == "explore" {
            option("--pass")?
        } else {
            None
        };
        let mut protect = Vec::new();
        while let Some(id) = option("--protect")? {
            protect.push(id)
        }
        let study = Study {
            asset: model.asset,
            scene: model.scene,
            file,
            lod: 0,
        };
        let at = if !matches!(cmd, "explore" | "apply") {
            if args.is_empty() {
                return Err("expected PART.anchor".into());
            }
            let part = args.remove(0);
            if part.contains('.') {
                if anchor.is_some() {
                    return Err("duplicate anchor".into());
                }
                part
            } else {
                format!("{part}.{}", anchor.as_deref().unwrap_or("origin"))
            }
        } else {
            String::new()
        };
        let target = if cmd == "nudge" {
            if args.len() < 3 {
                return Err("use PART.anchor DX DY name=min,max".into());
            }
            let dx = args.remove(0).parse::<f64>().map_err(|_| "invalid DX")?;
            let dy = args.remove(0).parse::<f64>().map_err(|_| "invalid DY")?;
            Some(view.project(model.scene.anchor(&at)?.p)? + glam::DVec2::new(dx, dy))
        } else {
            None
        };
        let axes = args
            .iter()
            .map(|s| {
                let (name, values) = s.split_once('=').ok_or("use name=number[,number]")?;
                Ok((
                    name.into(),
                    values
                        .split(',')
                        .map(|s| s.parse().map_err(|_| "invalid control value"))
                        .collect::<std::result::Result<Vec<f64>, _>>()?,
                ))
            })
            .collect::<Result<Vec<(String, Vec<f64>)>>>()?;
        if cmd == "apply" {
            return study.apply(
                &axes,
                &protect,
                Path::new(out.as_deref().ok_or("use --out NEW_SIBLING")?),
            );
        }
        if let Some(pixel) = target {
            let ranges = axes
                .into_iter()
                .map(|(name, v)| Ok((name, v.try_into().map_err(|_| "use name=min,max")?)))
                .collect::<Result<Vec<_>>>()?;
            return experiments::nudge(
                file,
                view,
                &at,
                pixel,
                ranges,
                protect,
                out.as_deref().map(Path::new),
            );
        }
        if cmd == "explore" {
            return study.explore(
                &axes,
                &view,
                Path::new(out.as_deref().ok_or("use --out NEW_DIR")?),
                pass.as_deref().unwrap_or("beauty"),
                &protect,
            );
        }
        let steps = axes
            .into_iter()
            .map(|(name, v)| {
                let [step] = v.as_slice() else {
                    return Err("use name=step".into());
                };
                Ok(Step { name, step: *step })
            })
            .collect::<Result<Vec<_>>>()?;
        return study.influence(&at, model.trace, &steps, &view, &protect);
    }
    match (cmd, args.as_slice()) {
        ("explain", [id]) => model.explain(id),
        ("neighbors", [id]) => model.neighbors(id, limit),
        ("space", [id, v @ ..]) if matches!(v.len(), 0 | 3 | 4) => {
            let v = v
                .iter()
                .map(|s| s.parse::<f32>().map_err(|_| "invalid ray or distance"))
                .collect::<std::result::Result<Vec<_>, _>>()?;
            model.space(
                id,
                anchor.as_deref(),
                (!v.is_empty()).then(|| [v[0], v[1], v[2]]),
                v.get(3).copied(),
            )
        }
        _ => Err(format!(
            "invalid {cmd} arguments, see ./mw guide intelligence"
        )),
    }
}
