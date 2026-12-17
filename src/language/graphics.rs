//! Part graphics lower to ordinary materials, projected UVs and optional plate
//! detail cuts. Nothing in the renderer needs to know the source shorthand.
use super::{Args, BTreeMap, BTreeSet, Material, Parser, Path, Result, Value, decode, json};
use crate::{
    geometry::require,
    masks::{Mask, perforation::Perforation},
};
use glam::Vec2;
use std::hash::{DefaultHasher, Hash, Hasher};

pub(super) fn collect(p: &mut Parser, part: &mut Args, method: &str) -> Result<()> {
    let mut keys = match method {
        "label" => vec!["text", "size"],
        "engrave" => vec!["text", "size", "depth"],
        "decal" => vec!["polygon", "material"],
        "perforate" => vec!["diameter", "pitch", "stagger", "representation", "inset"],
        _ => unreachable!(),
    };
    if matches!(method, "label" | "engrave") {
        keys.extend(["font", "at", "align", "tracking", "rotate", "ink", "offset"]);
    }
    keys.extend([
        "color",
        "emissive",
        "roughness",
        "metallic",
        "ao",
        "height",
        "opacity",
        "feather",
        "width",
        "id",
        "tile_size",
        "density",
    ]);
    let mut a = p.args(&keys)?;
    require(
        a.contains_key(keys[0]),
        &format!(".{method} requires {}", keys[0]),
    )?;
    a.insert("_method".into(), json!(method));
    part.entry("_graphics")
        .or_insert(json!([]))
        .as_array_mut()
        .unwrap()
        .push(Value::Object(a));
    Ok(())
}

fn span(points: &Value) -> Option<Vec2> {
    let points = points.as_array()?;
    let (mut lo, mut hi) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    for p in points {
        let v: Vec2 = decode(p.clone()).ok()?;
        lo = lo.min(v);
        hi = hi.max(v);
    }
    Some(hi - lo)
}

fn size(form: &Value) -> Option<Vec2> {
    let pair = |a: &Value, b: &Value| Some(Vec2::new(a.as_f64()? as f32, b.as_f64()? as f32));
    if let Some(b) = form.get("box") {
        pair(&b["width"], &b["depth"])
    } else if let Some(c) = form.get("cylinder").or_else(|| form.get("ring")) {
        Some(Vec2::splat(
            2. * c.get("radius").or_else(|| c.get("outer"))?.as_f64()? as f32,
        ))
    } else if let Some(plate) = form.get("plate") {
        let p = &plate["outline"];
        pair(&p[0], &p[1]).or_else(|| span(p))
    } else if let Some(x) = form.get("extrude") {
        span(&x["polygon"])
    } else if let Some(loft) = form.get("loft") {
        let mut dims = Vec2::ZERO;
        for row in loft["sections"].as_array()? {
            dims = dims.max(pair(&row[1], &row[2])?);
        }
        Some(dims)
    } else {
        None
    }
}

