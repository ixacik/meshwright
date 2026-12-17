# What the Scottish Fold exposed in Meshwright

[Model](../examples/ScottishFold.mesh) · [Editable construction](../examples/scottish_fold/sculpt.py) · [Coat and aperture](../examples/scottish_fold/coat.py) · [Review plan](../examples/ScottishFold.review.json) · [Rebuild](../examples/scottish_fold/README.md)

**Follow-up, 2026-12-17** — The measurements below describe the original pipeline. The [native successor](../examples/ScottishFoldNative.mesh) builds directly from one file. Its [local edit test](native.md) transferred 211,736 of 16,749,812 bytes. Face pigment falls off in head depth to prevent the false nose and stripes at the nape. The [regression test](../src/field/fold.rs) disables the facial pigment and checks the back of the head independently.

The most useful test for an agent is a second request. Lower the lids a little, preserve the round eyes and leave the tail alone. How little does a fresh agent need to read, change and verify?

## What happened

The live viewer let the user point out two mistakes that survived my initial checks. I had modelled a dark eyelid boundary as a raised glossy rim. I had also joined the head and tail to the torso by overlapping separate closed shapes. I could have inspected the rear and compared a close frontal crop to the reference earlier. These were modelling decisions I made.

The corrected model uses three different relationships.

| Intended effect | Construction | Evidence to request |
| --- | --- | --- |
| One skin across the nape, ear roots and base of the tail | Blend the fields locally, then extract the surface once. Keep the free tail clear of the hip. | One closed manifold, no accidental tunnel, rear and underside views, a section at the root |
| Visible eye partly covered by the lid | Keep a round cornea. Shape the aperture in the skin and let the skin hide the upper iris. | Frontal crop, oblique section, visible pupil and covered upper iris |
| Darkening near the opening | Reuse the aperture coordinate for pigment, shadow and hair length. | Compare clay, albedo and beauty. The pigment alone should add no silhouette. |

These are reusable distinctions. A person sees a line in a reference. Before adding geometry, ask whether the line comes from a material change, an occluding edge, a crease or a genuinely separate raised object. A glossy tube is a plausible choice for actual piping. It was a bad choice for this eyelid.

The final skin has 98,640 vertices and 197,276 triangles. Meshwright validated the closed connected cage. Blender verified manifold edges and Euler characteristic 2 after welding UV splits. Six visibility, three contact and three self-intersection checks passed. The review retained one possible faceting advisory at the folded ear. The final Blender scene uses 1,961,901 hairs. The browser shows a textured approximation.

## Cost of a one-number edit

Measured on 2026-12-17 in this working tree. Source sizes use the repository benchmark encoding, `o200k_base`, counting each file separately.

| File | Tokens |
| --- | ---: |
| sculpt.py | 5,811 |
| coat.py | 3,185 |
| portrait.py, including the Blender groom and studio | 4,265 |
| ScottishFold.review.json | 397 |
| Authored total | 13,658 |
| Generated ScottishFold.mesh, counted separately | 4,392,771 |

The expanded file is 9,046,472 bytes. I never needed to put the whole expansion in context. The authored total also excludes prompts, tool results, retries, images and documentation. No session token total or blind comparison was measured. A compact `check --agent --brief --strict` response cost 58 tokens and correctly said review had not run.

