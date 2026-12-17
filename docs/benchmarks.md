# Automotive surfacing benchmarks

See the [authoring benchmark](authoring.md) for source length, full builds and incremental edits on the MacBook, motor, ribbon chair and Porsche.

## Repeat the engineering review

From the repository root, run `python3 scripts/review.py`. The script builds the locked release binary, copies and edits the fixtures under `out/SurfacingReview`, saves matched views, checks the three intentional failures, runs the wheel review and prints a local web review link with eight tabs. The viewer needs Node.js 18+ and WebGL 2. ImageMagick 7 is optional for generating paired PNG sheets. The individual renders and measurements work without it. See `out/SurfacingReview/summary.json` and `out/Spoke/review.json` for current numbers.

The fixtures use only native source declarations. The runner changes dimensions, invokes CLI commands and lays out images. It computes no geometry. All valid builds below produced zero warnings and needed zero manual offset corrections. Times are individual warm local release runs including three GLBs, a report and previews. Each triangle column lists LOD 0 / 1 / 2.

| Fixture | Independent edits | Before | After | Build seconds |
| --- | --- | --- | --- | --- |
| [Lamp and optics](../examples/corner.mesh) | Shoulder +30 mm, one tip control | 32,560 / 13,256 / 6,756 | 32,248 / 13,688 / 6,732 | 0.52 / 0.44 |
| [Fuel door](../examples/fuel_door.mesh) | Radius 72 to 83 mm, crown 13 to 21 mm | 105,608 / 2,008 / 608 | 105,608 / 2,008 / 608 | 0.54 / 0.53 |
| [Hood and fender](shoulder.md) | Shoulder +30 mm | 31,744 / 8,192 / 2,176 | 31,744 / 8,192 / 2,176 | 0.20 / 0.21 |
| [Wheel arch](../examples/arch.mesh) | Flare 11 to 23 mm | 37,696 / 9,632 / 2,512 | Same | 0.20 / 0.19 |
| [Roof spoiler](../examples/spoiler.mesh) | Kick 36 to 72 mm | 31,424 / 8,032 / 2,096 | Same | 0.16 / 0.16 |
| [Wheel](spoke.md) | Hub +12 mm, width ×1.12 | 199,472 / 98,524 / 41,896 | 202,748 / 101,004 / 42,772 | 1.31 / 1.31 |
| [Instrument](../examples/instrument.mesh) | No geometry edits, toggle emission | 10,688 / 4,964 / 1,984 | Same | 0.37 |

Read the comparison sheets left to right. Under `out/SurfacingReview`, open the following files.

- `Corner/comparison0.png` shows front, oblique, unlit, grazing and section views. A fresh modeling agent followed the guide and changed only the two lines in [the exercise](regions.md). The independently edited source matched the runner's copy byte for byte. Across both builds and all LODs the worst sampled flush deviation was 0.249 mm against a 0.5 mm target. The measured seal gap stayed between 0.983 and 0.988 mm. The projector and optic cleared the inner lens by 14 and 12 mm, with over 17 mm left behind both. The light paths stay on the floor.
- Compare `Corner/comparison1.png` and `Corner/comparison2.png`. The [bake](bake.md) covered 15,243 texels before and 15,707 after the edit. The emission PNGs matched the near maps byte for byte in each build. At close grazing angles the projected hardware visibly loses depth. Verify the transition at the intended viewing distance. The review script checks the six corner exports with the browser viewer’s GLB loader. Compare the CPU renders with the interactive browser shading.
- `FuelDoor/comparison0.png` shows two panels per model. The left has a groove and the right a zero-triangle [mask](masks.md). Both use the mask in the next two sheets. Watch the silhouette as the crown changes.
- `Shoulder/comparison0.png` shows clay, section and three stripe phases. Both versions matched the full seam with zero sampled gap at every LOD. Inspect the facet and curvature estimates in the [shoulder measurements](shoulder.md).
- `Arch/comparison0.png` and `Spoiler/comparison0.png` show the studio and reflection views. The arch uses a locked wheel opening and a metric ridge. The roof and trailing lip share a single continuous cage. The tests sample 25 points along each protected boundary at every LOD and allow less than 0.001 mm of movement.
- `Instrument/comparison.png` shows the same pocket workflow with emission on and off. Maximum sampled flush error stayed below 0.15 mm. The [wheel comparison](../out/Spoke/comparison.png) shows the whole assembly above the isolated casting.

The following fixtures each contain one intentional fault. They stop before export. Look in the summary for structured diagnostics. To compare before and after repair, change only the indicated control in a copy.

