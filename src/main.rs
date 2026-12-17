mod agent;
mod doctor;
mod feedback;
mod live;
mod observe;
mod pack;
mod recipes;
mod reference;
mod repair;
mod spatial;
use meshwright::camera::View;
use meshwright::{Compiler, Result, diagnostics, export, parse, parse_file, render};
use serde_json::{Value, json};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::PathBuf,
    process::ExitCode,
};

const HELP: &str = "meshwright build FILE [OUTPUT_DIR] [--all-lods] [--texture-lod] [--meshopt] [--ktx2] [--summary] [--strict]
  Build and render accept --out PATH or a positional output. Export full detail, report and PNGs. --all-lods adds coarse GLBs. --texture-lod also reduces their maps. --meshopt and --ktx2 add packed GLBs via native gltfpack.
./mw live [FILE...]                  Serve live browser reviews on loopback (Node 18+)
./mw preview FILE...                 Start or reuse the server and print the live review URL
./mw cost FILE                       Measure source, dependencies, tokens and live GLB
./mw bundle FILE NEW.mesh            Inline literal includes and verify the resulting scene
meshwright stream FILE X Y Z RADIUS TRIANGLES [--out DIR]    Select nearby independent sectors
./mw live --restart | --stop         Restart or stop this checkout’s local server
./mw view FILE... | ./mw open FILE...   Aliases for ./mw preview
meshwright render FILE [OUTPUT.png] --studio PRESET [--width N] [--samples N] [--angle AZ EL] [--hdr FILE|@studio|@loft] [--aperture N] [--bounces N] [--indirect N] [--transparent]
  Studio options include --focus METRES --backdrop HEX --exposure EV --light X Y Z --light-size R --light-power POWER --softbox X Y Z R POWER --grain SCALE
meshwright render FILE --views front,right,top,VIEW.json DIR [WIDTH [PASS]]
meshwright render FILE OUTPUT.png [AZIMUTH ELEVATION WIDTH PASS PART]
meshwright render FILE [OUTPUT.png] --mode PASS [PART]
meshwright render FILE OUTPUT.png --view VIEW.json [PASS [PART]]
meshwright pick FILE X Y --view VIEW.json [PART] [--stack]
meshwright save-view FILE VIEW.json [AZIMUTH ELEVATION WIDTH]
meshwright fit-camera FILE INIT.json VIEW.json
meshwright fit-shape FILE MATCH.json [OUTPUT] [--inspect NEW_DIR] [--lod 0|1|2]
meshwright compare FILE VIEW.json [SILHOUETTE.png]
  Append --lod 0|1|2 to render, pick, inspect, check, compare or textures for a particular level
  Surface passes: zebra[:DEG], curvature[:MAX_PER_M], studio-reflections[:DEG],
  glossy-black, silhouette, section[:FRACTION], overlay:REFERENCE.png
  Material diagnostics: repeat, weather
  Optical passes: beauty, beauty-off (without emission), beauty-opaque (core glTF fallback)
