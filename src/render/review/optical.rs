//! An author chooses the parts which carry optical weight (e.g. exclude a leaf).
//! Measure both groups in a shared, oriented +Y face frame. All inputs in metres.
use super::{Asset, Plan, Result, Scene, geometry::Audit};
use glam::{Vec2, Vec3};
use serde::Deserialize;
use serde_json::json;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Alignment {
    name: String,
    host: String,
    body: Vec<String>,
    #[serde(default)]
    decoration: Vec<String>,
    #[serde(default)]
    against: Vec<String>,
    ink: Option<[Vec2; 2]>,
    threshold: Option<f32>,
    #[serde(default)]
    axis: Axis,
    #[serde(default)]
    offset: f32,
    tolerance: f32,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Axis {
    X,
    #[default]
    Z,
}

pub(super) fn evaluate(
    asset: &Asset,
    scene: &Scene,
    plan: &Plan,
    result: &mut Audit,
    output: &std::path::Path,
) -> Result<()> {
    for (i, a) in plan.alignments.iter().enumerate() {
        if a.name.trim().is_empty()
            || a.body.is_empty()
            || a.ink.is_some() != a.against.is_empty()
            || a.tolerance < 0.
            || !a.tolerance.is_finite()
            || !a.offset.is_finite()
            || a.threshold.is_some() && a.ink.is_none()
        {
            return Err("alignment needs name, body, finite offset, nonnegative tolerance and exactly one of ink or against".into());
        }
        let host = scene
            .parts
            .get(&a.host)
            .ok_or_else(|| format!("unknown alignment host {}", a.host))?;
        let frame = host.anchor("top")?;
        let project = |ids: &[String]| -> Result<[Vec2; 2]> {
            let (mut lo, mut hi) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
            for id in ids {
                let part = scene
                    .parts
                    .get(id)
                    .ok_or_else(|| format!("unknown alignment member {id}"))?;
                for v in &part.mesh.points {
                    let p = frame.q.conjugate() * (part.frame.point(*v) - frame.p);
                    let xz = Vec2::new(p.x, p.z);
                    lo = lo.min(xz);
                    hi = hi.max(xz);
                }
            }
            Ok([lo, hi])
        };
        let body = project(&a.body)?;
        let mut whole = body;
        if !a.decoration.is_empty() {
            let extra = project(&a.decoration)?;
            whole = [body[0].min(extra[0]), body[1].max(extra[1])];
        }
        let other = if let Some(rect) = a.ink {
            scene.ink_bounds(&a.host, rect, a.threshold.unwrap_or(0.5))?
        } else {
            project(&a.against)?
        };
        let axis = match a.axis {
            Axis::X => 0,
            Axis::Z => 1,
        };
        let center = |b: [Vec2; 2]| (b[0] + b[1]) * 0.5;
        let delta = center(other)[axis] - center(body)[axis] - a.offset;
        let pos = center(other);
        let point = frame.point(Vec3::new(pos.x, 0., pos.y));
        let mm = |b: [Vec2; 2]| b.map(|p| p * 1000.);
        let ok = delta.abs() <= a.tolerance + 1e-8;
        let mut evidence = json!({"name":a.name,"host":a.host,"body":a.body,"against":a.against,
            "body_mm":mm(body),"whole_mm":mm(whole),"target_mm":mm(other),
            "axis":if axis==0 {"x"} else {"z"},"error_mm":delta*1000.,"offset_mm":a.offset*1000.,
            "tolerance_mm":a.tolerance*1000.,"position":point,"ok":ok});
        if i < 8 {
            let path = output.join(format!("alignment-{:02}.svg", i + 1));
            overlay(
                asset,
                scene,
                frame,
                [body, whole, other],
                axis,
                delta,
                &path,
            )?;
            evidence["overlay"] = json!(path);
            evidence["camera"] = json!(path.with_extension("json"));
        }
        if !ok {
            result.push((scene,plan),"alignment",&a.body[0],Some(&a.host),evidence.clone(),
                "Move the body by the signed error along the host face axis, or record the intended optical offset.");
        }
        result.check("alignment", evidence);
    }
    Ok(())
}

fn overlay(
    asset: &Asset,
    scene: &Scene,
    frame: crate::Frame,
    boxes: [[Vec2; 2]; 3],
    axis: usize,
    delta: f32,
    path: &std::path::Path,
) -> Result<()> {
    use base64::Engine;
    use std::fmt::Write;
    let lo = boxes[1][0].min(boxes[2][0]);
    let hi = boxes[1][1].max(boxes[2][1]);
    let mid = (lo + hi) * 0.5;
    let target = frame.point(Vec3::new(mid.x, 0., mid.y));
    let span = ((hi - lo).max_element() * 1.18).max(0.0001);
    let scale = 800. / span;
    let h = (((hi.y - lo.y) * scale * 0.5).ceil() as usize + 40).clamp(96, 400);
    let mut view = super::capture_view(scene, 800, 0., 0.)?;
    view.position = target + frame.normal() * view.span.max(span) * 2.;
    view.target = target;
    view.span = span;
    view.up = frame.q * -Vec3::Z;
    view.light = frame.q * Vec3::new(-0.4, 1., -0.65);
    view.crop = Some([0, 400 - h, 800, 2 * h]);
    view.save(path.with_extension("json").to_str().ok_or("invalid path")?)?;
    let pixels = crate::render::render_view(asset, scene, &view, "beauty")?;
    let data = base64::engine::general_purpose::STANDARD.encode(pixels);
    let height = h * 2;
    let total = height + 44;
    let mut svg = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="800" height="{total}" viewBox="0 0 800 {total}"><rect width="800" height="{total}" fill="#101825"/><image width="800" height="{height}" href="data:image/png;base64,{data}"/>"##
    );
    let project = |p: Vec2| (p - mid) * scale + Vec2::new(400., h as f32);
    for (i, color) in ["#008099", "#7a50a0", "#c05500"].iter().enumerate() {
        let [a, b] = boxes[i].map(project);
        let dash = if i == 1 { "4 4" } else { "none" };
        write!(svg,r#"<rect x="{}" y="{}" width="{}" height="{}" fill="none" stroke="{color}" stroke-width="1.5" stroke-dasharray="{dash}"/>"#,a.x,a.y,b.x-a.x,b.y-a.y).unwrap();
        if i != 1 {
            let at = ((a + b) * 0.5)[axis];
            let line = if axis == 0 {
                format!("M{at} 0V{height}")
            } else {
                format!("M0 {at}H800")
            };
            write!(
                svg,
                r#"<path d="{line}" stroke="{color}" stroke-dasharray="7 3"/>"#
            )
            .unwrap();
        }
    }
    write!(svg,r##"<g transform="translate(22,{height})" font-family="sans-serif" font-size="15"><text y="28" fill="#6fe1ea">Body</text><text x="90" y="28" fill="#d0a6ff">With decoration</text><text x="250" y="28" fill="#ffb57d">Target</text><text x="450" y="28" fill="white">Correction along {}  {:+.3} mm</text></g></svg>"##,["X","Z"][axis],delta*1000.).unwrap();
    std::fs::write(path, svg).map_err(|e| e.to_string())
}
