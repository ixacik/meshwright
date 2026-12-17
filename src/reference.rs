//! Small, local discovery commands. Return just the syntax a caller needs.
use meshwright::Result;
use std::path::Path;
macro_rules! chapters {
    ($($topic:literal),*) => {&[$(($topic,include_str!(concat!("../docs/",$topic,".md")))),*]};
}
const CHAPTERS: &[(&str, &str)] = chapters!(
    "AGENT",
    "quick",
    "intelligence",
    "observe",
    "units",
    "fit-sections",
    "constraints",
    "intent",
    "history",
    "repair",
    "organic",
    "native",
    "implicit",
    "construction",
    "appearance",
    "cloth",
    "fields",
    "world",
    "validation",
    "blender",
    "feedback",
    "realism",
    "assembly",
    "authoring",
    "composition",
    "team",
    "adaptive",
    "shading",
    "python",
    "studio",
    "curves",
    "plate",
    "graphics",
    "viewer",
    "surfacing",
    "profiles",
    "patch",
    "blend",
    "bake",
    "regions",
    "openings",
    "finishes",
    "export",
    "optics",
    "masks",
    "matching",
    "camera",
    "diagnostics",
    "review",
    "doctor",
    "direction",
    "depth",
    "benchmarks"
);
fn guide(topic: &str) -> Result<String> {
    CHAPTERS
        .iter()
        .find(|(t, _)| *t == topic)
        .map(|(_, text)| text.to_string())
        .ok_or_else(|| {
            format!(
                "Guide topics: {}",
                CHAPTERS
                    .iter()
                    .map(|(t, _)| *t)
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        })
}
fn tasks(query: &str) -> Result<String> {
    let q = query.to_ascii_lowercase();
    let mut out = guide("quick")?;
    let mut found = false;
    for (keywords, tip) in [
        (
            "repair fix undo redo edit handles control trial",
            "Source edits • Use handles FILE PART for measured controls, trial FILE PART NAME=VALUE --out NEW_DIR to preview one, or repair FILE PART for bounded alternatives. Read guide repair and guide history for guarded acceptance and undo.",
        ),
        (
            "mount fit assembly collision physical clearance slide ladder array distribute reach joint band",
            "Assembly • Fit a rotated row with .distribute(8,panel.top,margin=2mm), constrain insertion with .joint(panel,1mm,\"y\") and inspect with doctor FILE --physical. See guide assembly.",
        ),
        (
            "guitar instrument hardware engraving realism mounting lettering",
            "Fittings and marks • Use .seat for contact, .nest for a matching pocket, landmarks for lofts and print_on for curved lettering. See guide realism and examples/stratocaster.mesh.",
        ),
        (
            "statue sculpture drapery parametric surface organic portrait garment",
            "Organic forms • Use envelope for branching shapes or indexed for subdivided cages. Read guide organic and guide cloth. A block fn can combine pchip profiles, gauss relief and named controls. Pass it to parametric with lod_error to close the rings. Use .conform, .drape, .wrap or .follow_edge to seat details. Read guide curves and surfacing. See examples/liberty-compact.mesh.",
        ),
        (
            "weather weathering patina repetition runoff oxidation stone materials",
            "Weathering • Use .instance_variation(hue=0.05,value=0.2,phase=1) for masonry, .macro_noise and .runoff for assembly-scale stains. Inspect repeat and weather passes. Read guide finishes.",
        ),
        (
            "observe proposal delta changed feedback tokens agent occlusion",
            "Edit feedback • Run observe FILE for three pickable views or send propose in an agent session. See guide observe. Run check FILE --agent --since-last --out target/edits. Add --part ID --min-visible 0.6 to test visibility. Read guide feedback.",
        ),
        (
            "agent review diagnosis coverage doctor inspect delivery verify performance",
            "Inspection • Run doctor FILE and inspect coverage and closeups. Add a review plan for intended relationships and require the relevant categories. Read guide doctor for persistent requests, batches and stack picks.",
        ),
        (
            "keyboard legend dish crown badge socket",
            "Controls • Use examples/components/controls.mesh with .dish, .follow, legend_grid and legend_uv. Attach printed marks to .ink and connectors to .floor. Read guide graphics, composition and review.",
        ),
        (
            "team parallel agents ownership section",
            "Parallel authoring • Use guide team and a .team.json plan to compile each owned section in isolation. See examples/gt3rs-native.team.json.",
        ),
        (
            "faceting choppy silhouette aero",
            "Surface quality • Use guide adaptive for fair_sample and fair_grid. Verify clearance_groups and contact in guide review.",
        ),
        (
            "electronic device keyboard laptop computer housing mechanical machinery product hard-surface industrial enclosure machining port",
            "Machined products • Use plate for a deck, bevel for a lip, and one shared outline for each opening and insert. Apply .shading(\"machined\") on planar parts. Place a repeated assembly with .array or .grid. Use the electronics library and inspect examples/macbook-compact.mesh. Read guide plate, graphics and composition.",
        ),
        (
            "chair furniture fabric upholstery sofa sling cushion",
            "Furniture • Shape a continuous profile_sweep around a spine. Use a fn to vary section width and lift, mirror the leg assemblies and check contact_groups. See examples/ribbon-chair.mesh and guide curves.",
        ),
        (
            "vehicle automotive car bonnet organic curved surface sculpture sculpt wheel spoke",
            "Freeform • Start with guide rails and a patch or network_surface. Sculpt the crown before cutting holes. Span and join surfaces for tangent or curvature continuity. Check zebra and studio-reflections:45. See guide patch, regions and profiles, and examples/bonnet.mesh or examples/alloy.mesh.",
        ),
        (
            "material texture labels graphics font engraving glass paint plastic metal finish",
            "Finishes • Give masks a physical size, inspect UVs, then choose a finish or imported maps. Check albedo, roughness, metallic, normals and emissive separately. See guide graphics, masks, finishes and optics.",
        ),
        (
            "render photo camera visual studio lighting review",
            "Review • Run render FILE --studio product --samples 8 for a first shot. Save the camera before editing. See guide camera, studio and review.",
        ),
        (
            "array repeat build assembly pattern grid parametric hinge architectural building layout",
            "Assemblies • Define a component with local members, call it once per station in a bounded for block, and reference generated IDs by suffix. See guide composition and curves.",
        ),
    ] {
        if keywords.split_whitespace().any(|k| {
            q.split(|c: char| !c.is_alphanumeric() && c != '-')
                .any(|w| w == k || w.strip_suffix('s') == Some(k))
        }) {
            out.push('\n');
            out.push_str(tip);
            out.push('\n');
            found = true;
        }
    }
    if !found {
        out.push_str("\nTry describe NAME or examples --feature NAME to find relevant syntax.\n");
    }
    Ok(out)
}
fn examples(feature: &str) -> Result<String> {
    let feature = feature.trim_start_matches('.');
    if feature.is_empty()
        || !feature
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err("Expected one feature name".into());
    }
    let mut rows = Vec::new();
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let uses = |line: &str| {
        // String contents include literal # colours, filenames and labels.
        line.split('"')
            .step_by(2)
            .take_while(|part| !part.trim_start().starts_with('#'))
            .any(|part| {
                part.split('#')
                    .next()
                    .unwrap()
                    .split(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                    .any(|w| w == feature)
            })
    };
    let mut files = Vec::new();
    for sub in ["", "components", "materials", "stratocaster"] {
        if let Ok(entries) = std::fs::read_dir(dir.join(sub)) {
            files.extend(
                entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.extension().is_some_and(|ext| ext == "mesh")),
            );
        }
    }
    // Prefer small, reusable sources over large generated point lists.
    files.sort_by_cached_key(|p| (p.metadata().map_or(u64::MAX, |m| m.len()), p.clone()));
    for path in files {
        if let Ok(text) = std::fs::read_to_string(&path)
            && let Some((i, line)) = text.lines().enumerate().find(|(_, l)| uses(l))
        {
            rows.push(format!(
                "examples/{}:{}  {}",
                path.strip_prefix(&dir).unwrap().display(),
                i + 1,
                line.trim().chars().take(180).collect::<String>()
            ));
        }
        if rows.len() == 8 {
            break;
        }
    }
    // Installed binaries still carry the runnable examples in the guide.
    if rows.is_empty() {
        for &(chapter, text) in CHAPTERS {
            for block in text.split("```python").skip(1) {
                if let Some(line) = block.split("```").next().unwrap().lines().find(|l| uses(l)) {
                    rows.push(format!(
                        "[guide {chapter}] {}",
                        line.trim().chars().take(180).collect::<String>()
                    ));
                }
                if rows.len() == 8 {
                    return Ok(rows.join("\n"));
                }
            }
        }
    }
    if rows.is_empty() {
        Err(format!("No example for {feature}"))
    } else {
        Ok(rows.join("\n"))
    }
}
fn describe(name: &str) -> Result<String> {
    let name = name.trim_start_matches('.');
    if name.is_empty() {
        return Err("Expected a feature name".into());
    }
    let mut lines = Vec::new();
    let needle = format!("{name}(");
    for &(chapter, text) in CHAPTERS {
        for l in text.lines() {
            let l = l.trim();
            if (l.contains(&needle) || l.contains(&format!("`{name}`")))
                && (l.starts_with('|')
                    || l.starts_with('-')
                    || l.starts_with('`')
                    || l.contains(&needle))
            {
                let score = if l.starts_with(&format!("| `{needle}"))
                    || l.starts_with(&format!("| `.{needle}"))
                {
                    0
                } else if l.starts_with(&format!("- `.{needle}"))
                    || l.starts_with(&format!("`{needle}"))
                {
                    1
                } else if l.starts_with('|') || l.starts_with('-') {
                    2
                } else {
                    3
                };
                lines.push((score, chapter, l));
            }
        }
    }
    lines.sort_by_key(|r| r.0);
    if lines.is_empty() {
        return guide(name);
    }
    Ok(lines
        .iter()
        .take(5)
        .map(|(_, chapter, s)| {
            format!(
                "[guide {chapter}] {}",
                s.chars().take(320).collect::<String>()
            )
        })
        .collect::<Vec<_>>()
        .join("\n"))
}
fn operators(query: &[String]) -> Result<String> {
    use meshwright::signatures::{CONSTRUCTION, CURVE, SHAPE};
    let words = query
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect::<Vec<_>>();
    let mut list = Vec::new();
    for (family, entries) in [
        ("shape", SHAPE),
        ("construction", CONSTRUCTION),
        ("curve", CURVE),
    ] {
        for (name, args) in entries {
            let sig = format!(
                "{family} {name}({})",
                if *name == "path" {
                    "...".into()
                } else {
                    args.join(",")
                }
            );
            if words.iter().all(|w| sig.contains(w)) {
                list.push(sig);
            }
        }
    }
    if list.is_empty() {
        return Err(
            "No matching signature. Try mw describe NAME for modifiers, math and field operations"
                .into(),
        );
    }
    Ok(list.join("\n"))
}

pub fn query(args: &[String]) -> Option<Result<String>> {
    match args {
        [cmd, q @ ..] if cmd == "ops" => Some(operators(q)),
        [cmd, q @ ..] if cmd == "how" => {
            let query = q.join(" ");
            Some(crate::recipes::lookup(&query).map_or_else(|| tasks(&query), Ok))
        }
        [cmd] if cmd == "guide" => Some(guide("AGENT")),
        [cmd, topic] if cmd == "guide" => Some(guide(topic)),
        [cmd, flag, q @ ..] if cmd == "guide" && flag == "--task" && !q.is_empty() => {
            Some(tasks(&q.join(" ")))
        }
        [cmd, symbol] if cmd == "describe" => Some(describe(symbol)),
        [cmd, flag, feature] if cmd == "examples" && flag == "--feature" => Some(examples(feature)),
        _ => None,
    }
}
