//! Lower field references once. Constants stay ordinary metre/number literals.
use super::{Args, Parser, Result, Value, decode, json};

pub(super) fn lower(p: &mut Parser<'_>, material: &mut Args) -> Result<()> {
    let kind = p.name()?;
    let mut args = p.args(match kind {
        "paint" => &["r", "g", "b", "rough", "gray"],
        "strands" => &[
            "count", "length", "mask", "flow", "radius", "seed", "lift", "curl", "clump", "jitter",
            "density", "taper", "avoid",
        ],
        _ => unreachable!(),
    })?;
    for (name, value) in &mut args {
        let field = |v: &mut Value| -> Result<()> {
            if let Some(function) = v.as_str() {
                *v = json!(p.field_program(function)?);
            }
            Ok(())
        };
        match name.as_str() {
            "flow" => {
                for axis in value.as_array_mut().ok_or("flow needs [x,y,z]")? {
                    field(axis)?;
                }
            }
            "r" | "g" | "b" | "gray" | "rough" | "length" | "mask" | "avoid" | "lift" => {
                field(value)?
            }
            _ => (),
        }
    }
    if let Some(gray) = args.remove("gray") {
        for key in ["r", "g", "b"] {
            if args.insert(key.into(), gray.clone()).is_some() {
                return Err("paint needs either gray or r,g,b".into());
            }
        }
    }
    if material.insert(kind.into(), Value::Object(args)).is_some() {
        return Err(format!("duplicate .{kind}"));
    }
    Ok(())
}

fn rig(p: &mut Parser<'_>, args: &mut Args) -> Result<()> {
    while p.eat(".") {
        let (key, values) = match p.name()? {
            "finish" => {
                let mut values = p.args(&[
                    "material",
                    "coat",
                    "coat_roughness",
                    "coat_ior",
                    "sheen",
                    "sheen_roughness",
                    "subsurface",
                    "anisotropy",
                    "film_nm",
                    "film_ior",
                    "grain",
                    "relief",
                    "roughness_variation",
                ])?;
                let material: String = decode(
                    values
                        .remove("material")
                        .ok_or(".finish needs a material name")?,
                )?;
                let layers = args
                    .entry("materials")
                    .or_insert(json!({}))
                    .as_object_mut()
                    .unwrap();
                if layers
                    .insert(material.clone(), Value::Object(values))
                    .is_some()
                {
                    return Err(format!("duplicate shot finish '{material}'"));
                }
                continue;
            }
            "light" => (
                "lights",
                p.args(&["offset", "size", "power", "color", "roll"])?,
            ),
            "fog" => (
                "volumes",
                p.args(&[
                    "center",
                    "size",
                    "density",
                    "color",
                    "glow",
                    "emission",
                    "anisotropy",
                ])?,
            ),
            other => {
                return Err(format!(
                    "unknown studio modifier '.{other}'. Use .light, .finish or .fog"
                ));
            }
        };
        args.entry(key)
            .or_insert(json!([]))
            .as_array_mut()
            .unwrap()
            .push(Value::Object(values));
    }
    p.end()
}

pub(super) fn studio(p: &mut Parser<'_>) -> Result<Args> {
    let mut args = p.args(&["ambient", "ground", "roughness", "backdrop", "floor_y"])?;
    rig(p, &mut args)?;
    Ok(args)
}

pub(super) fn shot(
    p: &mut Parser<'_>,
    studios: &super::BTreeMap<String, Args>,
) -> Result<crate::appearance::Shot> {
    let mut args = p.args(&[
        "position",
        "target",
        "lens",
        "width",
        "height",
        "f_stop",
        "focus",
        "exposure",
        "ambient",
        "up",
        "sensor",
        "blades",
        "studio",
        "ground",
        "roughness",
        "backdrop",
        "floor_y",
    ])?;
    if let Some(name) = args.remove("studio") {
        let id = name.as_str().ok_or("expected a studio name")?;
        let defaults = studios
            .get(id)
            .ok_or_else(|| format!("unknown studio '{id}'"))?;
        for (k, v) in defaults {
            args.entry(k).or_insert_with(|| v.clone());
        }
    }
    rig(p, &mut args)?;
    decode(Value::Object(args))
}
