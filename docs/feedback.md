# Inspect the last edit

Run the first command before editing, then repeat it after a save. The first call records a baseline. Each later call returns total counts, up to six changed parts with triangle deltas, up to six removed IDs and two new warning examples. The output directory is optional. With it, inspect the first two changed parts in name order. Each crop directory has assembly.png, isolated.png and a view.json for picking.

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

## Persistent session

Send JSON lines to `./mw agent FILE`. Compact reload suppresses the instance lists. Feedback compares the current and preceding successful reloads at the same LOD, independent of the CLI cache. Querying feedback leaves both revisions intact. Changing LOD resets this comparison. Add `strict` to require fits.

```json
{"op":"reload","compact":true}
{"op":"feedback","part":"neckline","angle":[0,0],"min_visible":0.55,"out":"target/collar"}
{"op":"reload","compact":true}
{"op":"feedback","out":"target/edits"}
```