| Source | Expected failure | Repair | Check time |
| --- | --- | --- | --- |
| [Fold](../examples/failures/fold.mesh) | E200, row 0 column 1, see `out/Fold/grid-error.png` | Restore the last X to 1 | 4 ms |
| [Seam](../examples/failures/seam.mesh) | E402, last half detached by up to 4 mm | Restore the last row's first X to 0 | 3 ms |
| [Reflector](../examples/failures/penetration.mesh) | E422, 4 mm through the inner lens | Remove the 16 mm outward offset | 20 ms |

For landmark fitting and silhouette comparison use [the camera exercise](camera.md). Its reference landmarks are synthetic. Do not interpret pixel residuals as vehicle measurements.

Both models build directly from the native authoring language. Run the commands from the repository root. The first build creates the output directory used by the inspection renders.

## Bonnet

[bonnet.mesh](../examples/bonnet.mesh) defines the painted skin with 42 landmarks arranged in six rows. The first row describes the nose, the last traces the cowl. Each row runs from the left edge to the right. A mirrored ridge and groove shape the shoulders. The height keys return to zero to let the crease fade into the surrounding metal.

```sh
./mw build examples/bonnet.mesh
./mw render examples/bonnet.mesh out/Bonnet/hero.png 23 32 1100 beauty
./mw render examples/bonnet.mesh out/Bonnet/top.png 0 90 1100 beauty
./mw render examples/bonnet.mesh out/Bonnet/stripes.png 0 70 1100 zebra skin
./mw render examples/bonnet.mesh out/Bonnet/studio.png 0 70 1100 studio-reflections skin
./mw inspect examples/bonnet.mesh --surface skin
```

Isolate `skin` to see the two through-openings. The 39 mm recess, transition, 3 mm rounded lip and inner walls belong to the same closed shell. The five vanes in each opening sit on a separate carbon-fiber tray. The tray backs the vent for the exterior render. Its dimensions and the badge placement are authored in millimetres. Check their fit again after changing the cage or aperture size.

To test a softer shoulder, reduce the middle two height keys on `.ridge(shoulder, ...)` and repeat the studio render. Follow each highlight from the nose to the cowl. Look for an unexpected step across a ridge, a mirrored cut that changes shape or a dark line where the tray pierces the paint. Sharp normal changes at the perimeter and underside are expected.

## Alloy wheel

[alloy.mesh](../examples/alloy.mesh) defines one pair of spokes by two spatial paths. Each profile changes width and depth at five stations, and the two branches twist in opposite directions. A radial pattern repeats the pair five times. A single smooth union fuses the hub, ten branches and rim into `casting`. The barrel, valve, trim, lug hardware and cap retain their own materials.

```sh
./mw build examples/alloy.mesh
./mw render examples/alloy.mesh out/Alloy/hero.png 17 10 1100 beauty
./mw render examples/alloy.mesh out/Alloy/face.png 0 0 1100 beauty casting
./mw render examples/alloy.mesh out/Alloy/profile.png 0 0 1100 silhouette casting
./mw render examples/alloy.mesh out/Alloy/curvature.png 17 10 1100 curvature:300 casting
./mw inspect examples/alloy.mesh --surface casting
```

Check that all ten windows remain open and the spoke roots meet the hub without joints. The spoke pattern is directional. The bilateral X symmetry score measures a different symmetry from the wheel's fivefold rotation. Change the blend radius to adjust the fork, then check the silhouette for a closing window. A higher volume resolution retains smaller features at a higher triangle cost.

For the two-edit [wheel spoke review](spoke.md), run `cargo test --release --locked --test benchmarks spoke_review -- --ignored`. It regenerates both builds and a side-by-side comparison at a fixed grazing angle.

## Regression checks

```sh
cargo test --release --locked --test benchmarks
```

The test checks connected topology and through-hole counts on each principal mesh, a single contact group for each assembly and progressively smaller triangle counts across all three levels. At full resolution it checks for reported self-intersections and verifies the bonnet's sampled bilateral symmetry. Review highlights separately. These tests cannot certify automotive surface continuity or mechanical fit.

For the underlying controls see [patches](patch.md), [openings](openings.md), [profiles](profiles.md), [smooth unions](blend.md), [finishes](finishes.md) and [diagnostics](diagnostics.md).

## Native GT3 RS

