# Authoring benchmark

The [editable MacBook](../examples/macbook-compact.mesh) has 213 individually selectable parts. Open it alongside the [chair](../examples/ribbon-chair.mesh). Change `opening` from 105 to 116 degrees, or change `seat_width` from 580 to 600 mm. Both edits use one declaration. Inspect the lid, port interiors, key legends and speaker fields on the laptop, then check the continuous seat-to-back curve and the support contacts on the chair.

```sh
./mw preview examples/macbook-compact.mesh examples/ribbon-chair.mesh
./mw check examples/macbook-compact.mesh --summary --strict
./mw build examples/macbook-compact.mesh --strict --summary --texture-lod
./mw review examples/macbook-compact.mesh --visual
./mw render examples/macbook-compact.mesh --studio product --angle -31 24 --samples 24 --width 1440
```

## Source cost

| Source | UTF-8 bytes | o200k_base tokens |
| --- | ---: | ---: |
| [Original generated MacBook](../examples/macbook-pro-16-m1-pro.mesh) | 127,826 | 62,128 |
| [Original Python geometry generator](../examples/macbook/author.py) | 11,934 | 4,924 |
| [Native MacBook entry file](../examples/macbook-compact.mesh) | 10,466 | 4,671 |
| Native MacBook with both electronics libraries expanded | 12,575 | 5,567 |
| Ribbon chair | 2,220 | 839 |
| Motor entry file | 4,020 | 1,440 |

Counts describe source files. They exclude PNGs, texture generation, prompts, tool calls and iteration history. The largest saving is against reading the previously expanded geometry. The standalone Python generator is already compact. The new model reuses the original key, backlight, display and underside images. It builds the grille from a pitch and diameter, replaces split panels with cut plates and exports a hinged assembly. The models differ in construction and triangle count.

Use [components/electronics.mesh](../examples/components/electronics.mesh) for `slab(w,d,r,h)`, `usb_c(ink,nickel,gold)`, `pentalobe(alloy,ink)` and `keycap_at(x,z,w,d,y,atlas,center_z,atlas_w,atlas_d)`. All arguments use the usual model units. The library takes materials as arguments. The [finish library](../examples/materials/electronics.mesh) supplies compatible names.

## Local measurements

Three runs per binary, medians in milliseconds, alternating binary order with identical source snapshots. Each check or build launches the release executable in a fresh process. Filesystem caches may be warm. Builds include three GLBs, PNG preview and sheet, and diagnostics with default texture resolution. The unchanged fixtures produced byte-identical preview and sheet PNGs across versions, with the same triangle and warning counts.

| Fixture | Previous check | Current check | Previous build | Current build | Build speedup |
| --- | ---: | ---: | ---: | ---: | ---: |
| Motor | 30 | 20 | 1,026 | 242 | 4.24× |
| Original MacBook | 137 | 65 | 1,332 | 411 | 3.24× |
| GT3 RS, 1,137,236 triangles | 1,007 | 781 | 3,645 | 2,524 | 1.44× |
| Native MacBook | — | 85 | — | 525 | — |
| Ribbon chair | — | 15 | — | 162 | — |

The live benchmark applies and reverts a single edit three times after initial compilation. All 24 scripted changes compiled. Time includes compilation, resource hashing and packet assembly. It excludes disk write, watcher debounce, network transport and browser rendering. Replacement tokens count only the changed expression. These scripted edits cannot measure first-attempt success for a human or model.

| Edit | Replacement tokens | Median ms | Reused instances on revert |
| --- | ---: | ---: | ---: |
| Motor length 312 → 342 mm | 5 | 15 | 10 |
| MacBook opening 105 → 116° | 5 | 17 | 201 |
| Chair width 580 → 600 mm | 6 | 8 | 18 |
| GT3 RS radiator roughness 0.56 → 0.45 | 9 | 109 | 1,087 |

