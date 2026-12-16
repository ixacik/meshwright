//! The same layout table drives the baked label grid and the local UVs.
//! Both operations lower to ordinary JSON arrays before compilation.
use super::{Parser, Result, Value, json, scalar};
use std::collections::BTreeSet;

pub(super) fn parse(p: &mut Parser<'_>, name: &str, depth: usize) -> Result<Value> {
    let uv = name == "legend_uv";
    let args = p.args_at_depth(
        if uv {
            &["layout", "columns", "id"]
        } else {
            &["layout", "columns"]
        },
        depth,
    )?;
    let table = args
        .get("layout")
        .and_then(Value::as_array)
        .ok_or("legend layout needs rows of [id,text,...]")?;
    let count = scalar(args.get("columns").ok_or("missing legend column count")?)?;
    if !(1.0..=256.).contains(&count)
        || count.fract() != 0.
        || table.is_empty()
        || table.len() > 256
    {
        return Err("legend atlas requires 1..256 cells and a whole column count".into());
    }
    let columns = count as usize;
    let rows = table.len().div_ceil(columns);
    if columns * rows > 256 {
        return Err("legend atlas including empty cells exceeds 256 cells".into());
    }
    let mut ids = BTreeSet::new();
    let mut index = None;
    let mut grid = vec![vec![""; columns]; rows];
    for (i, row) in table.iter().enumerate() {
        let id = row[0]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("legend id must be a nonempty string")?;
        if !ids.insert(id) {
            return Err(format!("duplicate legend id '{id}'"));
        }
        if args.get("id").and_then(Value::as_str) == Some(id) {
            index = Some(i)
        }
        grid[i / columns][i % columns] = row[1].as_str().ok_or("legend text must be a string")?;
    }
    if !uv {
        return Ok(json!(grid));
    }
    let i = index.ok_or("unknown legend id in layout")?;
    let w = 1. / columns as f64;
    let h = 1. / rows as f64;
    Ok(json!([
        [w, h],
        [(i % columns) as f64 * w, (i / columns) as f64 * h]
    ]))
}