// Keep the near mesh and distant material registered to the same grid.
// A dense field is bounded work even when a pitch describes millions of dots.
fn field(part: &mut Args, a: &mut Args, size: Vec2) -> Result<bool> {
    let diameter: f32 = decode(a.remove("diameter").ok_or("perforate requires diameter")?)?;
    let pitch: f32 = decode(a.get("pitch").ok_or("perforate requires pitch")?.clone())?;
    let stagger: f32 = decode(a.get("stagger").cloned().unwrap_or(json!(0.5)))?;
    let mode: String = decode(a.remove("representation").unwrap_or(json!("auto")))?;
    require(
        matches!(mode.as_str(), "auto" | "geometry" | "baked"),
        "representation must be auto, geometry or baked",
    )?;
    a.insert("perforation".into(), json!(diameter));
    a.entry("color").or_insert(json!("#151518"));
    a.entry("ao").or_insert(json!(0.24));
    a.entry("metallic").or_insert(json!(0.0));
    a.entry("height").or_insert(json!(-diameter * 0.18));

    let plate = part["form"].get("plate");
    let r = plate.and_then(|p| p["outline"][2].as_f64());
    let bevel = plate.and_then(|p| p["bevel"].as_f64()).unwrap_or_default();
    let inset: f32 = decode(
        a.entry("inset")
            .or_insert_with(|| {
                json!(
                    (r.unwrap_or_default().max(bevel) as f32 + 0.05 * pitch)
                        .min((size.min_element() - diameter).max(0.) * 0.25)
                )
            })
            .clone(),
    )?;
    let pattern = Perforation::new(size, diameter, pitch, stagger, inset)?;
    let centers: Vec<_> = pattern.centers().take(65).collect();
    let auto_geometry = r.is_some_and(|r| inset > r.max(bevel) as f32)
        && pitch > diameter
        && centers.len() <= 64
        && !part.contains_key("lod_material")
        && !part.contains_key("pockets")
        && part
            .get("uv")
            .is_none_or(|uv| uv == &json!({"mapping":"top"}))
        && self::size(&part["form"]) == Some(size)
        && plate.is_some_and(|p| {
            ["cuts", "detail_cuts"].iter().all(|&key| {
                p.get(key)
                    .is_none_or(|v| v.as_array().is_some_and(Vec::is_empty))
            })
        });
    if mode == "geometry" && !auto_geometry {
        return Err("physical perforations require plate([width,depth,radius],height) without other cuts, custom UVs or LOD materials, inset greater than the corner radius and bevel, pitch above diameter and at most 64 holes. Use representation=\"baked\" for a denser pattern".into());
    }
    if mode == "baked" || !auto_geometry {
        return Ok(false);
    }
    let circle: Vec<Vec2> = (0..16)
        .map(|i| Vec2::from_angle(std::f32::consts::TAU * i as f32 / 16.) * diameter * 0.5)
        .collect();
    let cuts = centers
        .into_iter()
        .map(|p| json!([p - size * 0.5, circle, 0.0, 0.0]))
        .collect::<Vec<_>>();
    part.get_mut("form").unwrap()["plate"]["detail_cuts"] = Value::Array(cuts);
    Ok(true)
}

fn install(
    materials: &mut BTreeMap<String, Material>,
    names: &mut BTreeSet<String>,
    cache: &mut BTreeMap<u64, String>,
    hash: u64,
    key: &str,
    m: Material,
) -> Result<Value> {
    // Twins in a mirror, array or grid share one baked texture. Confirm
    // equality, including file-relative font paths, before reusing a hit.
    if let Some(name) = cache.get(&hash)
        && materials[name] == m
    {
        return Ok(json!(name));
    }
    require(
        names.insert(key.to_owned()),
        &format!("generated graphics material name '{key}' already used"),
    )?;
    cache.insert(hash, key.to_owned());
    materials.insert(key.to_owned(), m);
    Ok(json!(key))
}

