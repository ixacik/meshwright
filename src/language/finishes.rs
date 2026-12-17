//! Compact material modifiers lower to the same material object as JSON.
//! Modifier order never changes the layer stack or allows duplicate keys.
use super::{Args, Parser, Result, json, scalar};

pub(super) fn lower(p: &mut Parser<'_>, material: &mut Args) -> Result<()> {
    let kind = p.name()?;
    if kind == "brushing" {
        let options = p.args(&["spacing", "depth", "direction", "variation"])?;
        if material
            .insert("brushing".into(), serde_json::Value::Object(options))
            .is_some()
        {
            return Err("duplicate brushing modifier".into());
        }
        return Ok(());
    }
    let fields: &[(&str, &str)] = match kind {
        "wood" => &[
            ("species", "finish"),
            ("grain", "grain"),
            ("variation", "variation"),
        ],
        "varnish" => &[
            ("roughness", "clearcoat_roughness"),
            ("strength", "clearcoat"),
            ("variation", "coat_variation"),
        ],
        "brushed" => &[
            ("scale", "scale"),
            ("grain", "grain"),
            ("anisotropy", "anisotropy"),
        ],
        "edge_wear" => &[
            ("amount", "edge_wear"),
            ("exposed", "exposed_color"),
            ("width", "wear_width"),
            ("roughness", "exposed_roughness"),
            ("metallic", "exposed_metallic"),
        ],
        "cavity_dirt" => &[("amount", "cavity_dirt"), ("width", "wear_width")],
        "oxidation" => &[
            ("amount", "oxidation"),
            ("exposure", "oxidation_exposure"),
            ("tint", "oxidation_tint"),
        ],
        "macro_noise" => &[("scale", "macro_scale"), ("strength", "macro_noise")],
        "instance_variation" => &[
            ("hue", "instance_hue"),
            ("value", "instance_value"),
            ("phase", "instance_phase"),
        ],
        "stochastic_tile" => &[],
        "exposure" => &[("amount", "exposure")],
        "runoff" => &[
            ("amount", "runoff"),
            ("length", "runoff_length"),
            ("from", "runoff_from"),
            ("tint", "runoff_tint"),
            ("direction", "runoff_direction"),
        ],
        "scratches" => &[
            ("density", "amount"),
            ("direction", "scratch_angle"),
            ("spread", "scratch_spread"),
            ("roughness", "scratch_roughness"),
        ],
        "micro_scratches" => &[
            ("amount", "amount"),
            ("direction", "scratch_angle"),
            ("spread", "scratch_spread"),
            ("roughness", "scratch_roughness"),
        ],
        _ => return Err(format!("unknown material modifier '{kind}'")),
    };
    let args = p.args(&fields.iter().map(|(key, _)| *key).collect::<Vec<_>>())?;
    let mut expanded = Args::new();
    for (key, name) in fields {
        if let Some(v) = args.get(*key) {
            expanded.insert(name.to_string(), v.clone());
        }
    }
    match kind {
        "wood" => {
            let species = expanded.entry("finish").or_insert(json!("wood"));
            if !matches!(species.as_str(), Some("wood" | "walnut" | "maple" | "oak")) {
                return Err("wood species must be wood, walnut, oak or maple".into());
            }
        }
        "varnish" => {
            expanded.entry("clearcoat").or_insert(json!(1));
            expanded.entry("clearcoat_roughness").or_insert(json!(0.19));
        }
        "brushed" => {
            expanded.insert("finish".into(), json!("brushed"));
            if let Some(scale) = expanded.remove("scale") {
                let side = scalar(&scale)?;
                expanded.insert("tile".into(), json!([side, side]));
            }
        }
        "scratches" | "micro_scratches" => {
            let amount = scalar(
                &expanded
                    .remove("amount")
                    .ok_or("provide a scratch amount or density")?,
            )?;
            if !(0.0..=1.0).contains(&amount) {
                return Err("scratch density must be within 0..1".into());
            }
            if amount == 0. {
                return Ok(());
            }
            let tile = material.entry("tile").or_insert(json!([0.1, 0.1]));
            let Some([a, b]) = tile.as_array().map(Vec::as_slice) else {
                return Err("scratches require a tile size pair".into());
            };
            let side = scalar(a)?.min(scalar(b)?);
            let micro = kind == "micro_scratches";
            let count = (amount * if micro { 2400. } else { 750. }).ceil() as usize;
            let length = side * if micro { 0.044 } else { 0.135 };
            let width = side * if micro { 0.0015 } else { 0.003 };
            expanded.insert(
                "scratches".into(),
                json!([count, length, width, width * 0.09]),
            );
            expanded.entry("scratch_roughness").or_insert(json!(0.52));
        }
        "stochastic_tile" => {
            expanded.insert("stochastic_tile".into(), json!(true));
        }
        "macro_noise" => {
            expanded.entry("macro_noise").or_insert(json!(0.25));
        }
        "instance_variation" => {
            if expanded.is_empty() {
                expanded.insert("instance_value".into(), json!(0.15));
            }
        }
        "runoff" => {
            expanded.entry("runoff").or_insert(json!(0.5));
            if let Some(direction) = expanded.get_mut("runoff_direction")
                && direction.as_str() == Some("down")
            {
                *direction = json!([0, -1, 0]);
            }
        }
        _ if !args.contains_key("amount") => return Err(format!("{kind} requires amount")),
        _ => {}
    }
    for (key, value) in expanded {
        if let Some(old) = material.get(&key)
            && old != &value
        {
            return Err(format!("conflicting material argument '{key}'"));
        }
        material.insert(key, value);
    }
    Ok(())
}
