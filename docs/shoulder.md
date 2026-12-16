# Hood and fender edit benchmark

[shoulder.mesh](../examples/shoulder.mesh) uses a 3 × 5 cage, one physical
ridge and a protected rear edge. The hood and fender take separate spans of
the same patch. Their wrap transforms share one texture domain. The test
moves the shoulder from 710 mm to 740 mm with one edit, zero placement
offsets and no external modeling code. The regression test measures the
30 mm change at `fender.surface(0.5,0.5)` on all three levels.

## Results

A warm release binary built both variants in about 0.2 s each on the
development machine, including GLBs, sheet and preview. Timings vary with
other workloads. Neither variant emitted warnings. Both matched all edge
samples with zero measured gap and zero shading-normal angle. The 17
samples of analytic base curvature agreed exactly across the split.

| LOD | Triangles | Matched intervals | Maximum facet angle before / after | Maximum sampled curvature difference before / after (1/m) |
| --- | ---: | ---: | ---: | ---: |
| 0 | 31,744 | 80 / 80 | 0.295° / 0.223° | 0.141 / 0.116 |
| 1 | 8,192 | 40 / 40 | 0.648° / 0.490° | 0.195 / 0.168 |
| 2 | 2,176 | 20 / 20 | 1.376° / 1.125° | 0.331 / 0.298 |

The section shows the crown turning down toward the outer edge. The
reflected stripes bend through the designed ridge and remain connected
across the joint. The facet angles grow at lower resolution, even when
the shading normals match exactly. Review under the intended switch
distance before selecting a production LOD.

## Reproduce

From the repository root, run these commands to build both variants in
separate directories and inspect them under the same two fixed cameras.
The shell substitution changes only the dimension. The regression test
makes the same change in memory.

```sh
cargo test --release --locked --test junction
cargo build --release --locked
mw=target/release/meshwright
base=out/Shoulder
mkdir -p "$base/before" "$base/after"
cp examples/shoulder.mesh "$base/before/source.mesh"
sed 's/shoulder = 710mm/shoulder = 740mm/' examples/shoulder.mesh > "$base/after/source.mesh"
"$mw" save-view examples/shoulder.mesh "$base/review.json" 20 54 640
"$mw" save-view examples/shoulder.mesh "$base/section.json" 0 0 640
for variant in before after; do
    d="$base/$variant"
    time "$mw" build "$d/source.mesh" "$d"
    "$mw" render "$d/source.mesh" "$d/section.png" --view "$base/section.json" section:0.5
    for pass in clay normals albedo uv; do
        "$mw" render "$d/source.mesh" "$d/$pass.png" --view "$base/review.json" "$pass"
    done
    for phase in 0 60 120; do
        "$mw" render "$d/source.mesh" "$d/zebra-$phase.png" --view "$base/review.json" "zebra:$phase"
    done
done
```

Open each variant's `report.json`. Check `seams` and both entries under
`lods` for coverage, facet angles, normals and curvature. Use
`./mw pick examples/shoulder.mesh 450 450` on the default preview to
locate the nearby cage control and ridge segment. See the [patch
guide](patch.md) for joins, metric widths and local thickness.