Build the release executable first. Run `node scripts/bench_gt3rs.mjs --runs 30` from the repository root. The script copies the sources to a temporary directory, tests the eight combinations of shoulder width, lamp station and blade count, then compares restored GLBs and inspection images byte for byte. It checks fitted banks at all three LODs. The optional Node package `tiktoken` adds o200k_base source measurements. Count the whole authored include tree separately from shared materials and the entry file.

Use `--runs 0` for the geometry matrix or `--live-only` for worker timings. Timings cover submission to a persistent local worker through packet preparation. File watching, browser transfer and GPU frame presentation are outside that duration. Live worker responses include evaluation, solve and encoding times in microseconds plus reused expressions and instances.

Run `./mw team examples/gt3rs-native.mesh` and each section named in its sibling team plan before handing off changes. The model's gallery cameras include Quarter, Spat, Rear, Wing, Fender, Vents and Louvers. Compare identical cameras under clay and moving reflection bands. The fixture tests internal geometry and replay. No held-out camera calibration is implied.

## Modelling workflow comparison

`python3 scripts/bench_modelling.py` measures existing motor, guitar, Viper and chair sources. It resolves included code once per fixture, reports shared library and review costs separately, and records the elapsed time and stdout size of one strict, full-detail brief check. The generated Viper and its generator have separate byte counts. These numbers measure source and command output only.

Use `python3 scripts/bench_modelling.py --briefs` for the twelve tasks. Prepare one reference set and camera set per subject. Run Blender Python, Meshwright native and Python with Meshwright in separate clean sessions with the same model, tools budget, references and time limit. Randomize order. Withhold the edit until the first submission. Save the original, edit, full usage records, matched images and a withheld view. The reviewer should score unlabeled images for proportion, material and visual fidelity on a scale from 1 to 5 and inspect the specified failure modes. Record distinct geometric defects and defects discovered only during human inspection.

Use one JSON record per line, then `python3 scripts/bench_modelling.py --score runs.jsonl`. Each record requires the fields below.

- `task`, `workflow`, `reference_set`, `agent`, `reviewer` and `evidence` identify the assignment, fixed conditions and retained artifacts.
- `tokens`, `seconds`, `edit_tokens` and `edit_seconds` measure the two phases separately. Count all tool results, vision input, documentation, retries, inspection and failed attempts using session usage records. Mark `all_context_counted` true only for complete logs.
- `corrections`, `failed_attempts`, `docs_lookups`, `geometry_defects` and `human_only_defects` are integer counts across both phases. Include `visual_score` and set `blind_review` true after the independent review.

The scorer flags missing runs and rejects mismatched reference sets, reviewers, agents and incomplete accounting. It cannot certify the supplied evidence. Keep quality, cost and editability as separate measurements.

## Blind cross-domain comparison

The optional 15-subject suite compares all three workflows on 45 assignments, from articulated hands and garments to an apartment and a shoreline. These are fresh modelling tasks. The coordinator supplies matching reference sets, hardware, camera definitions and budgets. Keep the script and unreleased cards out of each authoring workspace. Randomize run order and work in separate sessions. Release just the relevant card at each stage.

1. Run `python3 scripts/bench_modelling.py --blind --briefs`. Save the initial model, matched images and usage record before releasing any edit.
2. Run `python3 scripts/bench_modelling.py --blind --edits`. Give the matching change to the original agent. Retain the adjusted model and evidence. Use fixed evaluation cameras, including a view withheld throughout modelling.
3. Run `python3 scripts/bench_modelling.py --blind --rubrics`. Send an independent reviewer the task rubric and anonymized, randomly ordered outputs. Strip workflow names, metadata and path hints. Score proportion and material fidelity from matched views and inspect the unseen angle separately.
4. Run `python3 scripts/bench_modelling.py --blind --score runs.jsonl`. Check the missing assignments. The `paired` summary includes only subjects with all three workflows represented. An empty comparison means no complete triplet was recorded.

Use the original record fields above and these additional measurements.

- `conditions` identifies the fixed hardware, camera set, time limit and token budget. Use one identifier per setup. Set `edit_withheld` to true only when the first submission preceded the edit prompt.
- `first_shape_seconds` is the elapsed time until the main silhouette was recognizable in a saved preview, within the initial phase.
- `tool_calls`, `manual_coordinates`, `external_scripts` and `false_positives` count calls, hand-placed coordinate triples, distinct auxiliary scripts outside the chosen workflow and incorrect defect alerts across both phases. Agree on counting conventions before starting.
- `edit_survived` is true if the requested change was delivered without breaking previously verified relationships. `reference_score` and `unseen_score` range from 1 to 5 for agreement with reference proportions and quality from the withheld view.

