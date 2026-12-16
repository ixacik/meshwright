# Wheel spoke edit review

Run the following command at the workspace root. It regenerates two independent builds, their sources, one saved view, a comparison sheet and machine-readable measurements under `out/Spoke/`. It leaves [the original alloy](../examples/alloy.mesh) and its builds unchanged.

```sh
cargo test --release --locked --test benchmarks spoke_review -- --ignored
```

Open [comparison.png](../out/Spoke/comparison.png). The original dimensions are on the left and the wider casting is on the right. The top row shows the assembled wheel. The lower row isolates the casting and reflects studio stripes over the spoke roots and rim. Both use [grazing.json](../out/Spoke/grazing.json) at about 66° from the wheel axis. The near spoke roots spread into the hub and the openings narrow. Highlights follow the branches through the fillets. Some fine waviness remains visible under the stripes at the rolled rim. A sampled union cannot guarantee analytic curvature continuity.

## Two edits

The [review harness](../tests/benchmarks.rs) exposes the hub diameter and a common width multiplier on a copy of the existing wheel. It changes only those two constants between [base.mesh](../out/Spoke/base.mesh) and [edited.mesh](../out/Spoke/edited.mesh). The diameter increase adds 6 mm to all six hub radii. The width multiplier applies at all ten profile stations. The ten branches follow the same paths with the same twist, thickness and corner radii. No manual offsets were changed. Neither model needs an external geometry helper. The Rust test copies the source, runs the normal builds, checks the meshes and assembles the sheet.

```diff
-    hub_diameter = 158mm
-    spoke_width = 1.0
+    hub_diameter = 170mm
+    spoke_width = 1.12
```

| Build | LOD 0 triangles | LOD 1 triangles | LOD 2 triangles | Warnings | CLI wall time |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original dimensions | 199,472 | 98,524 | 41,896 | 0 | 1.45 s |
| Wider casting | 202,748 | 101,004 | 42,772 | 0 | 1.26 s |

These are single local release runs of `build`, including all three GLBs, PNG previews and the report. Times exclude compilation of the executable and the extra inspection passes. See [review.json](../out/Spoke/review.json) for the latest measurements and the [base](../out/Spoke/base/report.json) and [edited](../out/Spoke/edited/report.json) reports for part costs.

At every LOD both castings retained one connected shell and ten openings. The surface inspector found zero split-normal edges and zero self-intersecting triangle pairs in each casting. The separately machined rim face retained its material and identical local points, triangles and corner normals between versions at each LOD. The test verifies these properties on every run. To move the stripes over a particular version, keep the same camera and change the phase.

```sh
./mw render out/Spoke/edited.mesh out/Spoke/phase.png --view out/Spoke/grazing.json studio-reflections:70 casting
./mw render out/Spoke/edited.mesh out/Spoke/coarse.png --view out/Spoke/grazing.json beauty --lod 2
```
