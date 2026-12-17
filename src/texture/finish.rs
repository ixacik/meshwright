//! A metric finish travels as ordinary tangent-space and packed ORM maps.
//! Native inspection, the web viewer and glTF readers share the same samples.
use super::{Finish, Image, Material, Textures, byte, periodic};
use crate::spec::Brushing;
use glam::{Vec2, Vec3};
use serde_json::{Value, json};
use std::f32::consts::{PI, TAU};

fn standalone(m: &Material) -> bool {
    m.tile.is_none()
        && m.size.is_none()
        && m.masks.is_empty()
        && m.wear == 0.
        && m.clearcoat_map.is_none()
        && m.clearcoat_normal_map.is_none()
        && m.emissive_map.is_none()
        && !m.weathered()
        && m.orange_peel == 0.
}

pub(super) fn brush(m: &Material) -> Option<Brushing> {
    m.brushing.clone().or_else(|| {
        (m.finish == Finish::Brushed && standalone(m)).then_some(Brushing {
            spacing: 80e-6,
            depth: 1.5e-6,
            direction: -m.orientation,
            variation: 0.012 + 0.12 * m.grain,
        })
    })
}

pub(super) fn cycles(m: &Material) -> f32 {
    (m.resolution / 8).clamp(1, 32) as f32
}

pub(super) fn tile(m: &Material) -> Option<Vec2> {
    if let Some(b) = brush(m) {
        return Some(Vec2::new(0.032, b.spacing * cycles(m)));
    }
    if standalone(m) {
        match m.finish {
            Finish::Paint => return Some(Vec2::splat(0.032)),
            Finish::Plain if m.grain > 0. => return Some(Vec2::splat(0.048)),
            _ => {}
        }
    }
    m.tile
}

pub(super) fn bake(t: &mut Textures, m: &Material, b: &Brushing) {
    let n = m.resolution;
    let mut normal = Vec::with_capacity(n * n);
    let mut orm = Vec::with_capacity(n * n);
    let pitch = cycles(m);
    for y in 0..n {
        // Samples at texel centres. A sinusoidal groove of depth D has
        // maximum slope pi*D/spacing, regardless of texture resolution.
        let phase = TAU * pitch * (y as f32 + 0.5) / n as f32;
        for x in 0..n {
            let uv = (Vec2::new(x as f32, y as f32) + 0.5) / n as f32;
            let drift = 2. * periodic(uv, 5, pitch as u32, m.seed) - 1.;
            let (slope, signal) = if m.brushing.is_some() {
                (
                    PI * b.depth / b.spacing * phase.sin(),
                    0.6 * phase.cos() + 0.4 * drift,
                )
            } else {
                // Implicit brushed metal has a nominal correlation length,
                // unlike a machined grating. Avoid perfectly coherent ridges
                // aliasing into large bands in sparsely sampled ray traces.
                let height = |p: Vec2| periodic(p.fract_gl(), 17, pitch as u32, m.seed ^ 0xb97);
                let d = Vec2::Y / n as f32;
                let gradient = (height(uv - d) - height(uv + d)) * n as f32 / (2. * pitch);
                (
                    gradient * b.depth / b.spacing,
                    0.65 * (2. * height(uv) - 1.) + 0.35 * drift,
                )
            };
            let direction = (Vec3::new(0., slope, 1.).normalize() * 0.5 + 0.5).extend(1.);
            let rough = m.roughness + b.variation * signal;
            normal.push(direction.to_array().map(byte));
            orm.push([255, byte(rough), byte(m.metallic), 255]);
        }
    }
    t.normal = Some(Image::new(n, n, normal));
    t.orm = Some(Image::new(n, n, orm));
    t.rough = 1.;
    t.metal = 1.;
}

/// Bounded sampling over the actual delivered maps. Includes post-bake
/// variations without rescanning large images for every pick.
pub fn finish_report(m: &Material, t: &Textures) -> Value {
    let b = brush(m);
    let brush = b.as_ref().map(|b| {
        json!({
            "spacing_um":b.spacing*1e6,"depth_um":b.depth*1e6,"direction_deg":b.direction,
            "variation":b.variation,"implicit":m.brushing.is_none(),
            "texels_per_period":m.resolution as f32/cycles(m)
        })
    });
    let (mut lo, mut hi) = (t.rough, t.rough);
    let mut peak = 0f32;
    if let Some(o) = &t.orm {
        lo = 1.;
        hi = 0.;
        let stride = (o.pixels.len() / 8192).max(1) | 1;
        for px in o.pixels.iter().step_by(stride) {
            let v = px[1] as f32 / 255. * t.rough;
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    if let Some(n) = &t.normal {
        let stride = (n.pixels.len() / 8192).max(1) | 1;
        for px in n.pixels.iter().step_by(stride) {
            let q = Vec3::new(px[0] as f32, px[1] as f32, px[2] as f32) - 127.5;
            peak = peak.max(q.truncate().length() / q.z.max(0.5) * m.normal_scale);
        }
    }
    let mut warnings = vec![];
    if peak > 0.25 {
        warnings.push("steep_normal");
    }
    if hi - lo > 0.2 {
        warnings.push("wide_roughness_range");
    }
    if let Some(b) = b {
        if m.roughness + b.variation > 1. || m.roughness < b.variation {
            warnings.push("clamped_brush_roughness");
        }
    } else if m.finish == Finish::Brushed && t.tile.unwrap_or(Vec2::ONE).y / 384. > 0.0005 {
        warnings.push("coarse_brush_pitch");
    }
    json!({"kind":if brush.is_some(){"brushing".into()}else{format!("{:?}",m.finish).to_lowercase()},
        "brush":brush,"tile_m":t.tile,"orientation_deg":t.orientation,
        "color":m.color,"roughness":m.roughness,"metallic":m.metallic,"normal_scale":m.normal_scale,
        "grain":m.grain,"roughness_span":hi-lo,"roughness_range":[lo,hi],"peak_slope":peak,
        "warnings":warnings})
}
