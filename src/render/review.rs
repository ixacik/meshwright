//! Exterior review uses the same visibility, camera, cutout and winding
//! conventions as pick. Explicit zones are tests. Scanline gaps are leads.
use super::{Camera, Mode, Projection, Surface, View, capture_view, png};
use crate::{
    Instance, Result, Scene,
    spec::{Asset, Quality},
};
use glam::Vec3;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

mod bend;
mod clearance;
pub use clearance::ClearanceCache;
mod depth;
mod geometry;
mod metrics;
mod motion;
mod optical;
pub mod physical;
mod probes;
pub(crate) mod regions;
mod sections_plot;
mod stroke;

pub(crate) fn merge(
    dest: &mut serde_json::Map<String, Value>,
    rules: serde_json::Map<String, Value>,
) -> Result<()> {
    for (name, value) in rules {
        if let Some(old) = dest.get_mut(&name) {
            match (old, value) {
                (Value::Array(a), Value::Array(b)) => a.extend(b),
                (Value::Object(a), Value::Object(b)) => merge(a, b)?,
                (a, b) if *a == b => (),
                _ => return Err(format!("conflicting review rule '{name}'")),
            }
        } else {
            dest.insert(name, value);
        }
    }
    Ok(())
}

pub(crate) fn validate_inline(asset: &Asset) -> Result<()> {
    if !asset.review.is_empty() {
        serde_json::from_value::<Plan>(Value::Object(asset.review.clone()))
            .map_err(|e| format!("inline review: {e}"))?;
    }
    Ok(())
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Plan {
    contracts: Vec<crate::matching::relations::Contract>,
    zones: Vec<Zone>,
    seams: Vec<[String; 2]>,
    sections: Vec<metrics::Section>,
    smooth: Vec<geometry::Smooth>,
    clearance_groups: Vec<clearance::Group>,
    rails: Vec<geometry::Rail>,
    bends: Vec<bend::Bend>,
    sculpts: Vec<stroke::Stroke>,
    depths: Vec<depth::DepthCheck>,
    profiles: Vec<probes::Profile>,
    row_profiles: Vec<probes::Row>,
    access: Vec<probes::Access>,
    alignments: Vec<optical::Alignment>,
    region_contacts: Vec<regions::Contact>,
    silhouettes: Vec<regions::Silhouette>,
    finish_limits: Vec<regions::Finish>,
    contact: Vec<[String; 2]>,
    separate: Vec<[String; 2]>,
    no_self_intersections: Vec<String>,
    free_edges: Vec<String>,
    scan_geometry: Option<bool>,
    reference_plan: Option<std::path::PathBuf>,
    guides: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Zone {
    name: String,
    view: View,
    #[serde(default)]
    allow: Vec<String>,
    #[serde(default)]
    deny: Vec<String>,
    #[serde(default)]
    related: Vec<String>,
    #[serde(default)]
    scan_gaps: bool,
    #[serde(default)]
    through_glass: bool,
    #[serde(default = "minimum")]
    min_pixels: usize,
}
fn minimum() -> usize {
    1
}

fn matches(pattern: &str, id: &str) -> bool {
    pattern
        .strip_suffix('*')
        .map_or(id == pattern, |prefix| id.starts_with(prefix))
}

impl Zone {
    fn validate(&self, scene: &Scene) -> Result<()> {
        self.view.validate()?;
        if self.name.is_empty()
            || self.min_pixels == 0
            || (!self.allow.is_empty() && !self.deny.is_empty())
        {
            return Err(
                "give each zone a name, positive min_pixels and at most one of allow or deny"
                    .into(),
            );
        }
        for pattern in self.allow.iter().chain(&self.deny) {
            if pattern.is_empty()
                || pattern.strip_suffix('*').unwrap_or(pattern).contains('*')
                || !(matches(pattern, "background")
                    || scene.parts.keys().any(|id| matches(pattern, id)))
            {
                return Err(format!(
                    "zone '{}': unmatched first-hit selector '{pattern}' at this LOD",
                    self.name
                ));
            }
        }
        for id in &self.related {
            if !scene.parts.contains_key(id) {
                return Err(format!("zone '{}': unknown related part '{id}'", self.name));
            }
        }
        Ok(())
    }
    fn rejects(&self, id: &str) -> bool {
        (!self.allow.is_empty() && !self.allow.iter().any(|p| matches(p, id)))
            || self.deny.iter().any(|p| matches(p, id))
    }
}

fn exterior(scene: &Scene, width: usize) -> Result<Vec<Zone>> {
    [
        ("front", 0., 0.),
        ("left", 90., 0.),
        ("back", 180., 0.),
        ("right", -90., 0.),
        ("top", 0., 90.),
        ("bottom", 0., -90.),
    ]
    .into_iter()
    .map(|(name, az, el)| {
        Ok(Zone {
            name: name.into(),
            view: capture_view(scene, width, az, el)?,
            allow: vec![],
            deny: vec![],
            related: vec![],
            scan_gaps: true,
            through_glass: false,
            min_pixels: 4,
        })
    })
    .collect()
}

pub(super) struct Scan {
    cam: Camera,
    depth: Vec<f32>,
    surface: Vec<Surface>,
}

impl Scan {
    pub(super) fn new(
        asset: &Asset,
        scene: &Scene,
        view: &View,
        through_glass: bool,
    ) -> Result<Self> {
        let cam = Camera::saved(scene, view)?;
        let mut surface = vec![Surface::default(); cam.size * cam.size];
        let mode = if through_glass {
            Mode::Paint
        } else {
            Mode::Ids
        };
        let depth = cam.raster(asset, scene, Some(&mut surface), mode);
        Ok(Self {
            cam,
            depth,
            surface,
        })
    }
    pub(super) fn id(&self, i: usize) -> Option<usize> {
        self.depth[i].is_finite().then_some(self.surface[i].id)
    }
    fn ray(&self, i: usize, view: &View) -> (Vec3, Vec3, Option<Vec3>) {
        let x = (i % view.width) as f32 + 0.5;
        let y = (i / view.width) as f32 + 0.5;
        let plane = self.cam.world(x, y, 0.);
        let origin = if view.projection == Projection::Perspective {
            view.position
        } else {
            view.position + plane - view.target
        };
        let hit = self.id(i).map(|_| self.cam.world(x, y, self.depth[i]));
        (origin, (plane - origin).normalize(), hit)
    }
    // A short recessed run between two *different* foreground parts.
    // Nearby depth on both rims suppresses silhouette and step transitions.
    fn slits(&self, view: &View, flags: &mut [Option<Kind>]) {
        let [x, y, w, h] = view.region();
        let limit = (view.width / 32).max(3);
        let drop = (view.width as f32 * 0.025).max(3.);
        for (rows, cols, stride, step) in [(h, w, view.width, 1), (w, h, 1, view.width)] {
            for r in 0..rows {
                let base = x + y * view.width + r * stride;
                for c in 1..cols {
                    let i = base + c * step;
                    let near = self.depth[i - step];
                    if !near.is_finite() || self.depth[i] > near - drop {
                        continue;
                    }
                    for n in 1..=limit.min(cols - c - 1) {
                        let j = i + n * step;
                        let other = self.depth[j];
                        if other <= near - drop {
                            continue;
                        }
                        if (other - near).abs() < drop * 0.75 && self.id(i - step) != self.id(j) {
                            for k in (i..j).step_by(step) {
                                flags[k].get_or_insert(Kind::Gap);
                            }
                        }
                        break;
                    }
                }
            }
        }
    }

    /// Single-sample material and normal preview of the same first-hit rays used by the tests.
    pub(super) fn pixels(&self, rect: [usize; 4]) -> Vec<u8> {
        let [x, y, w, h] = rect;
        let mut rgb = vec![0; 3 * w * h];
        let ix = |i: usize| 3 * ((i / self.cam.size - y) * w + (i % self.cam.size - x));
        for v in y..y + h {
            for u in x..x + w {
                let i = v * self.cam.size + u;
                let s = self.surface[i];
                let color = if self.id(i).is_some() {
                    let shade = 0.25
                        + 0.75
                            * s.n
                                .dot((self.cam.eye + self.cam.up - self.cam.right).normalize())
                                .max(0.);
                    (s.color.sqrt() * 0.55 + Vec3::splat(0.45)) * shade * 255.
                } else {
                    Vec3::new(27., 33., 42.)
                };
                rgb[ix(i)..ix(i) + 3].copy_from_slice(&color.to_array().map(|x| x as u8));
            }
        }
        rgb
    }

    /// The center reticle marks the reported ray.
    fn crop(&self, rect: [usize; 4], component: &[usize], center: usize) -> Result<Vec<u8>> {
        let [x, y, w, h] = rect;
        let mut rgb = self.pixels(rect);
        let ix = |i: usize| 3 * ((i / self.cam.size - y) * w + (i % self.cam.size - x));
        for &i in component {
            let k = ix(i);
            rgb[k..k + 3].copy_from_slice(&[244, 64, 43]);
        }
        // Keep single-pixel regressions easy to find against both light
        // and dark finishes without obscuring the exact sample.
        let (cx, cy) = (center % self.cam.size, center / self.cam.size);
        for v in cy.saturating_sub(9).max(y)..(cy + 10).min(y + h) {
            for u in cx.saturating_sub(9).max(x)..(cx + 10).min(x + w) {
                let dx = cx.abs_diff(u);
                let dy = cy.abs_diff(v);
                let d = dx.max(dy);
                if (4..=9).contains(&d) && dx.min(dy) <= 1 {
                    let k = ix(v * self.cam.size + u);
                    let col = if dx.min(dy) == 0 && (5..=8).contains(&d) {
                        [255, 250, 185]
                    } else {
                        [24, 24, 28]
                    };
                    rgb[k..k + 3].copy_from_slice(&col);
                }
            }
        }
        let k = ix(center);
        rgb[k..k + 3].copy_from_slice(&[255, 250, 185]);
        png(w as u32, h as u32, &rgb)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Exposure,
    Gap,
    Blockout,
    Hidden,
}
impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Exposure => "exposure",
            Self::Gap => "possible_gap",
            Self::Blockout => "visible_blockout",
            Self::Hidden => "visible_hidden",
        }
    }
    fn advice(self) -> &'static str {
        match self {
            Self::Exposure => {
                "Derive the return and lining from the same boundary. Check backing at the marked ray."
            }
            Self::Gap => {
                "Check the adjoining lips and declare allowed first hits if this opening is intentional."
            }
            Self::Blockout => "Replace the visible blockout before final export.",
            Self::Hidden => "Check enclosure coverage or finish the exposed part.",
        }
    }
}

