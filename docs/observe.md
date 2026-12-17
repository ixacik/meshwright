# Inspect the result of an edit

Keep the [web viewer](viewer.md) open while editing. Run observation for a compact set of views, pickable coordinates, changes, ranked diagnostics and coverage gaps. Both .mesh and JSON assets use the same path.

```sh
./mw preview examples/motor.mesh
./mw observe examples/motor.mesh --out target/survey --width 320
./mw observe examples/motor.mesh --part rail --limit 2 --out target/rail
```

Open `target/survey/lod0/survey.png` and read `observation.json` in the same folder. The survey tries nine directions and chooses three using first-hit coverage and camera separation. A part focus narrows the framing and leaves the rest of the assembly in place. Small or hidden parts can still be missed. The first-hit count measures sampled visibility only. Increase the width from the default 320 (range 128–768) or focus a part for a closer look. Use `--no-closeups` to skip additional diagnostic images.

`visibility.json` lists unseen IDs and gives each sampled ID a pixel and view under `best_samples`. Use the saved individual view JSON and the pixel in that view to replay a pick. The sheet includes borders and captions. Its coordinates differ from the view. A single pixel can establish visibility even if it is too small to judge the shape. Inspect the model at full detail before approving it.

## From a pick to a source edit

```sh
./mw handles examples/CoachworkStudy.mesh outlet_wall
./mw handles examples/CoachworkStudy.mesh outlet_wall --triangle 4
./mw handles examples/BranchStudy.mesh branch --point .05092 .02380 .02004
./mw trial examples/CoachworkStudy.mesh outlet_wall vent=0.11 --protect window_cover --out target/vent-preview
```

With a live agent session, send `{"op":"handles","part":"outlet_wall","triangle":4}`. A pick with `"handles":true` probes the actual hit point in one request. For example, take the individual camera and pixel from `visibility.json` and add the flag to the normal pick request. Only the front hit is probed when using a stack.

In the viewer, click a surface before opening the trial controls. The point is passed in world metres. On an [implicit field](implicit.md), discovery prioritizes contributing local expressions and the nearby tube stations. When active controls were identified, only those controls are probed for an interactive point request. Use `--point X Y Z` on both `handles` and `trial` to repeat the focused edit. Omit the point to inspect the part as a whole.