Summary values are medians, except `edit_survived` which is the fraction of surviving edits. Compare time, cost, accuracy, discovery and durability separately. Save incomplete attempts for follow-up and keep the missing list visible to avoid hiding hard subjects. Blindness depends on the coordinator isolating the stages. The scorer validates the declarations but cannot authenticate supporting artifacts. Run `python3 scripts/test_bench_modelling.py` for synthetic scoring and card-isolation tests.

## Observation performance gate

Build the release binary first. Run this independently of builds or other CPU-intensive tests. The budgets below illustrate the syntax and should be calibrated on a fixed runner.

```sh
cargo build --release --locked
python3 scripts/bench_observe.py --iterations 20 --width 192
python3 scripts/bench_observe.py --width 320 --budget edited_reload_ms=25 \
    --budget observe_ms=500 --budget observe_response_bytes=8192 --budget png_bytes=1000000
```

Each iteration creates a private temporary directory and a fresh worker. The self-contained 14-instance fixture alternates a pad radius edit between 24 and 34 mm. After each edit the harness checks the revision, incremental reuse, the changed-part selection, survey focus, visible pixel differences and PNG signature. It discards the scratch directory on exit. The report goes to stdout and includes fixture and binary hashes. Use `--binary` for another build of the worker.

All timings are client wall time in milliseconds, including pipe I/O and JSON decoding. Percentiles use nearest ranks. Cold load includes process launch and the initial compact reload, with the operating system file cache left alone. `reload_ms` measures another reload without edits. `edited_reload_ms` measures reloading the modified source. `query_ms` covers a revision-scoped `find` near the base, limited to changed parts. `observe_ms` requests a changed-part observation with close-ups disabled. `edit_to_observation_ms` starts before writing the edit and ends at the decoded observation, including the intervening reload and query.

`response_bytes` counts all five response lines. `observe_response_bytes` counts just the observation reply. `json_bytes` and `png_bytes` measure separate files under the temporary report directory. These measurements exclude browser work, language model reasoning, full export and review by eye. Use `--help` for available p95 limits. A budget violation prints the measured p95 and returns 1. Invalid limits return 2. Compare results on the same host and resolution.

## Reversible edit loop

Run the release compiler on an otherwise idle machine. Each of the two fixtures runs in a new private directory on every iteration. The benchmark never writes to the original example. The report includes SHA-256 hashes for the binary, fixture inputs and expected edited source. Use `--binary` to choose another release build.

```sh
cargo build --release --locked
python3 -B scripts/bench_edit_loop.py --iterations 3
```

| Fixture | Requested change | Protected geometry | Simulated concurrent edit |
| --- | --- | --- | --- |
| CoachworkStudy plus its component include | Move the outlet with `vent` from 0.08 to 0.14 | Window cover | Edit a comment in the included component |
| Procedural forked canopy | Move a branch tip with `crown` from 26 to 32 mm | Base | Edit a comment in the root source |

The harness uses `handles` to verify that the expected scalar affects the selected part. It runs `trial` and checks the comparison sheet, revision and proposed shape. It tries a forbidden change by protecting the selected part, then prepares the permitted change with `history prepare --expect` pinned to the trial. It verifies source bytes, receipt immutability, shape fingerprints and check summaries through apply, undo and redo. An external edit must then block undo without losing the external change. A mismatch or failed command stops the benchmark with a nonzero exit status.

Timings include a fresh process, file access, compilation, CLI work and JSON decoding for each stage. The OS file cache stays warm between iterations. `through_apply` sums handles, trial, prepare and apply. `through_redo` adds undo and redo. The two expected refusals are timed separately. Setup, independent verification and cleanup are outside these sums. Percentiles use nearest ranks. Three iterations are a smoke test with the maximum reported as p95. Use more repetitions for performance comparisons and retain the same host and inputs.

This is a deterministic CLI regression test for two known edits. The canopy has discovery-only coverage. No model is asked to select the edit and no image is judged. Live browser latency, aesthetic quality, LLM costs and the blind comparison above remain separate measurements.

### Initial smoke test

On 2026-12-17, three runs per fixture passed on macOS 27.2.1 arm64 using the release binary with SHA-256 prefix `2988af316f7f`. All six protected edits and all six stale undos were refused as expected. Values below are medians in milliseconds.

| Fixture | Changed parts | Trial | Through apply | Through redo |
| --- | ---: | ---: | ---: | ---: |
| CoachworkStudy | 13 | 300.0 | 822.2 | 1098.8 |
| Canopy | 1 | 49.2 | 79.4 | 100.0 |