fn quality(q: Quality) -> Option<Kind> {
    match q {
        Quality::Blockout => Some(Kind::Blockout),
        Quality::Hidden => Some(Kind::Hidden),
        _ => None,
    }
}

/// Avoid an extra visibility pass for untagged scenes.
pub fn quality_warnings(asset: &Asset, scene: &Scene) -> Result<Vec<String>> {
    let parts = scene.parts.iter().collect::<Vec<_>>();
    if !parts.iter().any(|(_, p)| quality(p.quality).is_some()) {
        return Ok(vec![]);
    }
    let mut visible = BTreeSet::new();
    let glazed = scene
        .parts
        .values()
        .any(|p| asset.materials[&p.material].transmission > 0.);
    for z in exterior(scene, 384)? {
        for through_glass in [false, true] {
            if through_glass && !glazed {
                break;
            }
            let scan = Scan::new(asset, scene, &z.view, through_glass)?;
            for i in 0..scan.depth.len() {
                if let Some(id) = scan.id(i)
                    && quality(parts[id].1.quality).is_some()
                {
                    visible.insert(id);
                }
            }
        }
    }
    Ok(visible
        .into_iter()
        .map(|id| {
            let (name, p) = parts[id];
            format!(
                "W405 {name} ({}). {}",
                p.source.as_deref().unwrap_or(name),
                quality(p.quality).unwrap().advice()
            )
        })
        .collect())
}