The compiler follows up to eight root controls and measures a small positive change to each. `via` lists intermediate expressions. If there are no editable root scalars, [included controls](history.md#edit-an-included-declaration) expose up to 32 dimensioned tokens or named literals with a source label, revision and measured instance effects. Empty controls can still mean the generator has already sampled the input. The supplied range is a search suggestion. Check units, bounds and whether the probe was rejected.

- With a pick or triangle, controls are ranked by `surface_gap_mm`, the distance from the saved hit or triangle centroid to the nearest surface of the same part after the probe. A tangent slide can have zero gap. A nearby fold may be a different patch.
- With stable vertex indices, `motion_mm` measures peak vertex displacement and `centroid_shift_mm` gives the indexed triangle's motion. If connectivity changes, use the measured surface gap and inspect the images. A stable index alone cannot establish semantic identity.
- Without a picked point the order uses peak motion, falling back to bounds movement. `center_shift_mm` drives the viewer's drag guide using the world-space change in the local bounds centre. The guide extrapolates one small step. Release to compile the actual geometry.

Use [fit-sections](fit-sections.md) to propose a loft span from measured silhouette limits. Add `--sections PLAN` to a manual trial to review those limits alongside the default checks.

Choose a new directory for each trial. A response with `blocked:true` is a successfully compiled comparison with failed or unchecked requirements. Inspect the findings before continuing. On a passing full-detail trial, `prepare_args` gives separate arguments for the [history command](history.md). Agent proposals with a default review plan expose the same array in `proposal.prepare_args` when a revision digest is available. Custom review plans and coarse LOD proposals require a fresh full-detail check with the intended sibling plan. A receipt contains source text, so keep it private. After a successful apply or undo, reload the agent before requesting further edits. For failed fits see [repair](repair.md).

## Ask about a change

Run `./mw agent examples/motor.mesh`. Send one JSON object per line. Wait for the reload response and use the revision it returns.

```jsonl
{"op":"reload"}
{"op":"find","group":"rail","near":"body.origin","view":"hero","visible":true,"limit":8}
{"op":"observe","revision":1,"out":"target/before","width":256,"closeups":false}
{"op":"propose","revision":1,"edits":{"length":320},"protect":["rail"],"observe":{"changed":true,"out":"target/trial","width":256}}
```

- `find` combines ID prefix (`group`), exact material name, changed IDs, first-hit visibility and proximity. With `near`, the distance is a lower bound from the named anchor to each world-aligned bounding box. Use `within_mm` to filter it, then measure clearance on the actual surfaces. Use `next_offset` as `offset` for another page.
- `propose` recompiles root numeric literals or one included control in memory. Give values in source units, such as 320 for `312mm`, or specify JSON pointers for JSON input. Protected parts must survive the edit unchanged. The source and session revision stay in place. Results on disk carry `proposal.committed = false`. Use separate output folders to keep trials.
- `observe` after another successful reload compares the current and previous snapshots at the same detail level. Rows show current, previous and highlighted pixel differences using identical framing. A failed reload keeps the last good revision. Use `changed` to focus the changed part with the most triangles or `part` to specify an ID. A proposal compares against the loaded revision.

## Check relationships across a family

Save this as a sibling `NAME.review.json` for a model with a rail and a set of pins. Each pin origin must be at least 14 mm above the rail origin along its local Y axis, with 0.01 mm tolerance.

```json
{
  "contracts": [{
    "name": "headroom",
    "each": "pin_*",
    "goals": [{
      "from": "rail.origin", "to": "$.origin", "measure": "y",
      "relation": "at_least", "target": 14, "tolerance": 0.01
    }]
  }]
}
```

Omit `each` for a single relationship. An exact ID or trailing wildcard expands `$.anchor` for every match. No matches is an error. The measures `x`, `y`, `z` and `radial` use the first anchor's local frame. Radial distance is in its XZ plane. Lengths use millimetres and `angle` measures degrees between normals. Choose `equal` (default), `at_least` or `at_most` with a positive tolerance.

Use `./mw review FILE --physical --strict` to test the plan and authored fits. Check `coverage` for untested categories. The additional physical scan suggests issues such as partial contact. Those suggestions are advisory. A failed declared seat or contract blocks strict review. Use `./mw doctor FILE --require contracts` when the model must have contract coverage.

Reuse the contracts array in a [solve plan](solve.schema.json) with bounded controls like [motor.solve.json](../examples/motor.solve.json). Solve checks directly contradictory goal ranges before trying edits. It can miss a feasible solution. Inspect the resulting geometry and rerun checks before accepting it. Use [held-out views](validation.md) to check a reference fit independently.

For a final photograph, pass the checked model and camera to the [Blender bridge](blender.md). Preview shading and Cycles can differ, especially on translucent surfaces.

## Find poorly sampled surfaces

```sh
./mw observe examples/stratocaster.mesh --width 320 --surface-pixels 128 --out target/guitar-wide
./mw observe examples/stratocaster.mesh --width 512 --part guitar_shell_ply --surface-pixels 256 --out target/guitar-near
```

An agent request accepts the same option as `"surface_pixels":128`. Choose a minimum number of first-hit pixels in **one** survey image, from 1 to width squared. Without this option, observation skips the per-triangle counters and extra camera probes.

`survey.surfaces` summarizes `surfaces.json`. With a part focus, only that part contributes rows and surrounding geometry still occludes it. Each row groups a part's nonzero-area triangles by dominant world-space normal axis and sign. `pixels` follows survey order. `best_view` starts at 1. The statuses are exclusive.

- `unseen` means the three views missed every triangle in this direction.
- `undersampled` means the best view saw fewer pixels than requested.
- `partial` meets the pixel floor but misses at least one triangle.
- `sampled` meets the floor and every triangle has at least one first hit across the three views.

The unseen area fraction sums entire triangles that had no hits. A partly hidden triangle can have one hit. Disconnected faces can share a direction. A surface can be sampled and still lack enough detail for a particular judgment. Treat these numbers as prompts for inspection. Resolution, triangulation, inward faces, hidden assembly interfaces and occlusion all influence the result.

Up to three `suggested_views` prioritize groups by missed area and target the largest missed triangle, falling back to the largest sampled triangle for a low-resolution group. The centre pixel is checked against the exact witness triangle. If blocked, the survey tries an orthographic section just above the target and saves that section only when the pick succeeds. Check `verified_hit` and `section` before using the camera. Suggested views do not increase the recorded coverage. Render a saved proposal with

```sh
./mw render examples/stratocaster.mesh target/inspect.png --view target/guitar-wide/lod0/inspect-1.json
```

## Ask for an independent image review

Each surface survey also saves three uncropped current images beside their cameras. Keep different scales in distinct output directories. Prepare a new packet from one or more surveys of the same model revision.

```sh
export PYTHONPATH=python
python3 -B -m meshwright.visual_review prepare target/review-a \
  target/guitar-wide/lod0/observation.json target/guitar-near/lod0/observation.json
```

Share **only** the `images` directory. It contains randomly named, shuffled RGB images and a blank `review.json`. The enclosing directory contains private camera files and a key. The reviewer should assess proportions, construction, missing detail and finish before seeing the author's rationale. Identifying text already visible on the model stays visible. Use trusted Meshwright observations from complete runs.

For each image, keep its filename. Set `status` to `clear`, `uncertain`, `pending` or `flagged`. Only flagged images carry issues. Each issue needs a short description and an integer pixel in that image from the top left. For example, an issue might be `{"pixel":[121,94],"description":"Lower rim loses its bevel here"}`. Keep the original kit local and pass the returned form separately.

```sh
python3 -B -m meshwright.visual_review reveal target/review-a \
  target/guitar-wide/lod0/observation.json --review target/returned.json
```

Supply a current observation from the same model. Changed fingerprints, edited cameras, altered original images and invalid pixels are rejected. The result gives physical scale in millimetres per pixel and a ready-to-send `pick` request for each issue. Reload the same model in the agent before replay. A background hit can indicate a missing feature. Retain the review, correct the model and repeat with a fresh packet and different framing. Exit 1 means findings or unresolved images, including missing forms. Exit 2 means invalid input. A clear packet records reviewer judgments on those frames only. The tool cannot verify independence or judge visual quality on its own.

Use `./mw visual-review reveal KIT OBSERVATION.json --review RETURNED.json --source FILE.mesh` to resolve the findings locally in one agent session. This checks the loaded scene against the observed revision before picking up to 32 issues. The result includes the triangle, construction path and measured controls where available. If a placement uses only inline numbers, the path can identify the instance call that needs a named scalar. Rerun the probe after making that change. Nothing is written to the source.

To compare a loaded agent snapshot with an observation yourself, send `{"op":"fingerprint"}`. This calculates a content signature over compiled geometry, poses and surface data. Treat this as a change detector. It excludes camera and light settings and cannot authenticate the reviewer or the inputs.

## Inspect an operation at its own scale

A focused observation with close-ups enabled now includes `survey.inspection` and `diagnostics.png`. Use `--surface-pixels N` to request this even when general close-ups are disabled. The six views depend on the selected construction.

- Sweep paths show both endpoint sections with a candidate neighbouring host, plus a grazing clay view. The nearest host is a suggestion from up to 16 nearby bounds. Declare [region contacts](review.md#local-joins-silhouettes-and-finish-limits) to check a particular interface.
- Lofts, revolved and indexed solids show front and side outlines and an interior section. The remaining panels expose normals and highlight flow.
- Surface details show clay, albedo, roughness, normals, studio reflection and UV checks. `inspection.finish` reports physical scale and map warnings. `inspection.uv` measures stretch separately.

```sh
./mw observe examples/LineaBar.mesh --part tablecup_ear --width 320 --out target/roots
./mw observe examples/LineaBar.mesh --part grinder_case --width 320 --out target/shoulder
./mw observe examples/LineaBar.mesh --part flank_1 --width 320 --out target/brushing
```

`survey.detail_cost` ranks up to twelve expensive repeated source lines by triangles. Compare their maximum projected bounding extent with their best visible pixel count and the number of hidden instances. These are measurements of the selected views. Include planned close-ups when choosing a sampling rate.
