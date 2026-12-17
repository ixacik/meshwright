//! Full-detail spatial selection. Source evaluation precedes selection, but an
//! unselected part is never meshed and its texture maps are never loaded.
use crate::{Result, Scene, compile, export, spec::Asset};
use glam::Vec3;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::Path,
};

#[derive(Deserialize, Clone, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Sector {
    name: String,
    lo: Vec3,
    hi: Vec3,
    parts: Vec<String>,
    triangles: usize,
}

impl Sector {
    fn distance(&self, eye: Vec3) -> f32 {
        eye.distance(eye.clamp(self.lo, self.hi))
    }
    fn check(&self, id: &str, bounds: [Vec3; 2]) -> Result<()> {
        if (self.lo - bounds[0]).max(bounds[1] - self.hi).max_element() > 0.00001 {
            return Err(format!(
                "E435 {id} extends outside sector {}. Measured bounds {bounds:?}",
                self.name
            ));
        }
        Ok(())
    }
}

fn owners(asset: &Asset) -> Result<BTreeMap<&str, usize>> {
    if !(1..=4096).contains(&asset.sectors.len()) {
        return Err("E435 define 1..4096 sectors".into());
    }
    let mut names = BTreeSet::new();
    let mut owned = BTreeMap::new();
    let ids = asset
        .parts
        .iter()
        .map(|p| p.id.as_str())
        .collect::<BTreeSet<_>>();
    let mut visits = 0usize;
    for (index, s) in asset.sectors.iter().enumerate() {
        if s.name.is_empty()
            || !s
                .name
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
            || !names.insert(&s.name)
            || s.parts.is_empty()
            || !s.lo.is_finite()
            || !s.hi.is_finite()
            || !s.lo.cmplt(s.hi).all()
            || !(1..=3000000).contains(&s.triangles)
        {
            return Err(format!(
                "E435 sector '{}' needs a unique identifier, increasing bounds, selectors and a triangle limit",
                s.name
            ));
        }
        for pat in &s.parts {
            let prefix = pat.strip_suffix('*').unwrap_or(pat);
            let mut found = false;
            for &id in ids.range(prefix..).take_while(|id| {
                if prefix == pat {
                    *id == pat
                } else {
                    id.starts_with(prefix)
                }
            }) {
                visits += 1;
                if visits > 3000000 {
                    return Err("E435 too many overlapping selectors".into());
                }
                found = true;
                if owned.insert(id, index).is_some_and(|i| i != index) {
                    return Err(format!("E435 '{id}' assigned to multiple sectors"));
                }
            }
            if !found {
                return Err(format!(
                    "E435 sector '{}' unmatched selector '{pat}'",
                    s.name
                ));
            }
        }
    }
    for p in &asset.parts {
        let i = owned
            .get(p.id.as_str())
            .ok_or_else(|| format!("E435 '{}' has no sector", p.id))?;
        for anchor in crate::construction_refs(p) {
            let id = base(anchor);
            if owned.get(id).is_some_and(|j| i != j) {
                return Err(format!(
                    "E435 {} depends on {id}. Keep attached parts in one sector",
                    p.id
                ));
            }
        }
    }
    Ok(owned)
}
fn base(s: &str) -> &str {
    s.split(['.', '[']).next().unwrap_or(s)
}

pub(crate) fn validate(asset: &Asset, scene: &Scene) -> Result<Value> {
    let by_name = owners(asset)?;
    let mut counts = vec![0; asset.sectors.len()];
    for (id, p) in &scene.parts {
        let &i = by_name
            .get(base(id))
            .ok_or_else(|| format!("E435 no sector for {id}"))?;
        let sector = &asset.sectors[i];
        sector.check(id, p.bounds())?;
        counts[i] += p.mesh.triangles.len();
        if counts[i] > sector.triangles {
            return Err(format!(
                "E435 sector {} exceeds {} triangles",
                sector.name, sector.triangles
            ));
        }
    }
    Ok(json!(
        asset
            .sectors
            .iter()
            .zip(counts)
            .map(|(s, n)| (&s.name, n))
            .collect::<BTreeMap<_, _>>()
    ))
}

// Content names avoid invalidating cached regions. Verify the bytes on a hit
// and never replace a user file, even in the event of a hash collision.
fn write(dir: &Path, s: &Sector, data: &[u8]) -> Result<Value> {
    let mut hash = DefaultHasher::new();
    data.hash(&mut hash);
    let path = dir.join(format!("{}-{:016x}.glb", s.name, hash.finish()));
    let reused = match fs::File::create_new(&path) {
        Ok(mut f) => {
            if let Err(e) = f.write_all(data) {
                let _ = fs::remove_file(&path);
                return Err(e.to_string());
            }
            false
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if fs::read(&path).map_err(|e| e.to_string())? != data {
                return Err(format!("Cache conflict at {}", path.display()));
            }
            true
        }
        Err(e) => return Err(e.to_string()),
    };
    Ok(json!({"path":path,"bytes":data.len(),"reused":reused}))
}

pub fn run(asset: &Asset, options: &[String]) -> Result<Value> {
    let (args, dir) = match options {
        [args @ .., flag, path] if flag == "--out" => (args, Some(Path::new(path))),
        args => (args, None),
    };
    let [x, y, z, r, budget] = args else {
        return Err("stream FILE X Y Z RADIUS TRIANGLES [--out DIR]".into());
    };
    let read = |s: &String| {
        s.parse::<f32>()
            .ok()
            .filter(|v| v.is_finite())
            .ok_or("stream coordinates must be finite metres")
    };
    let eye = Vec3::new(read(x)?, read(y)?, read(z)?);
    let radius = read(r)?;
    if radius < 0. {
        return Err("use a nonnegative radius".into());
    }
    let mut remaining = budget
        .parse::<usize>()
        .map_err(|_| "expected integer triangle budget")?;
    let ownership = owners(asset)?;
    let mut candidates = asset
        .sectors
        .iter()
        .enumerate()
        .map(|(i, s)| (s.distance(eye), i, s))
        .filter(|(distance, _, _)| *distance <= radius)
        .collect::<Vec<_>>();
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.name.cmp(&b.2.name)));
    let mut skipped = vec![];
    let mut selected = vec![];
    if let Some(path) = dir {
        fs::create_dir_all(path).map_err(|e| e.to_string())?;
    }
    for (distance, i, s) in candidates {
        if s.triangles > remaining {
            skipped.push(&s.name);
            continue;
        }
        remaining -= s.triangles;
        let mut row = json!({"name":s.name,"distance":distance,"reserved":s.triangles});
        if let Some(dir) = dir {
            let mut unit = asset.clone();
            unit.name.clone_from(&s.name);
            unit.parts.retain(|p| ownership[p.id.as_str()] == i);
            unit.sectors = vec![s.clone()];
            unit.checks.retain(|c| {
                [&c.from, &c.to]
                    .iter()
                    .all(|id| ownership.get(base(id)) == Some(&i))
            });
            unit.topology
                .retain(|c| ownership.get(base(&c.part)) == Some(&i));
            unit.shots.clear();
            unit.review.clear();
            unit.triangle_budget = Some(s.triangles);
            let scene = compile(&unit, 0).map_err(|e| format!("sector {}: {e}", s.name))?;
            row["triangles"] = json!(scene.triangles);
            row["glb"] = write(dir, s, &export::glb(&unit, &scene)?)?;
        }
        selected.push(row);
    }
    Ok(
        json!({"ok":true,"selected":selected,"skipped":skipped,"remaining":remaining,"scope":"sector geometry only"}),
    )
}