struct Review<'a> {
    parts: Vec<(&'a String, &'a Instance)>,
    plan: &'a Plan,
    output: &'a Path,
    views: Vec<Value>,
    issues: Vec<Value>,
    peak_pixels: Vec<usize>,
    failures: usize,
    candidates: usize,
}
impl Review<'_> {
    fn scan(&mut self, zone: &Zone, scan: Scan) -> Result<()> {
        let [x, y, w, h] = zone.view.region();
        let n = zone.view.width;
        let mut flags = vec![None; n * n];
        let mut counts = vec![0; self.parts.len()];
        let denied = self
            .parts
            .iter()
            .map(|(name, part)| {
                if zone.rejects(name) {
                    Some(Kind::Exposure)
                } else {
                    quality(part.quality)
                }
            })
            .collect::<Vec<_>>();
        let bg = zone.rejects("background").then_some(Kind::Exposure);
        for v in y..y + h {
            for u in x..x + w {
                let i = v * n + u;
                flags[i] = match scan.id(i) {
                    Some(id) => {
                        counts[id] += 1;
                        denied[id]
                    }
                    None => bg,
                };
            }
        }
        for (peak, count) in self.peak_pixels.iter_mut().zip(counts) {
            *peak = (*peak).max(count)
        }
        if zone.scan_gaps {
            scan.slits(&zone.view, &mut flags)
        }
        let mut groups = Vec::new();
        let mut component = Vec::new();
        let mut seen = BTreeSet::new();
        let mut reported = 0;
        for start in 0..flags.len() {
            let Some(kind) = flags[start].take() else {
                continue;
            };
            let id = scan.id(start);
            component.clear();
            component.push(start);
            let mut j = 0;
            while j < component.len() {
                let i = component[j];
                j += 1;
                for (valid, k) in [
                    (i % n != 0, i.wrapping_sub(1)),
                    (i % n + 1 < n, i + 1),
                    (i >= n, i.wrapping_sub(n)),
                    (i + n < n * n, i + n),
                ] {
                    if valid && flags[k] == Some(kind) && scan.id(k) == id {
                        flags[k] = None;
                        component.push(k)
                    }
                }
            }
            if component.len() >= zone.min_pixels {
                if kind == Kind::Gap {
                    self.candidates += 1
                } else {
                    self.failures += 1
                }
                groups.push((kind, component.clone()));
            }
        }
        groups.sort_by_key(|(kind, g)| (*kind == Kind::Gap, std::cmp::Reverse(g.len())));
        for (kind, group) in &groups {
            let id = scan.id(group[0]);
            let has_crop = reported < 8 && seen.insert((kind.label(), id));
            if has_crop {
                reported += 1
            }
            if has_crop || self.issues.len() < 256 {
                self.record(zone, &scan, *kind, group, has_crop)?;
            }
        }
        // An explicitly forbidden first hit may also expose an unfinished part.
        // Count both requirements even though there is only one pixel region.
        let quality_failure = groups.iter().any(|(kind, pixels)| {
            *kind != Kind::Gap
                && scan
                    .id(pixels[0])
                    .is_some_and(|id| quality(self.parts[id].1.quality).is_some())
        });
        self.views
            .push(json!({"zone":zone.name,"view":zone.view,"through_glass":zone.through_glass,"regions":groups.len(),
                "state":if groups.iter().any(|(k,_)|*k!=Kind::Gap) {"failed"}else{"passed"},
                "exposure_failure":groups.iter().any(|(k,_)| *k == Kind::Exposure),
                "quality_failure":quality_failure}));
        Ok(())
    }

    fn record(
        &mut self,
        zone: &Zone,
        scan: &Scan,
        kind: Kind,
        group: &[usize],
        crop: bool,
    ) -> Result<()> {
        let n = zone.view.width;
        let [mut left, mut top, mut right, mut bottom] = [n, n, 0, 0];
        let (mut sx, mut sy) = (0_u64, 0_u64);
        for &i in group {
            let (x, y) = (i % n, i / n);
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
            sx += x as u64;
            sy += y as u64;
        }
        let cx = (sx / group.len() as u64) as usize;
        let cy = (sy / group.len() as u64) as usize;
        let i = *group
            .iter()
            .min_by_key(|&&j| (j % n).abs_diff(cx).pow(2) + (j / n).abs_diff(cy).pow(2))
            .unwrap();
        let (origin, direction, position) = scan.ray(i, &zone.view);
        let part = scan.id(i).map(|id| self.parts[id]);
        let name = part.map_or("background", |(name, _)| name);
        let mut adjacent = BTreeSet::new();
        for &pixel in group {
            for k in [
                pixel.checked_sub(n),
                Some(pixel + n),
                (pixel % n != 0).then(|| pixel - 1),
                (pixel % n + 1 < n).then_some(pixel + 1),
            ]
            .into_iter()
            .flatten()
            {
                if k < n * n
                    && let Some(id) = scan.id(k)
                    && self.parts[id].0 != name
                {
                    adjacent.insert(self.parts[id].0);
                }
            }
        }
        let related=zone.related.iter().chain(adjacent.into_iter().filter(|id| !zone.related.contains(id))).take(6)
            .map(|id|json!({"part":id,"source":self.parts.iter().find(|(k,_)| k==&id).and_then(|(_,p)|p.source.as_deref()),"guide":self.plan.guides.get(id)})).collect::<Vec<_>>();
        let mut item = json!({"kind":kind.label(),"zone":zone.name,"part":name,"source":part.and_then(|(_,p)|p.source.as_deref()),
            "pixels":group.len(),"bounds":[left,top,right-left+1,bottom-top+1],
            "origin":origin,"direction":direction,"depth_mm":position.map(|p|origin.distance(p)*1000.),"position":position,
            "pixel":[i%n,i/n],"repair":kind.advice(),"related":related});
        if zone.through_glass {
            item["through_glass"] = json!(true);
        }
        if crop {
            let mut saved = zone.view.clone();
            let x = left.saturating_sub(32);
            let y = top.saturating_sub(32);
            let rect = [x, y, (right + 33).min(n) - x, (bottom + 33).min(n) - y];
            saved.crop = Some(rect);
            let base = self
                .output
                .join(format!(".pending-{:03}", self.issues.len() + 1));
            let file = base.with_extension("png");
            let view = base.with_extension("json");
            fs::write(&file, scan.crop(rect, group, i)?).map_err(|e| e.to_string())?;
            saved.save(view.to_str().ok_or("non-UTF8 output path")?)?;
            item["crop"] = json!(file);
            item["view"] = json!(view);
            item["crop_pixel"] = json!([i % n - x, i / n - y]);
        }
        self.issues.push(item);
        Ok(())
    }
}