**Picking lost intent.** I picked an upper lid and the tail. Both returned `skin`, source line 6, declaration range 6–6173, empty controls and empty functions. The useful causes were [the aperture](../examples/scottish_fold/coat.py#L42) and [the tail path](../examples/scottish_fold/coat.py#L4). The engine could see only the emitted array. A generated surface needs an explicit provenance channel.

**Coverage lost scale.** A 320 px survey with close-ups disabled sampled all 46 IDs. The best views of the two eyes contained 130 and 108 pixels each. The two nostril interiors got three pixels each. All of the skin counted as one ID. This is a useful overview, but says little about the shape of the upper lid or the back of the neck.

**Local edits caused distant changes.** In an isolated copy I changed the aperture offset from 1.54 to 2.54 mm. This moves the opening parameter for both eyes. It does not exactly translate the final lid vertices by 1 mm. An unmodified regeneration reproduced the source and skin map byte for byte.

| Measurement | Result |
| --- | --- |
| Original skin triangles with the same ordered XYZ triples after the edit | 189,189 of 197,276 (95.9%) |
| Of those, still at the original triangle index | 53,785 |
| Viewer instances reused | 43 of 46 |
| First full packet / forward edit packet | 78,371,956 / 72,510,380 bytes (92.5%) |
| Six warm changes, alternating edit and revert | 614–662 ms, median 633.5 ms |
| Tail crop, normalized pixel RMSE | Clay 0, albedo 0.05227 |
| Declared review before and after | 12 of 12 passed both times |

The timing covers the persistent compiler, resource hashing and packet creation. It excludes Python generation, file copying, transport, browser display and Cycles. Packet size measures serialized payload before transport. The comparison used the same watched path and the immediate previous revision.

Two causes matter here. [Wrapped mapping](../src/blend.rs#L529) assigns a cell by triangle index. [My painter](../examples/scottish_fold/sculpt.py#L63) draws seeded noise in atlas order. A different enumeration can give unchanged points different fine grain even with the same seed. The broad stripe stayed put. Independently, the [viewer](../viewer/web/model.mjs#L84) hashes the full mesh attribute block and each packed image. Reusing dozens of whiskers saves few bytes when the entire skin changes. This is evidence about this generator and representation. Other Meshwright projects can behave differently.

## The interface I would build first

**Keep construction identity independent of mesh connectivity.** Let one skin contain many overlapping named regions. A region can exist solely for selection, inspection, appearance or protection. Keep the contributing expressions, local coordinates and blend weights through the surface extraction. Use bounded probes to determine which controls actually move a picked point. A field weight alone cannot establish that. Report ambiguity when a feature disappears.

**Make the compact file authoritative.** Start by allowing generators to emit a small manifest mapping regions to source spans, units, bounded controls, dependencies and stable anchors. Keep dense samples and numerical buffers in a rebuildable cache. Never infer permission to execute a script from opening an asset. In native source, extend the existing blend, envelope and function machinery with a bounded scalar field, local sampling tolerances, a spatial blend width and one extraction step. Share the region coordinates with paint, flow, exclusion masks and the Blender bridge. The agent should specify the distinctive folded profile and the groom directions. The engine can own grid selection, triangulation, UV packing, stable sampling and validation.

**Make a visual correction a small transaction.** Extend the existing pick, influence, propose and observe workflow. Here is an illustrative exchange, not current syntax.

```text
pick @front 614 398
  skin / upper_lid.L    generated by aperture in coat.py
  shared offset 1.54 mm    affects both lids, iris shading and hair exclusion
  independent upper edge control missing

try lower upper_lid.L by 1 mm
  keep lower_lid.L, right eye, cornea and tail fixed
  return a source diff, same-camera crop, side section and protected-region deltas
```

The correct first result for the current model is a conflict. The offset is shared. Offer to introduce a local upper-lid control, then preview its effect. Silently changing both eyes would fail the assignment. On success, preserve the selected view and the useful invariant for the next edit. Let the agent request more detail by handle.

**Measure locality at the surface.** Give the preview stable internal mesh chunks with shared boundary samples and stable texture tiles. Address procedural randomness in resting surface coordinates. Keep the exported skin welded. A block boundary must never create a visible seam. First measure the simpler win of making distant pigment invariant before tackling incremental remeshing.

## Reproduce the probes

Use the dependencies in the [rebuild guide](../examples/scottish_fold/README.md). Run from the checkout root. The test only writes under a new target directory.

```sh
d=$(mktemp -d "$PWD/target/fold-check-XXXXXX")
mkdir "$d/scottish_fold"
cp examples/scottish_fold/*.py "$d/scottish_fold/"
cp examples/ScottishFold.review.json "$d/"
echo '{"position":[0.122,0.304,0.54],"target":[0.0146,0.304,0.139],"projection":"orthographic","width":900,"span":0.117}' > "$d/eyes.json"
echo '{"position":[0.60,0.023,0],"target":[0.14,0.023,0],"projection":"orthographic","width":384,"span":0.042}' > "$d/tail.json"
./mw pick examples/ScottishFold.mesh 614 398 --view "$d/eyes.json"
./mw pick examples/ScottishFold.mesh 560 744
./mw observe examples/ScottishFold.mesh --out "$d/survey" --no-closeups
python3 "$d/scottish_fold/sculpt.py"
cmp examples/ScottishFold.mesh "$d/ScottishFold.mesh"
cmp examples/scottish_fold/skin.png "$d/scottish_fold/skin.png"
python3 - "$d/scottish_fold/coat.py" <<'PY'
import sys
from pathlib import Path
p = Path(sys.argv[1])
s = p.read_text()
assert s.count("y + 1.54 - 0.036") == 1
p.write_text(s.replace("y + 1.54 - 0.036", "y + 2.54 - 0.036"))
PY
python3 "$d/scottish_fold/sculpt.py"
./mw review "$d/ScottishFold.mesh" "$d/ScottishFold.review.json" "$d/recheck" --strict
for pass in clay albedo; do
    ./mw render examples/ScottishFold.mesh "$d/base-$pass.png" --view "$d/tail.json" "$pass"
    ./mw render "$d/ScottishFold.mesh" "$d/edit-$pass.png" --view "$d/tail.json" "$pass"
    magick compare -metric RMSE "$d/base-$pass.png" "$d/edit-$pass.png" null:
done
```

ImageMagick returns 1 for differing images. To repeat the packet measurement, follow the persistent worker loop in [bench_authoring.mjs](../scripts/bench_authoring.mjs#L49). Stage the mesh and all four PNGs together at one temporary path before each build. Time from `build` through `packet(model, previous?.revision)`. Keep the initial load separate.

Use this known cat as a regression fixture. Reserve a different subject for blind scoring. Count total context and tool calls through an accepted edit, how often a fresh agent finds the responsible control in two observations, protected-region drift, preview bytes and human preference from a withheld view.
