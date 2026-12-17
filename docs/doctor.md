# Inspect and verify a model

Use `./mw doctor FILE` for the first review before export. Read `status`, then open the first level’s `overview`, `causes` and `closeups`. A `discovery_only` result means the engine found no declared fit or plan to verify. Even with `ok:true`, inspect the `untested` list before delivery. Look at the isolated and assembled images together. Check the lowest frontal view of repeated surfaces, the side silhouette, and face-on graphics. An inferred obstruction or sloping part is a lead. Decide what must stay visible, aligned or clear and save those tests in `NAME.review.json`. Use the viewer's **Review tests** panel to draft a first-hit ray or crossing test.

```sh
./mw doctor examples/motor.mesh --out target/motor-check
./mw render examples/motor.mesh --views low,right,top target/motor-angles 640 clay
./mw inspect examples/motor.mesh --group shaft --geometry
```

## Start with the highest priority features

`./mw critique FILE` runs the same plan, fit audit and physical discovery as doctor at the selected level. It opens no viewer and changes no model. It writes one short JSON answer to stdout and a full `lod0/critique.json` beside the review and physical reports. Use the same command on a JSON asset. Declarative source expressions are available for .mesh inputs.

```sh
./mw critique examples/Viper.mesh --out target/panes --limit 3
./mw critique examples/stratocaster.mesh --part guitar_output_cup --limit 1 --out target/cup
./mw critique examples/coachwork.mesh --no-closeups
```

Check these fields in order.

1. `status`, `failed_fits`, `review_failures` and `unchecked` describe the gate. Explicit failures and unchecked requirements block delivery with exit 1. Discovery candidates are advisory. A clean discovery scan leaves `status` at `discovery_only` when no fit or plan ran.
2. `edge_coverage` reports full-span seam verification, failed edges, intentional exceptions and unverified edges. Every retained skin contributes four edges. A possible neighbor discovered from the mesh cannot verify a seam. Check `untested` for entire categories outside the review and `physical_scan_truncated` and `physical_groups_omitted` for scan limits. Doctor returns the same edge counts per level.
3. `priorities` defaults to six entries. Declared failures and unchecked requirements precede visual leads. Repeated kinds have lower priority in discovery. Transmissive skin inflections receive extra weight. Candidates with matching names after removing a radial index, trailing number and L/R prefix before a capital share one representative. This heuristic can combine unrelated names. The full report lists the grouped members, observations and detailed evidence. Explicit failures remain independent.
4. Each saved `sheet` compares the assembled part with its isolation, camera depth, reflected stripes, curvature and a silhouette or transmitted grid. Orange pixels in depth are covered by another first hit, including glass. Pale blue lies closer to the camera. The complete `evidence` includes the most frequent blocker and maximum depth behind that blocker. A blocker can be intentional. The saved `view.json` works with pick on the assembly. Compare the section plots below the images and inspect exact sample data in `sections.json`.
5. Use `source` to locate the declaration. `dependency` is a lexical lead, which may affect placement or appearance. Check the full `authored` record before editing a parameter. `number` links to an issue in the sibling review.json. Some findings have no instance, for example an unchecked reference. Look for an existing overlay or the named check in the report.

`--part ID` promotes the named instance even if no advisory selected it. This changes presentation order only. All declared checks still run. Use `--limit 1` for the one requested feature, or 1 to 32 for a longer list. `--no-closeups` skips the extra feature sheets. Plan evidence can still be written. Use `--plan PLAN.json` to override the sibling file and trailing `--lod N` to change the selected level. Only use evidence paths returned for this run.

### Interpreting shape and glass diagnostics

The automatic section screen samples the compiled outer skin along both design coordinates at 0, 0.25, 0.5, 0.75 and 1. For each complete section it uses nine world-space positions. The local elevation plane contains the section chord and the area-weighted front direction of the part. Opposite accumulated turns of at least two degrees each flag a possible reversal. Turns below 0.2 degrees are ignored. Interrupted runs are skipped. The plotted traces share a millimetre scale for normal departure from each chord. This sparse test can miss local dents and will flag some intentional S shapes. Lock the intended behavior with a [review plan](review.md).

The grid diagnostic isolates one transmissive part. It traces orthographic rays through the first entrance and exit of its actual triangles, using smooth normals and the material IOR. A square grid sits one view span behind the target. Red marks unresolved rays, including total internal reflection or a missing exit. `p95_shift_px` is the 95th percentile displacement of resolved samples at 384 pixels. Compare the same camera and grid distance between edits. This is a geometric optics probe. It ignores coatings, texture relief, attenuation, masks and subsequent interfaces. The stripe view tests reflection separately. Distorted stripes can coexist with nearly straight transmitted lines.

## Physical inspection

`./mw doctor FILE --physical` adds up to six [assembly sheets](assembly.md) and reusable camera files to each level with close-ups enabled. The full ranked list is in `lod0/physical.json`. Explicit access, joint, reach and travel failures come first. Use `--require joints,travel` when both relationships should have authored coverage. The advisory scan runs on ordinary builds and doctor runs too. Check `scan_truncated` and `omitted_groups` before relying on a short list.

## Delivery checks

`doctor` reads a sibling review plan or an explicit `--plan PLAN.json`, as well as a sibling match plan if available. It runs the fit audit and review, including automatic discovery. A failure, an unchecked requirement or a missing required category gives exit 1. The default permits untested categories. Use `--require` with a comma-separated list to insist that each category ran on each requested LOD. Require only relationships that the design actually needs. A category count does not establish that every intended instance was covered. Specify IDs or patterns in the [plan](review.md).

```sh
./mw doctor examples/MacintoshClassic.mesh --plan docs/classic-review/engine.json \
  --all-lods --require profiles,row_profiles,access,visibility,alignments,clearance \
  --out target/doctor-exercise
./mw explain target/doctor-exercise/lod0/review.json --issue 1
```