// Keep failures ahead of leads, then show one example of each kind
// before repeats. Preserve authored order among equally ranked findings.
fn prioritize(issues: &mut Vec<Value>) {
    issues.sort_by_key(|v| v["crop"].is_null());
    let mut seen = BTreeSet::new();
    let mut ranked = issues
        .drain(..)
        .map(|issue| {
            let rank = if issue["state"] == "failed"
                || (issue["state"].is_null() && issue["kind"] != "possible_gap")
            {
                0
            } else if issue["kind"] == "normal_jump" || issue["kind"] == "possible_roll" {
                1
            } else if issue["kind"] == "possible_gap" {
                2
            } else {
                3
            };
            let repeated =
                !seen.insert((rank, issue["kind"].as_str().unwrap_or_default().to_owned()));
            ((rank, repeated), issue)
        })
        .collect::<Vec<_>>();
    ranked.sort_by_key(|(key, _)| *key);
    issues.extend(ranked.into_iter().map(|(_, v)| v));
}

// Keep missing evidence distinct from a measured failure. Both block strict
// delivery, while an optional test that was never requested does neither.
fn outcome(failures: usize, unchecked: usize) -> &'static str {
    if failures > 0 {
        "failed"
    } else if unchecked > 0 {
        "unchecked"
    } else {
        "passed"
    }
}

const DIRECT_CHECKS: &[(&str, &str)] = &[
    ("contracts", "contract"),
    ("profiles", "profile"),
    ("row_profiles", "row_profile"),
    ("access", "access"),
    ("travel", "travel"),
    ("joints", "joint"),
    ("reach", "reach"),
    ("alignments", "alignment"),
    ("rails", "rail"),
    ("region_contacts", "region_contact"),
    ("silhouettes", "silhouette"),
    ("finish_limits", "finish_limit"),
    ("contact", "contact"),
    ("separate", "separate"),
    ("smooth", "smooth"),
    ("no_self_intersections", "no_self_intersections"),
];