The native MacBook and chair each have one contact group at full resolution. The trackpad reserves 0.25 mm clearance and measures 0.33 mm at all three LODs. A fixed rounded contour prevents coarse tessellation from shrinking that gap. The models retain 41 and 2 W301 warnings respectively on long, thin features. Use `check FILE --explain W301` and inspect the visual sheet. A contact group cannot establish that the moving parts clear each other through their full travel.

## Repeat the measurement

```sh
cargo build --release --locked
node scripts/bench_authoring.mjs --runs 3
node scripts/bench_authoring.mjs --runs 3 --baseline /path/to/previous/meshwright
```

The optional baseline must support the three original fixtures. The runner snapshots each entry file in a temporary directory, links its resource directories and cleans up after itself. Keep shared files unchanged during the run. Each JSON line records a source hash, timing, triangle counts, file sizes, diagnostics and edit measurements where available. If the optional Node package `tiktoken` is available the runner also counts tokens. Timings depend on hardware and system load. Re-run after fixture changes.

## Export and iteration

The launcher checks the release executable's dependency list before calling Cargo. Set `MW_REBUILD=1` to force a Cargo check after a toolchain or environment change. The compiler shares identical local meshes while preserving per-instance transforms and selection. Parallel image decoding, PNG preparation and raster bands reuse the same material and triangle ordering.

`build FILE --texture-lod` halves each map dimension at LOD 1 and quarters it at LOD 2, down to one texel. Color maps use alpha-weighted linear light, normals are renormalized, and packed data channels are averaged independently. The native MacBook GLBs measured 32.28 / 8.99 / 3.10 MB with this flag, versus 32.28 / 31.15 / 30.62 MB with `--all-lods`. LOD 0 stays full resolution. Inspect fine text and alpha-cutout edges at the target screen size before shipping the smaller maps.

## Organic editing benchmark

[Liberty Compact](../examples/liberty-compact.mesh) puts the control tables, face, pleats, sleeve, garment fitting, hair, lettering, torch and masonry in one editable file. It uses six existing PNG inputs in `examples/liberty/`. The native model compiles without a generator, interpreter or network access. The [original expanded model](../examples/statue-of-liberty.mesh) and [generator](../examples/liberty/author.py) remain available for comparison. The reconstructions differ in sampling, layer fitting, materials and repeated details. The compact model omits 32 coincident duplicate shadow strips on the pedestal.

```sh
cargo build --release --locked
node scripts/bench_liberty.mjs
./mw check examples/liberty-compact.mesh --agent --part neckline --min-visible 0.55
./mw build examples/liberty-compact.mesh --strict --summary --texture-lod
```

The runner edits a temporary copy in target and restores the baseline between trials. It measures the replacement declarations, reload and feedback time, mesh reuse, number of changed instances, response size, and whether assembly and isolated crop hashes changed. The first JSON line includes the folder for visual inspection. It fails on rejected edits, a hidden collar, an unchanged isolated render or an eyelid edit affecting more than the portrait. Timing includes shared machine load. PNG differences catch ineffective edits, while the before and after images let you judge the result. Per-part framing can move with the target. For a fixed view, reuse the original crop camera.

| Edit | Controls | Expected result |
| --- | --- | --- |
| Deepen one upper eyelid | `eyelid_depth` | Only the portrait changes |
| Raise torch by 20 cm | `torch_lift` | Wrist extends and the grip, rail and flame move with it |
| Add three heavier folds | `fold_count`, `fold_depth` | The mantle changes and the neckline and border refit |
| Weather the neck | `rain` | Runoff below the face becomes darker |
| Vary the granite | `stone_spread` | More contrast between individual stones |

With the optional Node `tiktoken` package and `o200k_base`, this fixture measured 17,608 source tokens versus 1,009,280 expanded tokens and 21,066 Python geometry generator tokens. The five individual edits require 6–12 replacement tokens each, excluding prompts, lookup, verification and file editing overhead. The source counts exclude binary textures. The old entry file also uses an external material include.
