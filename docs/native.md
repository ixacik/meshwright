# A model from a single .mesh file

[Scottish Fold](../examples/ScottishFoldNative.mesh) · [Branch study](../examples/BranchStudy.mesh) · [Field studio](../examples/FieldStudio.mesh)

Keep the model's dimensions, paths, coverage checks, coat and cameras in source. Meshwright generates the dense surface and material samples. Blender receives a compiled scene, with no project-specific script. Keep the old ScottishFold asset if you need to compare it. The native version is independently authored and has no external images or vertex arrays.

## Find a small operation

* `./mw ops shape` prints argument order from the shape parser. `./mw ops path` filters by a substring of the family, name or argument list. The registry also covers construction and 2D curves. Parameter lists include optional arguments. Use `./mw describe NAME` and `./mw examples --feature NAME` for semantics and examples. These also cover modifiers and numeric functions outside that registry.
* `./mw how reduce a cat eyelid` finds the continuous surface workflow. Use [implicit fields](implicit.md) for variable joints and a separate rigid insert. See [field helpers](../examples/components/implicit.mesh) for reusable aperture, brush and coverage formulas.
* Use [construction](construction.md) for layouts, grid sheets, paths, growing branches, cloth, posing and populations. Use [spatial appearance](appearance.md) for pigment, combing, studios and lights. See [world](world.md) for regional builds.
* Put `check_units()` first for [scalar dimension analysis](units.md).

## Keep the evidence with the model

`topology(part,components=1,genus=0)` checks the welded mesh on each requested build level. Ordinary mesh validation checks edge pairing and orientation. For a closed orientable triangle mesh, the Euler characteristic is V − F/2. Total genus is the number of connected components minus half the characteristic. A torus requires genus 1. This test catches an accidental bridge or detached fragment. It cannot certify nonintersection.

`visible(name,part,position,target,span,width=65,min_pixels=1)` declares a square orthographic first-hit zone. Give it a unique name. The entire window should see the allowed part. For a partly hidden insert, test one interior patch of the insert and another patch of its cover.

`review(contact=[[a,b]],separate=[[b,c]],no_self_intersections=[a])` adds [review rules](review.md). Use `record(key=value,...)` for nested objects, including view and section definitions. All entries use the review plan's names. Arrays append in declaration order, then any sibling or supplied plan contributes its entries. Contradictory scalar options fail. Keep relative reference paths relative to the plan's directory, or the source when no plan is present.

`check` evaluates topology and validates review syntax. Use `review` to measure visibility and geometric relationships, or `build --strict` to make failing checks block delivery. JSON assets accept a `topology` array and a `review` object containing the [same plan](review.schema.json).

## Measure, reproduce and change one control

```sh
./mw cost examples/ScottishFoldNative.mesh
./mw bundle examples/motor.mesh target/one-file.mesh
./mw check examples/ScottishFoldNative.mesh
./mw build examples/ScottishFoldNative.mesh --strict --summary
./mw handles examples/ScottishFoldNative.mesh skin --point .040482 .308922 .136166
./mw render examples/ScottishFoldNative.mesh out/ScottishFoldNative/portrait.png --engine cycles --shot portrait --out target/new-cat --samples 36
```

Choose fresh destinations for the bundle and Blender scene. Reuse an existing scene with `--update FILE.blend`. The bridge runs the maintained Blender adapter. Use `--groom-scale .1` for a reduced photographic check. Native preview consumes a smaller line representation of the groom. A standard GLB reader will not render the custom hair batches or studio volumes.

Cost and bundle use Node and the release compiler. Cost counts distinct compiler-reported inputs and the size of the live GLB. The optional tokenizer can be installed with `npm install --prefix target/realism-metrics tiktoken@1.0.22`. Without it the report returns byte counts and no token estimate. Separately supplied review plans, cached builds, render outputs and conversation context are outside this source count.

Bundle accepts literal single-line includes, inserts module path comments, rebases literal texture and font paths, then compares scene metadata and the compiled binary payload while ignoring changed source locations. Original image and font files remain external. Keep the original module sources for team ownership, diagnostics and history. Copy any external plans separately. Verify those independently after relocation.

Run `node scripts/bench_native.mjs` after a release build for the cold frame, a 1 mm lowering of the left upper lid, resource bytes, exact browser decoder replay, undo reconstruction and protected strand hashes. It works in a fresh directory, copies only the .mesh and removes its temporary strand batches on exit. Use `--packet-only` for a quick replay. Timings cover a local compiler worker and resource indexing. Display and network latency require separate measurements.