meshwright pick FILE X Y [AZIMUTH ELEVATION WIDTH]
meshwright uv FILE PART OUTPUT.svg [0|1]
meshwright textures FILE OUTPUT_DIR   Write PNG maps and materials.json
./mw materials search|fetch|import    Find CC0 textures or install validated PNGs (Python 3.9+)
meshwright team FILE [SECTION] [--glb OUTPUT.glb]    Check section ownership, attachment frames and budgets
./mw finish-review FILE --view VIEW --out DIR [--pixel X Y] [--cycles]
./mw fit-sections FILE PLAN --out NEW_DIR [--protect ID]
./mw layout PLAN.json                 Solve coupled point constraints and report local degrees of freedom
./mw triangulate MATCH.json           Reconstruct landmarks and report uncertainty
./mw visual-review prepare|reveal     Prepare anonymous images or map findings to agent picks
meshwright guide --task QUERY         Compact authoring recipes
meshwright ops [WORDS...]             Search shape, curve and construction argument names
meshwright describe SYMBOL            Show matching syntax and examples
meshwright examples --feature NAME    Find uses in the example library
meshwright guide [TOPIC]              Print the .mesh guide or a surfacing chapter
meshwright inspect FILE --audit       Inspect fit and planar shading
meshwright check FILE [--summary [--strict] | --explain W301|W303 [--part ID]]
meshwright check FILE --agent [--brief] [--physical] [--since-last] [--strict] [--part ID [--min-visible 0..1] [--pin|--unpin]] [--angle AZ EL] [--out DIR]
meshwright review FILE --visual [OUT]     Multi-angle visual report
meshwright agent FILE                 Revision-scoped requests via JSON lines
meshwright doctor FILE [--physical] [--plan PLAN.json] [--require fits,visibility,...] [--out DIR] [--no-closeups] [--all-lods | --lod N]
meshwright how TASK...
meshwright trace IMAGE.png [--mode dark|light|alpha] [--threshold N] [--index N] [--width-mm N] [--tolerance PX]
meshwright understand FILE [--part ID|--group PREFIX] [--limit N]
meshwright neighbors FILE PART [--limit N]
meshwright space FILE PART [DX DY DZ [METRES]] [--anchor KEY]
meshwright explain FILE PART
meshwright influence FILE PART.anchor [name=step...] [--view NAME] [--protect ID]
meshwright explore FILE name=v1,v2... --out NEW_DIR [--view NAME] [--pass PASS] [--protect ID]
meshwright apply FILE name=value... --out NEW_SIBLING [--protect ID]
meshwright solve FILE PLAN.json [--out NEW_SIBLING]
meshwright nudge FILE PART.anchor DX DY name=min,max... [--view NAME] [--protect ID] [--out NEW_SIBLING]
meshwright handles FILE PART [--triangle INDEX | --point X Y Z] [--lod N]    Trace and probe editable controls
meshwright trial FILE PART NAME=VALUE --out NEW_DIR [--protect ID] [--point X Y Z] [--sections PLAN] [--lod N]
meshwright repair FILE PART [NAME=MIN,MAX ...] [--protect ID] [--width N] [--out NEW_DIR]
meshwright history FILE revision | prepare RECEIPT NAME=VALUE... [--protect ID] [--expect DIGEST]
meshwright history FILE apply|undo|redo RECEIPT
meshwright observe FILE [--surface-pixels N] [--part ID] [--plan PLAN.json] [--out DIR] [--width 128..768] [--limit N] [--no-closeups] [--lod N]
meshwright critique FILE [--part ID] [--plan PLAN.json] [--out DIR] [--limit N] [--no-closeups] [--lod N]
./mw blender FILE [--out DIR] [--live] [--render] [--update BLEND]
./mw render FILE [OUTPUT.png] --engine cycles [--studio product|automotive|softbox]
meshwright explain REVIEW.json --issue N
meshwright inspect FILE --part ID|--group PREFIX [--geometry]
meshwright review FILE [PLAN.json [OUTPUT_DIR]] [--physical] [--strict] [--lod N]    Audit exterior visibility
meshwright inspect FILE [ANCHOR]      Query bounds or an attachment frame
meshwright inspect FILE --surface PART [OTHER_PART]
meshwright inspect FILE --section PART AXIS=STATION [START END] [--lod N]
meshwright inspect FILE --seam PART.EDGE OTHER.EDGE
meshwright check FILE --seam PART.EDGE OTHER.EDGE
meshwright measure FILE FROM TO       Measure two anchors in metres
meshwright schema                     Print the asset JSON Schema
Use - for stdin. Example: meshwright measure tank.json body.top cap.origin";
fn run(args: &[String], debug_dir: &mut PathBuf) -> Result<Value> {
    let [cmd, file, rest @ ..] = args else {
        return Err(HELP.into());
    };
    if let ("explain", [flag, n]) = (cmd.as_str(), rest)
        && flag == "--issue"
    {
        return doctor::explain(file.as_ref(), n);
    }
    if cmd == "repair" {
        return repair::run(file.as_ref(), rest);
    }
    if cmd == "history" {
        return meshwright::matching::history::run(file.as_ref(), rest);
    }
    if cmd == "trace" {
        return meshwright::matching::trace(file.as_ref(), rest);
    }
    if cmd == "team" {
        let (rest, output) = match rest {
            [args @ .., flag, out] if flag == "--glb" => (args, Some(out.as_ref())),
            _ => (rest, None),
        };
        if rest.len() > 1 {
            return Err(HELP.into());
        }
        return meshwright::team::check(file.as_ref(), rest.first().map(String::as_str), output);
    }
    if cmd == "fit-shape" {
        let (rest, lod) = match rest {
            [args @ .., flag, value] if flag == "--lod" => (
                args,
                value
                    .parse::<u8>()
                    .ok()
                    .filter(|&n| n <= 2)
                    .ok_or("expected --lod 0, 1 or 2")?,
            ),
            _ => (rest, 0),
        };
        let (rest, dir) = match rest {
            [args @ .., flag, path] if flag == "--inspect" => (args, Some(path.as_ref())),
            _ => (rest, None),
        };
        if let [plan, output @ ..] = rest
            && output.len() <= 1
            && !output.first().is_some_and(|p| p.starts_with("--"))
        {
            return meshwright::matching::fit(
                file.as_ref(),
                plan.as_ref(),
                output.first().map(AsRef::as_ref),
                dir,
                lod,
            );
        }
        return Err(HELP.into());
    }
    let mut physical = false;
    let mut stack = false;
    let mut strict = false;
    let mut compact = false;
    let mut all_lods = false;
    let mut texture_lod = false;
    let mut packing = pack::Options::default();
    let build_args: Vec<_> = rest
        .iter()
        .filter(|s| {
            if cmd == "pick" && *s == "--stack" {
                stack = true;
                false
            } else if cmd == "review" && *s == "--physical" {
                physical = true;
                false
            } else if cmd == "review" && *s == "--strict" {
                false
            } else if cmd == "build" && *s == "--summary" {
                compact = true;
                false
            } else if cmd == "build" && *s == "--strict" {
                strict = true;
                false
            } else if cmd == "build" && *s == "--all-lods" {
                all_lods = true;
                false
            } else if cmd == "build" && *s == "--texture-lod" {
                all_lods = true;
                texture_lod = true;
                false
            } else if cmd == "build" && *s == "--meshopt" {
                packing.meshopt = true;
                false
            } else if cmd == "build" && *s == "--ktx2" {
                packing.ktx2 = true;
                false
            } else {
                true
            }
        })
        .cloned()
        .collect();
    // Keep positional syntax and allow --out consistently for generated files.
    let mut build_args = build_args;
    if matches!(cmd.as_str(), "render" | "build")
        && let Some(i) = build_args.iter().position(|a| a == "--out")
    {
        build_args.remove(i);
        if i >= build_args.len() || build_args[i].starts_with("--") {
            return Err("expected output path after --out".into());
        }
        let output = build_args.remove(i);
        if matches!(build_args.first().map(String::as_str), Some("--views")) {
            if build_args.len() < 2 {
                return Err("expected a view list after --views".into());
            }
            build_args.insert(2, output);
        } else {
            build_args.insert(0, output);
        }
    }
    let rest = build_args.as_slice();
    let mut source = String::new();
    let mut trace = None;
    let spatial = matches!(
        cmd.as_str(),
        "understand"
            | "neighbors"
            | "space"
            | "explain"
            | "influence"
            | "explore"
            | "nudge"
            | "apply"
    );
    let asset = if cmd == "pick"
        || cmd == "critique"
        || matches!(cmd.as_str(), "observe" | "handles" | "trial")
        || spatial
        || cmd == "inspect"
            && rest
                .first()
                .is_some_and(|s| matches!(s.as_str(), "--part" | "--group"))
    {
        let path = (file != "-").then_some(std::path::Path::new(file));
        if let Some(path) = path {
            source = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        } else {
            io::stdin()
                .read_to_string(&mut source)
                .map_err(|e| e.to_string())?;
        }
        let (asset, controls) = meshwright::parse_for_pick(&source, path)?;
        trace = Some(controls);
        asset
    } else if file == "-" {
        io::stdin()
            .read_to_string(&mut source)
            .map_err(|e| e.to_string())?;
        parse(&source)?
    } else {
        parse_file(file)?
    };
    if let ("build", [output]) = (cmd.as_str(), rest) {
        *debug_dir = PathBuf::from(output);
    } else if asset
        .name
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
    {
        debug_dir.push(&asset.name);
    }
    if cmd == "stream" {
        return meshwright::world::run(&asset, rest);
    }
    let compiler = Compiler::new(&asset)?;
    let (rest, lod) = match rest {
        [rest @ .., flag, level]
            if flag == "--lod"
                && matches!(
                    cmd.as_str(),
                    "render"
                        | "pick"
                        | "compare"
                        | "inspect"
                        | "check"
                        | "textures"
                        | "review"
                        | "doctor"
                        | "critique"
                        | "observe"
                        | "handles"
                        | "trial"
                ) =>
        {
            (
                rest,
                level
                    .parse::<u8>()
                    .ok()
                    .filter(|l| *l <= 2)
                    .ok_or("expected --lod 0, 1 or 2")?,
            )
        }
        _ => (rest, 0),
    };
    let mut scene = compiler.lod(lod)?;
    let summary = json!({"ok":true,"name":asset.name,"instances":scene.parts.len(),"triangles":scene.triangles,"warnings":scene.warnings,"checks":scene.checks});
    match (cmd.as_str(), rest) {
        (_, options) if spatial => spatial::run(
            &agent::Model {
                asset: &asset,
                scene: &scene,
                trace: trace.as_ref().unwrap(),
            },
            file.as_ref(),
            cmd,
            options,
        ),
        ("solve", [plan, opts @ ..]) => {
            let out = match opts {
                [] => None,
                [flag, path] if flag == "--out" => Some(path.as_ref()),
                _ => return Err("use solve FILE PLAN.json [--out NEW_SIBLING]".into()),
            };
            let bytes = fs::read(plan).map_err(|e| e.to_string())?;
            let plan = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            meshwright::matching::experiments::Study {
                asset: &asset,
                scene: &scene,
                file: file.as_ref(),
                lod,
            }
            .solve(plan, out)
        }
        ("handles", [part, opts @ ..]) => {
            let study = meshwright::matching::experiments::Study {
                asset: &asset,
                scene: &scene,
                file: file.as_ref(),
                lod,
            };
            let trace = trace.as_ref().unwrap();
            match opts {
                [] => study.probe_handles(trace, part, None),
                [flag, n] if flag == "--triangle" => study.probe_handles(
                    trace,
                    part,
                    Some(n.parse().map_err(|_| "expected triangle index")?),
                ),
                [flag, x, y, z] if flag == "--point" => {
                    study.probe_point(trace, part, observe::point(x, y, z)?)
                }
                _ => Err("use handles FILE PART [--triangle INDEX | --point X Y Z]".into()),
            }
        }
        ("trial", options) => observe::trial(
            &agent::Model {
                asset: &asset,
                scene: &scene,
                trace: trace.as_ref().unwrap(),
            },
            file.as_ref(),
            lod,
            options,
        ),
        ("observe", options) => observe::Options::parse(options, debug_dir)?.run(
            &agent::Model {
                asset: &asset,
                scene: &scene,
                trace: trace.as_ref().unwrap(),
            },
            file.as_ref(),
            lod,
            None,
            None,
        ),
        ("critique", options) => doctor::critique(
            &asset,
            &scene,
            file.as_ref(),
            debug_dir,
            options,
            lod,
            trace.as_ref(),
        ),
        ("doctor", options) => doctor::run(&asset, &scene, file.as_ref(), debug_dir, options, lod),
        ("inspect", [flag, id, opts @ ..])
            if matches!(flag.as_str(), "--part" | "--group")
                && (opts.is_empty() || opts == ["--geometry"]) =>
        {
            agent::Model {
                asset: &asset,
                scene: &scene,
                trace: trace.as_ref().unwrap(),
            }
            .inspect(
                (flag == "--part").then_some(id),
                (flag == "--group").then_some(id),
                !opts.is_empty(),
                None,
            )
        }
        ("render", [flag, names, dir, opts @ ..]) if flag == "--views" && opts.len() <= 2 => {
            let width = opts
                .first()
                .map_or(Ok(900), |s| s.parse::<usize>().map_err(|_| "invalid width"))?;
            agent::renders(
                &asset,
                &scene,
                &names.split(',').map(String::from).collect::<Vec<_>>(),
                dir.as_ref(),
                width,
                opts.get(1).map_or("beauty", String::as_str),
            )
        }
        ("check", [flag, extra @ ..]) if flag == "--agent" => {
            feedback::check(&asset, &scene, file, lod, extra)
        }
        ("check", []) => Ok(summary),
        ("inspect", [flag]) if flag == "--audit" => {
            Ok(meshwright::warnings::audit(&asset, &scene, lod, false))
        }
        ("check", [flag, extra @ ..])
            if flag == "--summary" && (extra.is_empty() || extra == ["--strict"]) =>
        {
            let mut out = summary;
            out["warnings"] = meshwright::warnings::summary(&scene);
            let audit = meshwright::warnings::audit(&asset, &scene, lod, true);
            if !extra.is_empty() {
                out["ok"] = audit["ok"].clone();
            }
            out["coverage"] = doctor::coverage(&audit, &Value::Null);
            out["review_run"] = json!(false);
            out["source_edges"] = meshwright::review::source_edges(&scene)?;
            out["audit"] = audit;
            Ok(out)
        }
        ("check", [flag, code]) if flag == "--explain" => {
            meshwright::warnings::explain(&scene, code, None)
        }
        ("check", [flag, code, sel, part]) if flag == "--explain" && sel == "--part" => {
            meshwright::warnings::explain(&scene, code, Some(part))
        }
        ("render", [flag, ..])
            if flag == "--studio" || rest.get(1).is_some_and(|s| s == "--studio") =>
        {
            let auto = flag == "--studio";
            let options = &rest[if auto { 1 } else { 2 }..];
            let out = if auto {
                debug_dir.join("studio.png")
            } else {
                PathBuf::from(flag)
            };
            let data = render::studio::render(&asset, &scene, options)?;
            if auto {
                fs::create_dir_all(&*debug_dir).map_err(|e| e.to_string())?;
            }
            fs::write(&out, data).map_err(|e| format!("{}: {e}", out.display()))?;
            Ok(json!({"ok":true,"output":out,"studio":options.first(),"lod":lod}))
        }
        ("review", [flag, dirs @ ..]) if flag == "--visual" && dirs.len() <= 1 => {
            let out = dirs
                .first()
                .map(PathBuf::from)
                .unwrap_or_else(|| debug_dir.join(format!("visual-lod{lod}")));
            render::visual::run(&asset, &scene, &out)
        }
        ("review", options) if options.len() <= 2 => {
            let plan = options.first().map(PathBuf::from).or_else(|| {
                let path = PathBuf::from(file).with_extension("review.json");
                (file != "-" && path.exists()).then_some(path)
            });
            let output = options
                .get(1)
                .map(PathBuf::from)
                .unwrap_or_else(|| debug_dir.join(format!("review-lod{lod}")));
            let run_review = if physical {
                meshwright::review::run_with_physical
            } else {
                meshwright::review::run_for_source
            };
            run_review(
                &asset,
                &scene,
                lod,
                plan.as_deref(),
                &output,
                (file != "-").then_some(file.as_ref()),
            )
        }
        ("save-view", [output, opts @ ..]) if opts.len() <= 3 => {
            let view = render::capture_view(
                &scene,
                opts.get(2)
                    .map_or(Ok(900), |s| s.parse().map_err(|_| "invalid width"))?,
                opts.first()
                    .map_or(Ok(33.), |s| s.parse().map_err(|_| "invalid azimuth"))?,
                opts.get(1)
                    .map_or(Ok(19.), |s| s.parse().map_err(|_| "invalid elevation"))?,
            )?;
            view.save(output)?;
            Ok(json!({"ok":true,"output":output,"view":view}))
        }
        ("fit-camera", [initial, output]) => {
            let (fitted, mut report) = View::read(initial)?.fit(&scene)?;
            fitted.save(output)?;
            report["output"] = json!(output);
            Ok(report)
        }
        ("compare", [path, mask @ ..]) if mask.len() <= 1 => {
            let view = View::read(path)?;
            if view.landmarks.is_empty() && mask.is_empty() {
                return Err("provide landmarks in VIEW.json or a silhouette PNG".into());
            }
            let mut report = view.measure(&scene)?;
            if let Some(path) = mask.first() {
                report["silhouette"] = view.compare_mask(&asset, &scene, path)?;
            }
            report["lod"] = json!(lod);
            Ok(report)
        }
        ("textures", [dir]) => export::write_textures(&asset, &scene, std::path::Path::new(dir)),
        ("inspect", []) => Ok(scene.report()),
        ("inspect" | "check", [flag, a, b]) if flag == "--seam" => {
            let seam = diagnostics::inspect_seam(&scene, a, b)?;
            if cmd == "check" {
                diagnostics::require_seam(&seam)?;
            }
            Ok(json!({"ok":true,"seam":seam}))
        }
        ("inspect", [flag, id, other @ ..]) if flag == "--surface" && other.len() <= 1 => {
            diagnostics::inspect(&scene, id, other.first().map(String::as_str))
        }
        ("inspect", [flag, id, fixed, limits @ ..]) if flag == "--section" => {
            let usage = "expected --section PART u=STATION|v=STATION [START END]";
            let number = |s: &str| s.parse::<f64>().map_err(|_| usage);
            let (axis, station) = fixed.split_once('=').ok_or(usage)?;
            let range = match limits {
                [] => [0., 1.],
                [start, end] => [number(start)?, number(end)?],
                _ => return Err(usage.into()),
            };
            let mut section =
                diagnostics::inspect_section(&asset, &scene, id, axis, number(station)?, range)?;
            section["lod"] = json!(lod);
            Ok(section)
        }
        ("inspect", [key]) => {
            let a = scene.anchor(key)?;
            Ok(json!({"ok":true,"anchor":key,"position":a.p,"normal":a.normal()}))
        }
        ("measure", [a, b]) => scene.measure(a, b),
        ("uv", [part, out, set @ ..]) if set.len() <= 1 => {
            let p = scene
                .parts
                .get(part)
                .ok_or_else(|| format!("unknown instance '{part}'"))?;
            let uv = match set.first().map_or("0", String::as_str) {
                "0" => &p.mesh.uv,
                "1" if !p.mesh.lightmap.is_empty() => &p.mesh.lightmap,
                _ => return Err("select UV set 0 or enable lightmap for set 1".into()),
            };
            fs::write(out, export::uv_svg(uv)).map_err(|e| format!("{out}: {e}"))?;
            Ok(json!({"ok":true,"output":out}))
        }
        ("render", [_, ..]) | ("pick", [_, _, ..]) => {
            let pick = cmd == "pick";
            let auto = !pick && rest[0] == "--mode";
            let opts = &rest[if pick { 2 } else { usize::from(!auto) }..];
            let mut view = None;
            let (opts, pass, id) = match opts {
                [flag, path, extra @ ..]
                    if flag == "--view" && !auto && extra.len() <= if pick { 1 } else { 2 } =>
                {
                    view = Some(View::read(path)?);
                    (
                        &opts[..0],
                        extra.first().map_or("beauty", String::as_str),
                        extra.get(usize::from(!pick)),
                    )
                }
                [flag, pass, ids @ ..] if !pick && flag == "--mode" && ids.len() <= 1 => {
                    (&opts[..0], pass.as_str(), ids.first())
                }
                _ => (
                    opts,
                    opts.get(3).map_or("beauty", String::as_str),
                    opts.get(4),
                ),
            };
            if opts.len() > if pick { 3 } else { 5 } {
                return Err(HELP.into());
            }
            let out = if auto {
                let mode = pass.split(':').next().unwrap();
                PathBuf::from("out")
                    .join(&asset.name)
                    .join(format!("{mode}.png"))
            } else {
                PathBuf::from(&rest[0])
            };
            let angle = |i: usize, default: f32| {
                opts.get(i).map_or(Ok(default), |arg| {
                    arg.parse::<f32>()
                        .map_err(|_| format!("expected angle, got {arg}"))
                })
            };
            let width = opts.get(2).map_or(Ok(900), |arg| {
                arg.parse::<usize>().map_err(|_| "invalid width")
            })?;
            if let Some(id) = id {
                scene.parts.retain(|name, _| name == id);
                if scene.parts.is_empty() {
                    return Err(format!("unknown instance '{id}'"));
                }
            }
            if pick {
                let [x, y] = [&rest[0], &rest[1]].map(|s| {
                    s.parse::<usize>()
                        .map_err(|_| "expected a nonnegative pixel coordinate")
                });
                let view = match view {
                    Some(v) => v,
                    None => render::capture_view(&scene, width, angle(0, 33.)?, angle(1, 19.)?)?,
                };
                return agent::Model {
                    asset: &asset,
                    scene: &scene,
                    trace: trace.as_ref().unwrap(),
                }
                .pick([x?, y?], &view, stack);
            }
            let data = if let Some(view) = &view {
                render::render_view(&asset, &scene, view, pass)?
            } else {
                render::render(&asset, &scene, width, angle(0, 33.)?, angle(1, 19.)?, pass)?
            };
            if auto {
                fs::create_dir_all(out.parent().unwrap()).map_err(|e| e.to_string())?;
            }
            fs::write(&out, data).map_err(|e| format!("{}: {e}", out.display()))?;
            Ok(json!({"ok":true,"output":out,"pass":pass}))
        }
        ("build", [] | [_]) => {
            let dir = rest
                .first()
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from("out").join(&asset.name));
            let plan = PathBuf::from(file).with_extension("review.json");
            let review_level = |level, scene: &mut meshwright::Scene| -> Result<()> {
                let warnings = meshwright::review::quality_warnings(&asset, scene)?;
                scene.warnings.extend(warnings);
                if !asset.review.is_empty()
                    || file != "-"
                        && (plan.exists()
                            || asset.parts.iter().any(|p| {
                                p.hinge.as_ref().is_some_and(|h| h.against.is_some())
                                    || p.reach.is_some()
                                    || p.access.is_some()
                                    || p.joint.is_some()
                                    || p.slide.as_ref().is_some_and(|s| s.against.is_some())
                            })
                            || PathBuf::from(file).with_extension("match.json").exists())
                {
                    let review = meshwright::review::run_for_source(
                        &asset,
                        scene,
                        level,
                        (file != "-" && plan.exists()).then_some(plan.as_path()),
                        &dir.join(format!("review-lod{level}")),
                        Some(file.as_ref()),
                    )
                    .map_err(|e| format!("LOD {level} exterior review: {e}"))?;
                    if review["ok"] == false {
                        let first = &review["issues"][0];
                        let mut detail = String::new();
                        let findings = [
                            "failed_references",
                            "failed_sculpts",
                            "failed_depths",
                            "failed_bends",
                            "unchecked_references",
                            "unchecked_sculpts",
                            "unchecked_depths",
                            "unchecked_bends",
                        ];
                        if let Some(item) = findings.iter().find_map(|k| review[*k].get(0)) {
                            let name = item["name"]
                                .as_str()
                                .or_else(|| item["view"].as_str())
                                .unwrap_or("Review");
                            detail.push_str(&format!(
                                "{name} {}",
                                item["state"].as_str().unwrap_or("failed")
                            ));
                            if let Some(reason) = item["reason"].as_str() {
                                detail.push_str(&format!(" ({reason})"));
                            } else if let Some(error) = item["worst"]["error_px"].as_f64() {
                                detail.push_str(&format!(
                                    " (largest miss {} at {error:.2} px)",
                                    item["worst"]["name"]
                                ));
                            }
                            detail.push_str(". ");
                        } else if first["kind"] == "surface_crossing" {
                            detail.push_str(&format!(
                                "{} crosses {} at {} m. ",
                                first["part"], first["related"][0]["part"], first["position"]
                            ));
                        } else if first["state"] == "failed" {
                            detail.push_str(&format!("{} on {}. ", first["kind"], first["part"]));
                        } else if first["kind"] == "exposure"
                            && let (Some(zone), Some(part)) =
                                (first["zone"].as_str(), first["part"].as_str())
                        {
                            detail.push_str(&format!("{zone} exposes {part}. "));
                        }
                        if let Some(gap) = review["sections"]
                            .as_array()
                            .and_then(|sections| sections.iter().find(|s| s["ok"] == false))
                        {
                            detail.push_str(&format!(
                                "{} to {} gap {:.2} mm. ",
                                gap["lower"],
                                gap["upper"],
                                gap["gap_mm"].as_f64().unwrap()
                            ));
                        }
                        scene.warnings.push(format!(
                            "W406 {} exterior review failures, {} unchecked. {detail}See {}",
                            review["failures"],
                            review["unchecked"].as_u64().unwrap_or(0),
                            review["report"]
                        ));
                    }
                    scene.checks.push(
                        json!({"review":{"ok":review["ok"],"failures":review["failures"],
                        "state":review["state"],"unchecked":review["unchecked"],"coverage":review["coverage"],"candidates":review["candidates"],"report":review["report"],"edge_coverage":review["edge_coverage"]}}),
                    );
                }
                Ok(())
            };
            review_level(0, &mut scene)?;
            let mut report = scene.report();
            report["audit"] = meshwright::warnings::audit(&asset, &scene, 0, false);
            report["coverage"] = doctor::build_coverage(&report);
            report["physical"] = meshwright::review::physical::discover(&asset, &scene, &[]);
            let mut physical = report["physical"].take();
            if let Some(checks) = report["audit"]["fits"].as_array() {
                meshwright::review::physical::prioritize(&scene, &mut physical, checks);
            }
            report["physical"] = physical;
            report["texture_lod"] = json!(texture_lod);
            let mut files = vec![("model.glb", export::glb(&asset, &scene)?)];
            let mut lods = Vec::new();
            let mut lod_reports = Vec::new();
            let extra_levels: &[(u8, &str)] = if all_lods {
                &[(1, "lod1.glb"), (2, "lod2.glb")]
            } else {
                &[]
            };
            for &(lod, file) in extra_levels {
                let mut coarse = compiler.lod(lod).map_err(|e| format!("LOD {lod}: {e}"))?;
                review_level(lod, &mut coarse)?;
                if texture_lod {
                    coarse.reduce_textures(lod)?;
                }
                lods.push(
                    json!({"file":file,"triangles":coarse.triangles,"warnings":coarse.warnings}),
                );
                let mut metrics = lods.last().unwrap().clone();
                metrics["checks"] = json!(coarse.checks);
                metrics["audit"] = meshwright::warnings::audit(&asset, &coarse, lod, false);
                metrics["coverage"] = doctor::build_coverage(&metrics);
                lods.last_mut().unwrap()["coverage"] = metrics["coverage"].clone();
                metrics["seams"] = json!(coarse.seams());
                metrics["sculpts"] = Value::Array(coarse.sculpts());
                metrics["costs"] = diagnostics::costs(&coarse);
                lod_reports.push(metrics);
                if compact {
                    lods.last_mut().unwrap()["warnings"] = meshwright::warnings::summary(&coarse);
                }
                files.push((file, export::glb(&asset, &coarse)?))
            }
            // Surface measurements in the CLI even when only a coarse LOD fails.
            // Keep the full build available for inspecting and repairing a missed fit.
            let mut failed = Vec::new();
            let mut failed_reviews = Vec::new();
            for (lod, metrics) in std::iter::once(&report)
                .chain(lod_reports.iter())
                .enumerate()
            {
                for check in metrics["checks"].as_array().into_iter().flatten() {
                    if check["review"]["ok"] == false {
                        failed_reviews.push(json!({"lod":lod,"review":check["review"]}));
                    }
                }
                if metrics["audit"]["ok"] == false {
                    let audit = &metrics["audit"];
                    let samples: Vec<_> = audit["fits"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|f| f["ok"] == false)
                        .take(3)
                        .collect();
                    failed.push(json!({"lod":lod,"count":audit["failed_fits"],"fits":samples}));
                }
            }
            report["lods"] = Value::Array(lod_reports);
            if strict && (!failed.is_empty() || !failed_reviews.is_empty()) {
                report["ok"] = json!(false);
            }
            if packing.meshopt || packing.ktx2 {
                let mut packed = Vec::new();
                for (i, name) in ["model.packed.glb", "lod1.packed.glb", "lod2.packed.glb"]
                    .into_iter()
                    .take(files.len())
                    .enumerate()
                {
                    let (source, bytes) = &files[i];
                    let (data, required) = packing
                        .encode(bytes)
                        .map_err(|e| format!("{source}: {e}"))?;
                    packed.push(json!({"file":name,"bytes":data.len(),"source_bytes":bytes.len(),"extensions_required":required}));
                    files.push((name, data));
                }
                report["packed"] = json!(packed);
            }
            files.push((
                "report.json",
                serde_json::to_vec_pretty(&report).map_err(|e| e.to_string())?,
            ));
            let (preview, sheet) = render::previews(&asset, &scene)?;
            files.push(("preview.png", preview));
            files.push(("sheet.png", sheet));
            fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            for (name, data) in files {
                fs::write(dir.join(name), data).map_err(|e| format!("{name}: {e}"))?
            }
            let mut result = summary;
            result["physical"] = meshwright::review::physical::brief(
                &report["physical"],
                if compact { 1 } else { 3 },
            );
            result["coverage"] = report["coverage"].clone();
            if let Some(edges) = scene
                .checks
                .iter()
                .find_map(|check| check["review"].get("edge_coverage"))
                .filter(|v| !v.is_null())
            {
                result["edge_coverage"] = edges.clone();
            } else if compact {
                result["source_edges"] = meshwright::review::source_edges(&scene)?;
            }
            if let Some(packed) = report.get("packed") {
                result["packed"] = packed.clone();
            }
            if !failed_reviews.is_empty() {
                result["failed_reviews"] = json!(failed_reviews);
                result["ok"] = json!(!strict);
            }
            if !failed.is_empty() {
                result["failed_fits"] = json!(failed);
                result["ok"] = json!(!strict);
            }
            result["warnings"] = if compact {
                meshwright::warnings::summary(&scene)
            } else {
                json!(scene.warnings)
            };
            result["checks"] = json!(scene.checks);
            result["output"] = json!(dir);
            result["lods"] = json!(lods);
            Ok(result)
        }
        _ => Err(HELP.into()),
    }
}
fn main() -> ExitCode {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if let [cmd, file] = args.as_slice()
        && cmd == "agent"
    {
        return if agent::run(file.as_ref()).is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    if let [cmd, file] = args.as_slice()
        && cmd == "live-worker"
    {
        return if live::watch(file.as_ref()).is_ok() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }
    if let [cmd, file, options @ ..] = args.as_slice()
        && cmd == "live-glb"
    {
        // Keep binary data on stdout, dependencies and diagnostics on stderr.
        let mut deps = Vec::new();
        let mut grooms = vec![];
        let result = meshwright::parse_tracked(file.as_ref(), &mut deps).and_then(|asset| {
            let scene = Compiler::new(&asset)?.lod(0)?;
            match options {
                [] => (),
                [flag, path, scale] if flag == "--groom" => {
                    grooms = meshwright::appearance::write_grooms(
                        &asset,
                        &scene,
                        path.as_ref(),
                        scale.parse().map_err(|_| "invalid groom scale")?,
                    )?;
                }
                _ => return Err("live-glb FILE [--groom DIR SCALE]".into()),
            }
            export::glb(&asset, &scene)
        });
        eprintln!(
            "{}",
            json!({"dependencies":deps,"grooms":grooms,"error":result.as_ref().err()})
        );
        return match result {
            Ok(bytes) if io::stdout().write_all(&bytes).is_ok() => ExitCode::SUCCESS,
            _ => ExitCode::FAILURE,
        };
    }
    if args.is_empty() || matches!(args[0].as_str(), "--help" | "-h") {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    if let Some(result) = reference::query(&args) {
        return match result {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("{}", json!({"ok":false,"error":error}));
                ExitCode::FAILURE
            }
        };
    }
    if args == ["schema"] {
        print!("{}", include_str!("../asset.schema.json"));
        return ExitCode::SUCCESS;
    }
    let mut debug_dir = PathBuf::from("out");
    match run(&args, &mut debug_dir) {
        Ok(v) => {
            println!("{v}");
            if (matches!(
                args[0].as_str(),
                "check"
                    | "build"
                    | "doctor"
                    | "critique"
                    | "observe"
                    | "explore"
                    | "influence"
                    | "solve"
                    | "history"
                    | "repair"
            ) || args[0] == "review" && args.iter().any(|a| a == "--strict"))
                && v["ok"] == false
            {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(e) => {
            eprintln!("{}", diagnostics::error_report(&e, &debug_dir));
            ExitCode::FAILURE
        }
    }
}
