# Inspect and verify a model

Use `./mw doctor FILE` for the first review before export. Read `status`, then open the first level’s `overview`, `causes` and `closeups`. A `discovery_only` result means the engine found no declared fit or plan to verify. Even with `ok:true`, inspect the `untested` list before delivery. Look at the isolated and assembled images together. Check the lowest frontal view of repeated surfaces, the side silhouette, and face-on graphics. An inferred obstruction or sloping part is a lead. Decide what must stay visible, aligned or clear and save those tests in `NAME.review.json`. Use the viewer's **Review tests** panel to draft a first-hit ray or crossing test.

```sh
./mw doctor examples/motor.mesh --out target/motor-check
./mw render examples/motor.mesh --views low,right,top target/motor-angles 640 clay
./mw inspect examples/motor.mesh --group shaft --geometry
```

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
- `check FILE --summary --strict` checks fits and reports review coverage as untested. Use `review FILE --strict` to gate on the review alone. Plain `review` retains its existing process status and reports the verdict in JSON. `build FILE --summary --strict` checks all LODs and exports the results even on measured failures.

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
{"op":"reload","revision":1,"lod":0}
{"op":"batch","revision":2,"requests":[{"op":"inspect","changed":true},{"op":"review","out":"target/r2","require":["fits"]}]}
```

A successful reload increments the revision, including when nothing changed. It reports changed and removed IDs and a reused-instance count. A failed edit leaves the previous snapshot available. Set `revision` to reject stale requests. Inputs such as plan files and camera JSON are read at query time. Use stable copies if they can change concurrently. The agent reports `elapsed_ms` per request and returns errors as JSON. Batch accepts up to 32 independent queries on the same revision. Review close-ups default off in the worker.

Every review recomputes first hits and swept access against the current scene. Clearance reselects pairs and checks their current bounds. Only triangle crossings for unchanged mesh identities, transforms, pair order and tolerance are reused. `reused_crossing_tests` counts these narrow-phase hits. All covered pairs stay in the reported totals. Use a clean strict build for export.

Use `{"op":"reload","compact":true}` for counts in place of instance lists. Follow it with `{"op":"feedback","part":"neckline","min_visible":0.55}` for content changes and a visibility gate. The cached expression count measures reused numerical evaluations. See [edit feedback](feedback.md).

## Repeat the edit benchmark

After a release build, run `python3 scripts/bench_agent.py`. The 17-instance benchmark moves an occluder, changes key width and resizes lettering in a temporary scene. It compares each PNG, review verdict, coverage, geometric measurements and camera observations with fresh processes. Results include p50 and p95 from the end of the source write to a 192-pixel PNG, to completed inspection and review, and response bytes. Cold timing includes two fresh processes, one for rendering and one for doctor. These measurements exclude the live browser, watcher and full export.

For a separate usability trial, give a new agent the original photo and test source without the diagnosis or review plan. Record the time to first useful view, findings before opening the plan, incorrect alerts, extra scripts and revisions. Then reveal the plan, vary one dimension and measure time to restored coverage. Compare with controls in `tests/agent_workflow.rs` and `tests/review_probes.rs`. This trial needs an independent session.