That fixture deliberately fails. The original source stays unchanged. All three levels should flag sloping crowns, flat placement, a blocked connector and a vertical badge offset. The thresholds are test choices. A true flat keyboard can specify a sag range around zero. Record an intentional offset explicitly. For camera matching, set a [fixed reference](matching.md), keep a second view out of the fit and require `references`.

- `--all-lods` runs levels 0, 1 and 2. Use trailing `--lod N` to check just one. Only the first level produces automatic close-ups. Use `--no-closeups` for a faster iteration.
- `doctor.json` holds up to six grouped causes per level and prioritizes distinct failure types. Each `issue` is a one-based index in the linked `review.json`. Where a saved camera and crop are available, `issue-001.json` and `issue-001.png` belong to issue 1. Use the paths in the report. Each run replaces files by name. Use separate output directories for evidence you want to keep.
- `coverage` distinguishes passed, failed, unchecked and untested. `fits` counts explicit fits. `clearance` counts pairs. `visibility` counts explicit allow or deny zones. `profiles` and `access` count selected instances. `row_profiles` and `alignments` count authored relationships. See [review](review.md) for all categories. Failed fit examples and reference overlays are separate from numbered geometric issues.
- `check FILE --summary --strict` checks fits and reports review coverage as untested. Use `review FILE --strict` to gate on the review alone. Plain `review` retains its existing process status and reports the verdict in JSON. `build FILE --summary --strict` checks full detail by default or all levels with `--all-lods`, and exports the results even on measured failures.

## Find the editable cause

`inspect FILE --part ID` returns the instance's bounds, cost, material and source. Use `--group PREFIX` for a family. Add `--geometry` to include local bounds, route, resolved modifiers, placement, source line ranges, assembly and loop bindings, and vector label metrics. For bends, dishes, twists, tapers and flares, `design.deformation` records the affected interval and largest vertex displacement measured at that step, with a zero-based modifier index. Geometry distances are metres, rotations are degrees and vector label metrics are millimetres. Bindings contain evaluated values. Their original units depend on the expression. Up to 32 names are shown per scope. Large tables are summarized.

`pick FILE X Y --view CAMERA.json --stack` follows a fixed pixel through up to eight distinct instances, returning the nearest hit and `behind` in order. This removes entire instances between hits. Use a section to examine the far wall of a single part. For a marked crop pass its `crop_pixel` and its saved `view`. Use the latest source that produced the crop or an unchanged agent revision.

`render FILE --views front,right,CAMERA.json DIR [WIDTH [PASS]]` writes ordered image and camera pairs using one compiled scene. Choose 1 to 32 views. Built-ins are hero, front, low, rear, back, left, right, top and bottom. Width sets the built-in resolution. Saved cameras retain their resolution and crop. Paths are relative to the working directory. Both `render` and `build` also accept `--out PATH` in place of their positional output.

## Persistent JSON lines

Run `./mw agent FILE`. Write one JSON request per line on stdin, read one JSON response per line on stdout, and close stdin to stop. Use the [request schema](agent.schema.json). The first request should be a reload. For example, with `examples/motor.mesh` open, send these lines in order.

```jsonl
{"op":"reload"}
{"op":"inspect","revision":1,"group":"shaft","geometry":true}
{"op":"render","revision":1,"views":["hero","right"],"width":320,"out":"target/angles"}
{"op":"pick","revision":1,"width":320,"x":160,"y":160,"view":"hero","stack":true}
{"op":"review","revision":1,"out":"target/r1","closeups":true}
{"op":"critique","revision":1,"out":"target/r1-features","limit":2}
{"op":"reload","revision":1,"lod":0}
{"op":"batch","revision":2,"requests":[{"op":"inspect","changed":true},{"op":"review","out":"target/r2","require":["fits"]}]}
```

A successful reload increments the revision, including when nothing changed. It reports changed and removed IDs and a reused-instance count. A failed edit leaves the previous snapshot available. Set `revision` to reject stale requests. Inputs such as plan files and camera JSON are read at query time. Use stable copies if they can change concurrently. The agent reports `elapsed_ms` per request and returns errors as JSON. Batch accepts up to 32 independent queries on the same revision. Review close-ups default off in the worker.

Every review recomputes first hits and swept access against the current scene. Clearance reselects pairs and checks their current bounds. Only triangle crossings for unchanged mesh identities, transforms, pair order and tolerance are reused. `reused_crossing_tests` counts these narrow-phase hits. All covered pairs stay in the reported totals. Use a clean strict build for export.

Use `{"op":"reload","compact":true}` for counts in place of instance lists. Follow it with `{"op":"feedback","part":"neckline","min_visible":0.55}` for content changes and a visibility gate. The cached expression count measures reused numerical evaluations. See [edit feedback](feedback.md).

## Repeat the edit benchmark

After a release build, run `python3 scripts/bench_agent.py`. The 17-instance benchmark moves an occluder, changes key width and resizes lettering in a temporary scene. It compares each PNG, review verdict, coverage, geometric measurements and camera observations with fresh processes. Results include p50 and p95 from the end of the source write to a 192-pixel PNG, to completed inspection and review, and response bytes. Cold timing includes two fresh processes, one for rendering and one for doctor. These measurements exclude the live browser, watcher and full export.

For a separate usability trial, give a new agent the original photo and test source without the diagnosis or review plan. Record the time to first useful view, findings before opening the plan, incorrect alerts, extra scripts and revisions. Then reveal the plan, vary one dimension and measure time to restored coverage. Compare with controls in `tests/agent_workflow.rs` and `tests/review_probes.rs`. This trial needs an independent session.