pub(super) fn lower(
    materials: &mut BTreeMap<String, Material>,
    names: &mut BTreeSet<String>,
    cache: &mut BTreeMap<u64, String>,
    id: &str,
    part: &mut Args,
    file: Option<&Path>,
) -> Result<()> {
    let Some(Value::Array(entries)) = part.remove("_graphics") else {
        return Ok(());
    };
    let base = part
        .get("material")
        .and_then(Value::as_str)
        .and_then(|name| materials.get(name))
        .ok_or("graphics require a declared base material. Add .material(name) to the part")?;
    let mut material = base.clone();
    let projection = part["form"].get("print_on").cloned();
    let mut dims = base.size.or_else(|| size(&part["form"]));
    if let Some(project) = &projection {
        let span: Vec2 = decode(project["span"].clone())?;
        dims = Some(span);
        material.tile = None;
        material.orientation = 0.;
        material.alpha_cutoff = Some(0.5);
        material.masks.clear();
        material.masks.push(decode(
            json!({"id":"clear","rect":[[0,0],[1,1]],"alpha":0}),
        )?);
    }
    let mut signature = DefaultHasher::new();
    part["material"].hash(&mut signature);
    dims.map(|s| s.to_array().map(f32::to_bits))
        .hash(&mut signature);
    entries.hash(&mut signature);
    let hash = signature.finish();
    let mut physical = None;
    for (i, item) in entries.into_iter().enumerate() {
        let Value::Object(mut a) = item else {
            unreachable!()
        };
        let method: String = decode(a.remove("_method").unwrap())?;
        if let Some(tile) = a.remove("tile_size") {
            dims = Some(decode(tile)?);
        }
        if let Some(density) = a.remove("density") {
            material.density = Some(decode(density)?);
        }
        let dims =
            dims.ok_or("cannot infer graphics size on this form. Supply tile_size=[width,height]")?;
        material.size = Some(dims);
        a.entry("id")
            .or_insert_with(|| json!(format!("{method}_{i}")));
        match method.as_str() {
            "label" | "engrave" => {
                let em = a
                    .remove("size")
                    .ok_or("label and engrave need size in physical units")?;
                a.insert("font_size".into(), em);
                if let Some(Value::String(path)) = a.get_mut("font")
                    && let Some(dir) = file.and_then(Path::parent)
                {
                    *path = dir.join(&*path).to_string_lossy().into_owned();
                }
                if method == "engrave" {
                    let depth: f32 = decode(a.remove("depth").unwrap_or(json!(0.00008)))?;
                    require(
                        depth > 0. && !a.contains_key("height"),
                        "engrave requires positive depth instead of height",
                    )?;
                    a.insert("height".into(), json!(-depth));
                    a.entry("ao").or_insert(json!(0.58));
                } else {
                    a.entry("color").or_insert(json!("#FFFFFF"));
                }
            }
            "decal" => {
                if let Some(value) = a.remove("material") {
                    let other = materials
                        .get(value.as_str().ok_or("decal material needs a name")?)
                        .ok_or("unknown decal material")?;
                    a.entry("color").or_insert(json!(other.color));
                    a.entry("metallic").or_insert(json!(other.metallic));
                    a.entry("roughness").or_insert(json!(other.roughness));
                    if let Some(ref glow) = other.emissive {
                        a.entry("emissive").or_insert(json!(glow));
                    }
                }
            }
            "perforate" => {
                if field(part, &mut a, dims)? {
                    physical = Some(material.masks.len());
                }
                // Resolve small holes with six texels across when possible.
                // Keep the longest axis <=2048 including padding so a dense
                // grille cannot auto-allocate more than one 4-Mpx tile.
                if material.density.is_none() {
                    let diameter: f32 = decode(a["perforation"].clone())?;
                    let maximum = 2048. - 2. * material.padding.unwrap_or(2) as f32;
                    let density = (6. / diameter).min(maximum / dims.max_element());
                    if density * dims.max_element() > material.resolution as f32 {
                        material.density = Some(density);
                    }
                }
            }
            _ => unreachable!(),
        }
        if projection.is_some() {
            require(method != "perforate", "print_on supports text and decals")?;
            a.insert("alpha".into(), json!(1.));
        }
        material.masks.push(decode::<Mask>(Value::Object(a))?);
    }
    if projection.is_none() {
        part.entry("uv").or_insert(json!({"mapping":"top"}));
    }
    if let Some(index) = physical {
        let mut near = material.clone();
        near.masks.remove(index);
        if !near.masks.is_empty() {
            let name = install(
                materials,
                names,
                cache,
                hash,
                &format!("{id}__graphics"),
                near,
            )?;
            part.insert("material".into(), name);
        }
        let name = install(
            materials,
            names,
            cache,
            !hash,
            &format!("{id}__baked"),
            material,
        )?;
        part.insert("lod_material".into(), json!({"material":name,"from_lod":1}));
    } else {
        let name = install(
            materials,
            names,
            cache,
            hash,
            &format!("{id}__graphics"),
            material,
        )?;
        part.insert("material".into(), name);
    }
    Ok(())
}
