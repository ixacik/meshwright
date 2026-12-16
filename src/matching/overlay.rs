//! Draw both image traces and projected model curves in the full camera frame.
use super::Reference;
use crate::{Result, Scene, render, spec::Asset, texture::Image};
use glam::DVec2;

pub(crate) fn line(rgb: &mut [u8], n: usize, points: &[DVec2], color: [u8; 3], radius: f64) {
    for s in points.windows(2) {
        let a = s[0];
        let d = s[1] - a;
        let denom = d.length_squared().max(1e-20);
        let lo = a.min(s[1]) - radius;
        let hi = a.max(s[1]) + radius;
        for y in (lo.y as usize)..(hi.y.ceil() as usize).min(n) {
            for x in (lo.x as usize)..(hi.x.ceil() as usize).min(n) {
                let b = DVec2::new(x as f64 + 0.5, y as f64 + 0.5) - a;
                let distance = (b - d * (b.dot(d) / denom).clamp(0., 1.)).length();
                if distance <= radius {
                    let i = 3 * (y * n + x);
                    rgb[i..i + 3].copy_from_slice(&color);
                }
            }
        }
    }
}

pub(super) fn draw(r: &Reference, asset: &Asset, scene: &Scene) -> Result<Vec<u8>> {
    let n = r.view.width;
    let mut rgb = if let Some(img) = &r.embedded {
        let mask = render::silhouette(asset, scene, &r.view)?;
        render::overlay(img, &mask, n)
    } else if let Some(path) = r.photo.as_ref().or(r.mask.as_ref()) {
        let mask = render::silhouette(asset, scene, &r.view)?;
        render::overlay(&Image::read(path)?, &mask, n)
    } else {
        render::match_background(asset, scene, &r.view)?
    };
    let reference = [255, 168, 0];
    let model = [0, 224, 255];
    for curve in &r.curves {
        line(&mut rgb, n, &curve.pixels, reference, 2.4);
        line(&mut rgb, n, &curve.project(scene, &r.view)?, model, 1.1);
    }
    let mut peak = (0., DVec2::ZERO);
    for m in &r.view.landmarks {
        let point = if let Some(a) = &m.anchor {
            scene.anchor(a)?.p
        } else {
            m.world.unwrap()
        };
        let p = r.view.project(point)?;
        let q = m.pixel.as_dvec2();
        if m.anchor.is_some() && p.distance(q) > peak.0 {
            peak = (p.distance(q), q);
        }
        line(&mut rgb, n, &[p, q], [238, 35, 108], 0.8);
        line(&mut rgb, n, &[q, q], reference, 4.);
        line(&mut rgb, n, &[p, p], model, 2.5);
    }
    if peak.0 > 0.001 {
        let ring = (0..=40)
            .map(|i| peak.1 + 10. * DVec2::from_angle(std::f64::consts::TAU * i as f64 / 40.))
            .collect::<Vec<_>>();
        line(&mut rgb, n, &ring, [38, 24, 37], 2.2);
        line(&mut rgb, n, &ring, [255, 73, 141], 1.2);
    }
    let pixels = rgb
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[r, g, b]| [r, g, b, 255])
        .collect();
    Ok(Image::new(n, n, pixels).png()?.to_vec())
}
