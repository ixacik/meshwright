//! Grid errors carry a small structured payload through the string-error API.
//! The library is side-effect free. The CLI writes an image on failure.
use crate::{Frame, Result};
use glam::{Vec2, Vec3};
use serde_json::{Value, json};

const MARK: &str = "\nGrid: ";

pub(crate) fn grid_error(
    operation: &str,
    uv: Vec2,
    [cols, rows]: [usize; 2],
    position: Vec3,
    suggestion: &str,
) -> String {
    let index =
        |t: f32, n: usize| ((t * n.saturating_sub(1) as f32) as usize).min(n.saturating_sub(2));
    let (row, column) = (index(uv.y, rows), index(uv.x, cols));
    let detail = json!({"operation":operation,"row":row,"column":column,"uv":uv,
        "columns":cols,"rows":rows,"local_position":position,"suggestion":suggestion});
    format!(
        "E200 {operation} at row {row} column {column} near UV ({:.5}, {:.5}). {suggestion}{MARK}{detail}",
        uv.x, uv.y
    )
}

pub(crate) fn locate(
    message: String,
    part: &crate::spec::Part,
    frame: Frame,
    lod: usize,
) -> String {
    let Some((text, mut detail)) = unpack(&message) else {
        return message;
    };
    detail["part"] = json!(part.id);
    detail["source"] = json!(part.source);
    if let crate::spec::Form::Patch(p) = &part.form
        && let Ok(q) = serde_json::from_value(detail["uv"].clone())
    {
        detail["patch"] = crate::patch::provenance(p, q);
    }
    detail["lod"] = json!(lod);
    if let Ok(p) = serde_json::from_value::<Vec3>(detail["local_position"].clone()) {
        detail["world_position"] = json!(frame.point(p));
    }
    format!("{text}{MARK}{detail}")
}

fn unpack(message: &str) -> Option<(&str, Value)> {
    let (text, data) = message.rsplit_once(MARK)?;
    let value: Value = serde_json::from_str(data).ok()?;
    value.is_object().then_some((text, value))
}

pub fn error_report(message: &str, output: &std::path::Path) -> Value {
    if let Some((text, payload)) = message.rsplit_once("\nFit: ")
        && let Ok(fit) = serde_json::from_str::<Value>(payload)
    {
        return json!({"ok":false,"error":text,"fit":fit});
    }
    if let Some((text, payload)) = message.rsplit_once("\nSeam: ")
        && let Ok(seam) = serde_json::from_str::<Value>(payload)
    {
        return json!({"ok":false,"error":text,"seam":seam});
    }
    let Some((text, detail)) = unpack(message) else {
        return json!({"ok":false,"error":message});
    };
    let mut error = json!({"ok":false,"error":text,"grid":detail});
    let path = output.join("grid-error.png");
    let write = || -> Result<()> {
        let data = image(&detail)?;
        std::fs::create_dir_all(output).map_err(|e| e.to_string())?;
        std::fs::write(&path, data).map_err(|e| e.to_string())
    };
    match write() {
        Ok(()) => error["debug_image"] = json!(path),
        Err(e) => error["debug_image_error"] = json!(e),
    }
    error
}

fn image(grid: &Value) -> Result<Vec<u8>> {
    let uv: Vec2 = serde_json::from_value(grid["uv"].clone()).map_err(|e| e.to_string())?;
    let n = |name: &str| grid[name].as_u64().unwrap_or(2).max(2) as f32;
    let size = Vec2::new(n("columns"), n("rows")) - Vec2::ONE;
    let at = (uv * size).floor().min(size - Vec2::ONE);
    // Keep dense grids legible by showing every 2^k-th line.
    let stride = (size / 56.).max(Vec2::ONE);
    let lines = Vec2::new(stride.x.log2().ceil().exp2(), stride.y.log2().ceil().exp2());
    const N: usize = 256;
    let mut pixels = Vec::with_capacity(N * N * 3);
    for y in 0..N {
        for x in 0..N {
            let p = Vec2::new(x as f32, y as f32) / (N - 1) as f32;
            let grid = p * size / lines;
            let distance = (grid - grid.round()).abs() * lines / size;
            let mark = (p - uv).abs() * (N - 1) as f32;
            let color = if (mark.length() - 8.).abs() < 1.25
                || (mark.min_element() < 1. && mark.max_element() < 15.)
            {
                [255, 238, 158]
            } else if (p * size).floor() == at || mark.max_element() < 3. {
                [228, 71, 55]
            } else if distance.min_element() < 0.6 / N as f32 {
                [76, 98, 118]
            } else {
                [23, 34, 48]
            };
            pixels.extend(color);
        }
    }
    crate::export::png(N as u32, N as u32, &pixels)
}