/// Complete source seams only, without plan additions or free-edge exemptions.
pub fn source_edges(scene: &Scene) -> Result<Value> {
    let total = super::feedback::skin_edges(scene);
    let unverified = if total == 0 {
        0
    } else {
        metrics::boundaries(scene, &[])?.1.len()
    };
    Ok(json!({"skin_edges":total,"unverified":unverified}))
}

/// Return a complete list of review categories even if no review was run.
pub fn empty_coverage() -> Value {
    let mut coverage = json!({});
    for category in [
        "visibility",
        "quality",
        "sections",
        "seams",
        "references",
        "depths",
        "bends",
        "sculpts",
        "clearance",
    ]
    .into_iter()
    .chain(DIRECT_CHECKS.iter().map(|&(category, _)| category))
    {
        coverage[category] = json!({"state":"untested","tested":0,"failed":0});
    }
    coverage
}

fn mark_coverage(coverage: &mut Value) {
    for row in coverage.as_object_mut().unwrap().values_mut() {
        let failed = row["failed"].as_u64().unwrap_or(0) as usize;
        let unchecked = row["unchecked"].as_u64().unwrap_or(0) as usize;
        row["state"] = json!(if unchecked == 0 && row["tested"] == 0 {
            "untested"
        } else {
            outcome(failed, unchecked)
        });
    }
}

fn measured_counts(rows: &[Value]) -> Value {
    let unchecked = rows.iter().filter(|v| v["ok"].is_null()).count();
    let failed = rows.iter().filter(|v| v["ok"] == false).count();
    json!({"tested":rows.len()-unchecked,"failed":failed,"unchecked":unchecked})
}

fn brief_refs(rows: &[Value], state: &str) -> Vec<Value> {
    rows.iter()
        .filter(|v| v["state"] == state)
        .take(3)
        .map(|v| {
            json!({"view":v["name"],"state":v["state"],"reason":v["reason"],"worst":v["worst"],
            "rms_px":v["rms_px"],"target_px":v["target_px"],"overlay":v["overlay"]})
        })
        .collect()
}

fn brief_checks(rows: &[Value], state: &str) -> Vec<Value> {
    rows.iter()
        .filter(|v| v["state"] == state)
        .take(3)
        .map(|v| {
            let mut item = v.clone();
            for key in ["rim", "sources", "world_points", "expected", "observed"] {
                item.as_object_mut().unwrap().remove(key);
            }
            item
        })
        .collect()
}

pub fn run(
    asset: &Asset,
    scene: &Scene,
    lod: u8,
    plan: Option<&Path>,
    output: &Path,
) -> Result<Value> {
    run_for_source(asset, scene, lod, plan, output, None)
}

/// Source-aware reviews discover the viewer's sibling match file unless
/// a review plan already points at a different reference.
pub fn run_for_source(
    asset: &Asset,
    scene: &Scene,
    lod: u8,
    plan: Option<&Path>,
    output: &Path,
    source: Option<&Path>,
) -> Result<Value> {
    run_cached(asset, scene, lod, plan, output, source, None)
}

pub fn run_cached(
    asset: &Asset,
    scene: &Scene,
    lod: u8,
    plan: Option<&Path>,
    output: &Path,
    source: Option<&Path>,
    cache: Option<&mut ClearanceCache>,
) -> Result<Value> {
    let (report, summary) = evaluate(asset, scene, lod, plan, output, source, cache)?;
    save_report(output, &report)?;
    Ok(summary)
}

