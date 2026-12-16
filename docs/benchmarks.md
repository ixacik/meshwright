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
