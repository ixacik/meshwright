# Inspect the last edit

Run the first command before editing, then repeat it after a save. The first call records a baseline. Each later call returns total counts, up to six changed parts with triangle deltas, up to six removed IDs and two new warning examples. The output directory is optional. With it, the first run frames up to four candidates. Later runs show up to two changed parts ranked by fit failures, lettering problems, landmark slopes, surface normal changes and sampled gaps. Copies sharing a mesh and material return one representative. The gap search is bounded and approximate. Use review for exact crossing tests. Each crop directory has assembly.png, isolated.png and a view.json for picking. With target pixels there is also a depth.png. Orange means another part was the first hit. The remaining target pixels run from dark blue at the back to pale blue at the front.

```sh
./mw check examples/liberty-compact.mesh --agent --since-last --out target/edits
./mw check examples/liberty-compact.mesh --agent --part neckline --min-visible 0.55 --angle 0 0 --out target/collar
./mw pick examples/liberty-compact.mesh 144 144 --view target/collar/crop-1/view.json --stack
```

- `--agent` alone reports compact health, including fit failures and shading advisories. Add `--strict` to fail on measured fit failures. Run a separate review or doctor for plans and coverage. Passing an edit check says nothing about untested requirements.
- `--since-last` persists a local snapshot under out/.agent in the working directory, keyed by canonical source path and LOD. Append `--lod 1` or `--lod 2` last to check a different level. Stdin has no stable key. A failed parse, build or visibility gate leaves the previous passing snapshot intact. Run the same source sequentially. A missing or unreadable JSON snapshot starts a baseline.
- Changes compare compiled geometry, normals, UVs, placement and prepared materials. A material change can affect every part using that atlas. Comments and line shifts alone have no effect. Delta zero means the number of triangles stayed constant. A renamed part appears as removal and addition.
- `repeated_uv` lists up to two new groups of four or more textured instances sharing identical UV streams and material. This is a risk indicator. Deliberate matching or a uniform image can be fine. Use the repeat and weather render passes to check actual placement.
- `--part ID` measures first-hit visibility in a 288 px orthographic view framed around that single instance. Azimuth and elevation default to 0° looking from +Z. The denominator is the isolated silhouette after alpha cutouts. Glass counts as a first hit. A null ratio means no sampled pixels. `--min-visible` accepts a fraction in [0,1] and fails on a lower or null ratio. The blocker is the most frequent other first hit with its maximum depth above the target in metres and the pixel at that gap. Use its saved camera to inspect it. Fractions depend on angle and raster resolution.
- Use `--out DIR` with a part to save its crop even on a failed visibility test. Numbered crops are overwritten. Only paths returned by the current request apply.

## What escaped the edit check

Read `review_scope` even on a passing `--brief` result. `fits_tested` counts the fit audit. `source_only.skin_edges` counts four edges per retained skin. `source_only.unverified` counts edges without a complete full-span seam in the compiled model. The edit check skips plan-only seams, free edges, reference matching and visibility zones. A high unverified count indicates missing coverage. Use [critique](doctor.md#start-with-the-highest-priority-features) for the plan-aware count, untested categories and one diagnostic sheet per selected feature.

```sh
./mw check examples/Viper.mesh --agent --brief --since-last --out target/edits
./mw critique examples/Viper.mesh --part Screen --limit 1 --out target/screen
```

Without a crop request, `--brief` returns up to two `surface_candidates` for the initial model or changed instances. Automatic edit crops also prioritize retained skins with sampled section reversals and transmissive panels. A `section_reversal` records the fixed axis, station, a sample parameter and opposing turn in degrees. `inspect_transmission` asks for a visual inspection of a pane even when its sampled sections show no reversals. These leads do not block a build.

## Persistent session

Send JSON lines to `./mw agent FILE`. Compact reload suppresses the instance lists. Feedback compares the current and preceding successful reloads at the same LOD, independent of the CLI cache. Querying feedback leaves both revisions intact. Changing LOD resets this comparison. Add `strict` to require fits.

```json
{"op":"reload","compact":true}
{"op":"feedback","part":"neckline","angle":[0,0],"min_visible":0.55,"out":"target/collar"}
{"op":"reload","compact":true}
{"op":"feedback","out":"target/edits"}
```

## Compare and pin

Reuse the output directory. A matching earlier crop from the previous successful revision supplies `before.png` and a fixed camera. New parts or uncached angles have only the current frame. The persistent agent keeps the preceding scene in memory and can render a previous frame from a new angle. Check the returned paths before comparing. The returned reason, measurement, instance count and source identify where to look.

```sh
./mw check examples/stratocaster.mesh --agent --brief --since-last --out target/edits
./mw check examples/stratocaster.mesh --agent --part guitar_neck_script --pin --out target/edits
./mw check examples/stratocaster.mesh --agent --since-last --out target/edits
./mw check examples/stratocaster.mesh --agent --part guitar_neck_script --unpin
```

CLI `--pin` remembers a part's current camera and 90% of its visible fraction, or an explicit `--min-visible`. To reuse a ranked camera use the same output directory. Pins run on later `--since-last` checks for this canonical path and level, including when a different part changed. A missing or hidden part can fail the check. Pins live under out/.agent and are local. Put team-wide delivery checks in the review plan. A pin measures visibility within its crop.

`--brief` groups warnings by code, shows the first lettering or slope issue per code and keeps failed fit evidence. Use `"brief":true` for a persistent feedback request. These reports omit detailed change lists. Fit failures become errors with `--strict`. Ink and slope warnings remain advisory.