fn save_report(output: &Path, report: &Value) -> Result<()> {
    fs::write(
        output.join("review.json"),
        serde_json::to_vec_pretty(report).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}

/// Keep advisory discovery separate from blockers and include authored fits
/// in both the persisted review and its bounded live-viewer summary.
pub fn run_with_physical(
    asset: &Asset,
    scene: &Scene,
    lod: u8,
    plan: Option<&Path>,
    output: &Path,
    source: Option<&Path>,
) -> Result<Value> {
    let (mut full, mut brief) = evaluate(asset, scene, lod, plan, output, source, None)?;
    let scan = physical::discover(asset, scene, &[]);
    let audit = crate::warnings::audit(asset, scene, lod, true);
    for report in [&mut full, &mut brief] {
        report["coverage"]["fits"] =
            json!({"tested":audit["fit_count"],"failed":audit["failed_fits"]});
        mark_coverage(&mut report["coverage"]);
        if let Some(n) = audit["failed_fits"].as_u64().filter(|n| *n > 0) {
            report["ok"] = json!(false);
            report["state"] = json!("failed");
            for key in ["failures", "blockers"] {
                report[key] = json!(report[key].as_u64().unwrap_or(0) + n);
            }
        }
    }
    brief["physical"] = physical::brief(&scan, 8);
    brief["fit_examples"] = audit["fits"].clone();
    full["physical"] = scan;
    full["audit"] = audit;
    save_report(output, &full)?;
    Ok(brief)
}

fn evaluate(
    asset: &Asset,
    scene: &Scene,
    lod: u8,
    plan: Option<&Path>,
    output: &Path,
    source: Option<&Path>,
    cache: Option<&mut ClearanceCache>,
) -> Result<(Value, Value)> {
    let plan_dir = plan
        .or(source)
        .and_then(Path::parent)
        .unwrap_or(Path::new("."));
    let mut rules = asset.review.clone();
    if let Some(path) = plan {
        let bytes = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        merge(
            &mut rules,
            serde_json::from_slice(&bytes).map_err(|e| format!("{}: {e}", path.display()))?,
        )?;
    }
    let mut plan: Plan = serde_json::from_value(Value::Object(rules)).map_err(|e| {
        format!(
            "{}: {e}",
            plan.map_or("inline review".into(), |p| p.display().to_string())
        )
    })?;
    let automatic = plan.zones.is_empty();
    if automatic {
        plan.zones = exterior(scene, 512)?
    }
    if plan.zones.len() > 64 {
        return Err("at most 64 review zones".into());
    }
    let mut names = BTreeSet::new();
    for zone in &plan.zones {
        zone.validate(scene)?;
        if !names.insert(&zone.name) {
            return Err(format!("duplicate zone '{}'", zone.name));
        }
    }
    fs::create_dir_all(output).map_err(|e| format!("{}: {e}", output.display()))?;
    let match_path = plan
        .reference_plan
        .as_ref()
        .map(|p| plan_dir.join(p))
        .or_else(|| {
            source
                .map(|p| p.with_extension("match.json"))
                .filter(|p| p.exists())
        });
    let reference_views = match match_path {
        Some(file) => crate::matching::review(asset, scene, &file, output)?,
        None => vec![],
    };
    let sculpts = stroke::evaluate(scene, &plan.sculpts)?;
    let bends = bend::evaluate(asset, scene, &plan.bends, output)?;
    let depths = depth::evaluate(asset, scene, &plan.depths, output)?;
    let mut sections = plan
        .sections
        .iter()
        .enumerate()
        .map(|(i, s)| s.measure(scene, &output.join(format!("section-{:03}.svg", i + 1))))
        .collect::<Result<Vec<_>>>()?;
    for section in &mut sections {
        section["state"] = json!(if section["ok"] == true {
            "passed"
        } else {
            "failed"
        });
    }
    let mut requested = plan.seams.clone();
    let mut unique = BTreeSet::new();
    for rule in &plan.smooth {
        let mut key = rule.edges.clone();
        key.sort();
        if !unique.insert(key) {
            return Err("duplicate smooth seam rule".into());
        }
        requested.push(rule.edges.clone());
    }
    let (mut seams, mut unverified) = metrics::boundaries(scene, &requested)?;
    for seam in &mut seams {
        seam["state"] = json!(if seam["status"] == "complete" {
            "passed"
        } else {
            "failed"
        });
    }
    let mut audit = geometry::evaluate(scene, &plan, &seams, &mut unverified, cache)?;
    let mut budget = 4096;
    let mut names = BTreeSet::new();
    for contract in &plan.contracts {
        let checks = contract.evaluate(scene, budget)?;
        let name = checks[0]["name"].as_str().unwrap();
        if !names.insert(name.to_string()) {
            return Err(format!("duplicate contract '{name}'"));
        }
        budget -= checks.len();
        for check in checks {
            if check["ok"] == false {
                let part = |key: &str| check[key].as_str().unwrap().split_once('.').unwrap().0;
                audit.push((scene,&plan),"contract",part("to"),Some(part("from")),check.clone(),"Inspect the anchors and measured residual. Reuse the contract with solve to test bounded edits.");
            }
            audit.check("contract", check);
        }
    }
    relationships(asset, scene, &plan, &mut audit)?;
    probes::evaluate(asset, scene, &plan, &mut audit)?;
    regions::evaluate(asset, scene, &plan, &mut audit)?;
    sections_plot::write(asset, scene, &mut audit, output)?;
    optical::evaluate(asset, scene, &plan, &mut audit, output)?;
    for check in &mut audit.checks {
        check["state"] = json!(if check["ok"] == true {
            "passed"
        } else {
            "failed"
        });
    }
    // Give each geometry cause a chance to receive a crop before the
    // twelve-witness limit is spent on repeated members of one group.
    prioritize(&mut audit.issues);
    let geometry_count = audit.issues.len();

    let mut r = Review {
        parts: scene.parts.iter().collect(),
        plan: &plan,
        output,
        views: vec![],
        issues: audit.issues,
        peak_pixels: vec![0; scene.parts.len()],
        failures: audit.failures,
        candidates: audit.candidates,
    };
    for zone in &plan.zones {
        let scan = Scan::new(asset, scene, &zone.view, zone.through_glass)?;
        geometry::crops(
            &mut r.issues[..geometry_count],
            zone,
            &scan,
            &r.parts,
            output,
        )?;
        r.scan(zone, scan)?;
    }
    let recommendations = metrics::budget(scene, &r.peak_pixels);
    let mut warnings = scene.warnings.clone();
    if !unverified.is_empty() {
        warnings.push(format!("{} skin edges have no complete seam measurement. Declare intended joins or inspect the first hits.",unverified.len()));
    }
    prioritize(&mut r.issues);
    // Geometry and pixel findings enter the same ranked list. Give files
    // their final numbers only after both passes so --issue N always agrees.
    for (index, issue) in r.issues.iter_mut().enumerate() {
        issue["number"] = json!(index + 1);
        for (key, ext) in [("crop", "png"), ("view", "json")] {
            if let Some(from) = issue[key].as_str() {
                let to = output.join(format!("issue-{:03}.{ext}", index + 1));
                fs::rename(from, &to).map_err(|e| format!("{}: {e}", to.display()))?;
                issue[key] = json!(to);
            }
        }
    }
    let mut seen = BTreeSet::new();
    let brief = r
        .issues
        .iter()
        .filter(|v| seen.insert((v["kind"].as_str(), v["part"].as_str())))
        .take(3)
        .map(|issue| {
            let mut item = issue.clone();
            for key in ["origin", "direction", "bounds", "pixel"] {
                item.as_object_mut().unwrap().remove(key);
            }
            if let Some(related) = item["related"].as_array_mut() {
                related.truncate(2)
            }
            item
        })
        .collect::<Vec<_>>();
    let failed_seams = seams
        .iter()
        .filter(|s| s["status"] != "complete")
        .collect::<Vec<_>>();
    let evidence = || {
        reference_views
            .iter()
            .chain(&depths)
            .chain(&bends)
            .chain(&sculpts)
    };
    let unchecked = evidence().filter(|v| v["ok"].is_null()).count();
    let failures = r.failures
        + evidence().filter(|v| v["ok"] == false).count()
        + failed_seams.len()
        + sections.iter().filter(|s| s["ok"] == false).count();
    let state = outcome(failures, unchecked);
    let blockers = failures + unchecked;
    // Coverage counts independent tests. One failing zone may yield many pixel regions.
    // Automatic gap candidates do not prove any explicit first-hit requirement.
    let count = |tested: usize, failed: usize| json!({"tested":tested,"failed":failed});
    let tagged = scene.parts.values().any(|p| quality(p.quality).is_some());
    let mut coverage = json!({
        "visibility":count(plan.zones.iter().filter(|z| !z.allow.is_empty() || !z.deny.is_empty()).count(),
            r.views.iter().filter(|v| v["exposure_failure"] == true).count()),
        "quality":count(if tagged {r.views.len()} else {0},
            r.views.iter().filter(|v| v["quality_failure"] == true).count()),
        "sections":count(sections.len(),sections.iter().filter(|s| s["ok"] == false).count()),
        "seams":count(seams.len(),failed_seams.len()),
        "references":measured_counts(&reference_views),
        "sculpts":measured_counts(&sculpts),
        "depths":measured_counts(&depths),
        "bends":measured_counts(&bends)
    });
    let groups = || {
        audit
            .checks
            .iter()
            .filter(|g| g["kind"] == "clearance_group")
    };
    for key in ["tested", "failed"] {
        coverage["clearance"][key] = json!(groups().filter_map(|g| g[key].as_u64()).sum::<u64>());
    }
    for &(category, kind) in DIRECT_CHECKS {
        let checks = || audit.checks.iter().filter(|c| c["kind"] == kind);
        coverage[category] = count(
            checks().count(),
            checks().filter(|c| c["ok"] == false).count(),
        );
    }
    mark_coverage(&mut coverage);
    let path = output.join("review.json");
    let report = json!({"ok":blockers==0,"state":state,"unchecked":unchecked,"blockers":blockers,
        "name":asset.name,"lod":lod,"failures":failures,"candidates":r.candidates,"depths":depths,"bends":bends,"sculpts":sculpts,
        "warnings":warnings,"views":r.views,"issues":r.issues,"sections":sections,"seams":seams,"unverified":unverified,
        "reference_views":reference_views,"budget":recommendations,"coverage":coverage,"edge_coverage":audit.coverage,"geometry_checks":audit.checks,"inferred_seams":audit.inferred});
    Ok((
        report,
        json!({"ok":blockers==0,"state":state,"unchecked":unchecked,"blockers":blockers,
        "name":asset.name,"lod":lod,"failures":failures,"candidates":r.candidates,
        "warnings":warnings.iter().take(4).collect::<Vec<_>>(),"issues":brief,
        "sections":sections.iter().take(4).collect::<Vec<_>>(),"failed_seams":failed_seams.iter().take(4).map(|s|json!({"from":s["from"],"to":s["to"],"status":s["status"],"max_gap_mm":s["max_gap_mm"]})).collect::<Vec<_>>(),
        "sculpts":sculpts,
        "failed_sculpts":brief_checks(&sculpts,"failed"), "unchecked_sculpts":brief_checks(&sculpts,"unchecked"),
        "depth_count":depths.len(),"bend_count":bends.len(),
        "failed_depths":brief_checks(&depths,"failed"), "unchecked_depths":brief_checks(&depths,"unchecked"),
        "failed_bends":brief_checks(&bends,"failed"), "unchecked_bends":brief_checks(&bends,"unchecked"),
        "failed_references":brief_refs(&reference_views,"failed"),
        "unchecked_references":brief_refs(&reference_views,"unchecked"),
        "coverage":coverage,"edge_coverage":audit.coverage,"geometry_failures":audit.failures,"budget_candidates":recommendations.len(),"report":path}),
    ))
}

/// Approximate visible features by equal-area discs, limiting projected
/// sagitta to about 0.4 pixels. Preserve attachments, explicit side counts,
/// optical surfaces and every shared/cut skin. Never remove a declaration.
pub(crate) fn allocation(
    asset: &Asset,
    scene: &Scene,
    lod: u8,
    width: usize,
) -> Result<BTreeMap<String, usize>> {
    use crate::spec::Form;
    let n = (asset.segments >> lod).max(12);
    if n == 12 {
        return Ok(BTreeMap::new());
    }
    let mut fixed = BTreeSet::new();
    let mut protect = |name: &str| {
        fixed.insert(name.split(['[', '.']).next().unwrap().to_string());
    };
    for check in &asset.checks {
        protect(&check.from);
        protect(&check.to)
    }
    for p in &asset.parts {
        for name in crate::solve::dependencies(p) {
            protect(name)
        }
        if let Form::Blend(b) = &p.form {
            for name in &b.parts {
                protect(name)
            }
        }
        for op in &p.modifiers {
            for id in op.dependencies() {
                protect(id)
            }
        }
        // Preserve the contour resolution used by the clearance audit.
        if let Some(fit) = &p.fit_in {
            protect(&fit.host);
            protect(&p.id);
        }
        if p.behind.is_some()
            || !p.pockets.is_empty()
            || !p.modifiers.is_empty()
            || p.collision.is_some()
            || !matches!(
                p.form,
                Form::Ellipsoid { .. }
                    | Form::Cylinder { sides: None, .. }
                    | Form::Ring { .. }
                    | Form::Revolve { .. }
                    | Form::Pipe { .. }
                    | Form::Sweep { .. }
            )
        {
            protect(&p.id)
        }
    }
    let mut views = exterior(scene, width)?
        .into_iter()
        .map(|z| z.view)
        .collect::<Vec<_>>();
    for (az, el) in [(45., 25.), (-45., -25.), (135., -25.), (-135., 25.)] {
        views.push(capture_view(scene, width, az, el)?);
    }
    let mut peaks = vec![0usize; scene.parts.len()];
    let mut surface = vec![Surface::default(); width * width];
    for view in &views {
        let cam = Camera::saved(scene, view)?;
        // Opaque layer of the optical pass leaves features behind
        // glass visible. Alpha cutouts still use the authored threshold.
        let depth = cam.raster(asset, scene, Some(&mut surface), Mode::Paint);
        let mut counts = vec![0usize; scene.parts.len()];
        for (z, s) in depth.iter().zip(&surface) {
            if z.is_finite() {
                counts[s.id] += 1
            }
        }
        for (peak, count) in peaks.iter_mut().zip(counts) {
            *peak = (*peak).max(count)
        }
    }
    let mut allocation = BTreeMap::new();
    for ((id, p), area) in scene.parts.iter().zip(peaks) {
        let key = id.split('[').next().unwrap();
        if fixed.contains(key) || asset.materials[&p.material].transmission > 0. {
            continue;
        }
        let radius = (area as f32 / std::f32::consts::PI).sqrt();
        let segments = (std::f32::consts::PI * (radius / 0.8).sqrt()).ceil() as usize;
        let target = segments.next_multiple_of(4).clamp(12, n);
        let entry = allocation.entry(key.to_string()).or_insert(0);
        *entry = target.max(*entry);
    }
    allocation.retain(|_, count| *count < n);
    Ok(allocation)
}

fn relationships(
    asset: &Asset,
    scene: &Scene,
    plan: &Plan,
    out: &mut geometry::Audit,
) -> Result<()> {
    for p in &asset.parts {
        if let Some(r) = &p.reach
            && let Some(part) = scene.parts.get(&p.id)
        {
            if !(0. <= r.min && r.min <= r.max && r.max.is_finite()) {
                return Err("reach needs nonnegative ordered height limits".into());
            }
            let point = part.anchor("top")?.p;
            let height = point.y - scene.anchor(&r.datum)?.p.y;
            let ok = height >= r.min - 1e-7 && height <= r.max + 1e-7;
            let row = json!({"ok":ok,"part":p.id,"datum":r.datum,"height_mm":height*1000.,"limits_mm":[r.min*1000.,r.max*1000.],"position":point});
            if !ok {
                out.push(
                    (scene, plan),
                    "reach",
                    &p.id,
                    None,
                    row.clone(),
                    "Adjust height above the specified working surface.",
                )
            }
            out.check("reach", row);
        }
        if let Some(a) = &p.access
            && scene.parts.contains_key(&p.id)
        {
            probes::Access::inline(&p.id, a).evaluate(scene, plan, out)?;
        }
    }
    motion::evaluate(asset, scene, plan, out)
}

/// Inline rules also run when there is no sibling review plan.
pub fn assembly_checks(asset: &Asset, scene: &Scene) -> Vec<Value> {
    let mut audit = geometry::Audit::default();
    if let Err(e) = relationships(asset, scene, &Plan::default(), &mut audit) {
        audit
            .checks
            .push(json!({"ok":false,"kind":"assembly","error":e}));
    }
    for row in &mut audit.checks {
        if let Some(id) = row["part"].as_str()
            && let Some(part) = scene.parts.get(id)
        {
            row["source"] = json!(part.source);
        }
    }
    audit.checks
}
