//! Trace pixel cell boundaries, keeping disconnected regions and holes distinct.
use crate::{Result, texture::Image};
use glam::DVec2;
use serde_json::{Value, json};
use std::path::Path;
fn simplify(points: &[DVec2], tol: f64) -> Result<Vec<DVec2>> {
    let mut stack = vec![(0, points.len() - 1)];
    let mut keep = vec![];
    while let Some((a, b)) = stack.pop() {
        let start = points[a];
        let axis = points[b] - start;
        let mut split = None;
        let mut worst = tol * tol;
        for (i, p) in points[a + 1..b].iter().enumerate() {
            let t = if axis == DVec2::ZERO {
                0.
            } else {
                ((*p - start).dot(axis) / axis.length_squared()).clamp(0., 1.)
            };
            let err = p.distance_squared(start + t * axis);
            if err > worst {
                worst = err;
                split = Some(a + i + 1)
            }
        }
        if let Some(i) = split {
            stack.push((i, b));
            stack.push((a, i));
        } else {
            keep.push(start)
        }
        if keep.len() + stack.len() > 4096 {
            return Err("outline exceeds 4096 points, raise --tolerance".into());
        }
    }
    if keep.len() < 3 {
        return Err("outline collapsed, lower --tolerance".into());
    }
    Ok(keep)
}
pub fn trace(file: &Path, args: &[String]) -> Result<Value> {
    let mut mode = "dark";
    let mut threshold = 128u8;
    let mut scale = None;
    let mut tolerance = 1.5f64;
    let mut index = 0usize;
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        let val = args.next().ok_or("missing trace option value")?;
        match flag.as_str() {
            "--mode" => mode = val,
            "--threshold" => threshold = val.parse().map_err(|_| "use a threshold in 0..255")?,
            "--width-mm" => scale = Some(val.parse::<f64>().map_err(|_| "invalid physical width")?),
            "--tolerance" => tolerance = val.parse().map_err(|_| "invalid tolerance")?,
            "--index" => index = val.parse().map_err(|_| "use contour index 0 or greater")?,
            _ => return Err(format!("unknown trace option {flag}")),
        }
    }
    if !matches!(mode, "dark" | "light" | "alpha")
        || scale.is_some_and(|x| !(0.0..=1e8).contains(&x) || x == 0.)
        || !(0.0..=8192.).contains(&tolerance)
    {
        return Err(
            "use dark, light or alpha, a positive width in mm and a nonnegative pixel tolerance"
                .into(),
        );
    }
    let img = Image::read(file)?;
    let (w, h) = (img.width, img.height);
    let stride = w + 1;
    let mask = img
        .rgba()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|p| {
            let luma = ((54 * p[0] as u32 + 183 * p[1] as u32 + 19 * p[2] as u32) / 256) as u8;
            match mode {
                "alpha" => p[3] >= threshold,
                "light" => p[3] >= 128 && luma >= threshold,
                _ => p[3] >= 128 && luma < threshold,
            }
        })
        .collect::<Vec<_>>();
    // Clockwise around foreground cells. Prefer a right turn at diagonal contacts.
    let mut edges = vec![0u8; stride * (h + 1)];
    for (i, &fg) in mask.iter().enumerate() {
        if !fg {
            continue;
        }
        let (x, y) = (i % w, i / w);
        let k = y * stride + x;
        if y == 0 || !mask[i - w] {
            edges[k] |= 1
        }
        if x + 1 == w || !mask[i + 1] {
            edges[k + 1] |= 2
        }
        if y + 1 == h || !mask[i + w] {
            edges[k + stride + 1] |= 4
        }
        if x == 0 || !mask[i - 1] {
            edges[k + stride] |= 8
        }
    }
    let mut loops = Vec::new();
    let mut total = 0;
    for start in 0..edges.len() {
        while edges[start] != 0 {
            let mut k = start;
            let mut dir = edges[k].trailing_zeros() as usize;
            let mut path = vec![];
            let mut area = 0i64;
            loop {
                total += 1;
                if total > 2_000_000 || loops.len() > 100_000 {
                    return Err("mask too noisy, isolate a feature and retry".into());
                }
                let (x, y) = ((k % stride) as i64, (k / stride) as i64);
                path.push(DVec2::new(x as f64, y as f64));
                edges[k] &= !(1 << dir);
                k = match dir {
                    0 => k + 1,
                    1 => k + stride,
                    2 => k - 1,
                    _ => k - stride,
                };
                area += x * (k / stride) as i64 - y * (k % stride) as i64;
                if k == start {
                    break;
                }
                dir = [1, 0, 3]
                    .map(|d| (d + dir) % 4)
                    .into_iter()
                    .find(|d| edges[k] & (1 << d) != 0)
                    .ok_or("open contour")?;
            }
            loops.push((area / 2, path));
        }
    }
    loops.sort_by_key(|v| std::cmp::Reverse(v.0.abs()));
    let summaries = loops
        .iter()
        .take(24)
        .enumerate()
        .map(|(i, (a, _))| json!({"index":i,"area_px":a.abs(),"hole":*a<0}))
        .collect::<Vec<_>>();
    let (_, path) = loops
        .get_mut(index)
        .ok_or("no such contour, check --mode, --threshold and --index")?;
    let lo = path.iter().copied().reduce(DVec2::min).unwrap();
    let hi = path.iter().copied().reduce(DVec2::max).unwrap();
    let center = (hi + lo) / 2.;
    path.push(path[0]);
    let points = simplify(path, tolerance)?;
    let mmpx = scale.map(|width| width / (hi.x - lo.x));
    let literal = mmpx.map(|s| {
        let pairs = points
            .iter()
            .map(|p| {
                let v = (*p - center) * s;
                format!("[{:.6}mm,{:.6}mm]", v.x, -v.y)
            })
            .collect::<Vec<_>>();
        format!("outline = [{}]", pairs.join(","))
    });
    Ok(
        json!({"ok":true,"image_px":[w,h],"contour_count":loops.len(),"largest":summaries,"index":index,"bounds_px":[lo,hi],"pixels":points,"mm_per_pixel":mmpx,"mesh":literal,"simplification_px":tolerance,"touches_frame":lo.x==0.||lo.y==0.||hi.x==w as f64||hi.y==h as f64,"scope":"Thresholded projected outline. Pixel cells and simplification introduce uncertainty. Scale assumes a rectified plane. Depth and hidden contours are unknown."}),
    )
}
