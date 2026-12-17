# What the espresso setup exposed

[Model](../examples/LineaBar.mesh) · [References and reproduction](../examples/linea/README.md) · [Review plan](../examples/LineaBar.review.json) · [Roadmap](roadmap.md)

A machine, a grinder and a cup can look convincing at different distances. I worked mostly at machine distance. I put most of the verification effort into relationships I already knew how to specify. The user caught errors in the less scrutinized objects. The useful unit of progress for an agent is a verified change to a feature at the scale where a person will judge it.

## What passed with a broken model

These tests used release binary `3e349d4e8300` on 2026-12-17. All edits were made in disposable copies. Use the same review plan for each independent run of `review LineaBar.mesh LineaBar.review.json OUTPUT --strict`. Keep the materials directory and the linea includes beside the entry file.

| Input | Strict review | Surface groups | What the result means |
| --- | --- | --- | --- |
| Delivered model | 310 passed, 40 candidates | 5 | 297 clearances, 10 contacts and 3 first-hit zones. No silhouette or material match was tested. |
| Change the final handle control from 29 to 38 mm in [service.mesh](../examples/linea/service.mesh#L12) | Same | 5 | The lower end detaches on every copy. The top still holds. Adding the pairwise contact between tablecup_ear and tablecup_bowl also passes in both versions. |
| Change just the width at height 141 mm from 149 to 209 mm in [mill.mesh](../examples/linea/mill.mesh#L9) | Same | 5 | A 40% change at one station can pass when the only grinder requirements describe clearance from the machine and some contacts. No claim that this is a calibrated reference error. |

The tests answered the questions they were given. I mistook their breadth for coverage of the brief. The original handle isn't completely detached. A vertical section through its centre shows a flat-ended sweep cutting through a curved shell. At 15.1 mm above the foot the horizontal gap is 0.92 mm. At 18.1 mm it overlaps by 1.48 mm. The edited gap at 15.1 mm is 9.86 mm. These are local samples, not the minimum distance between whole meshes. I transformed the exported triangles into the cup frame, cut 0.001 mm off the centre plane to avoid coincident vertices and compared the outer wall and nearest handle intersection at each height.

**What to implement first.** Let each end of a sweep bind to a named patch on a host. Each binding can drive placement, trim the end, blend over a bounded distance, and test that particular join. For a ceramic handle, keep the inner wall intact and require a shared smooth exterior at both roots. For a bolted handle, preserve the seam and measure bearing coverage instead. These are choices made in source. A joint needs a region on each side, an intended relation, a tolerance, and a witness. Whole-part contact is still useful for broad checks.

## Where the file fights the modeller

- **Cup.** Five pieces describe one nominal ceramic body. The wall helper traces an arc through 359.97 degrees, then comes back along the inside. It leaves a slit. The foot, heel and rim are independent solids and coffee is a thin disk at an absolute height. Support a closed section revolved about an axis, including a return along the inside and named bands for glaze. Derive a fill surface from the actual interior at the requested level. Reuse the same section operation for a lamp shade, pipe coupling or turned wooden bowl.
- **Grinder.** I used one symmetric rounded rectangle loft for the motor housing. Width, depth and corner radius vary. The centre stays fixed. The front and rear taper together. I then positioned the funnel, switch and fork independently. I could already have used asymmetric profile lofts and better reference views. Make the compact path a pair of dimensioned outlines with shared named stations, independent front and rear offsets and optional section overrides. Show the fitted silhouette and residual at each station, with uncertainty for obscured boundaries. Hold out a third view. Keep the fork on a local mount when a station changes.
- **Materials.** The grinder housing uses the imported powder paint. The side uses satin with additional world-space roughness and bump in [photo.py](../examples/linea/photo.py#L164). This creates two sources of appearance. In the packed scene I rendered matched 36-sample crops with the original shaders and with constant colour and roughness and no normal input on powder, satin and phenol. The blotching diminished markedly while the rounded silhouette persisted. This isolates a group of inputs, not a single culprit. The third crop also shows a separate set issue. The grout backing starts 400 mm above the counter, leaving open gaps between the lower tiles.
- **UV evidence.** For each nondegenerate UV triangle I measured the ratio of the two singular values of the UV-to-world tangent map. Approximately 7.1% of measured grinder housing area exceeded 2:1, versus 0% on the right flank. This is a geometric diagnostic. It ignores shader transforms, world coordinates, intentional grain and reflection distortion. The apparent stretch on the flank cannot be attributed to gross UV anisotropy from this evidence. Provide a picked material trace from final shader through each layer to its coordinate frame, physical scale, contributing file and export overrides. Offer fixed-camera toggles for neutral material, base colour, roughness, normals and final reflections. Warn when the final renderer replaces an authored channel.
- **Detail budget.** 55 small ellipsoids for droplets and specks account for 218,240 of 893,516 triangles. This follows from my global 64-segment setting. The existing silhouette option and mask tools were better choices for many of them. Report cost per feature alongside its largest projected extent across requested shots. Some droplets need real refraction. Give the author a choice before substituting a mask.

## What the agent could actually see and change

A 320 px `observe --no-closeups` survey sampled 397 of 1,072 IDs in its three selected views. The best sample for the foreground handle contained 28 pixels, the foot 9, the rim 40 and the saucer stripe 5. These are pixel counts, not widths. Hidden beans also affect the overall count. This was an additional probe of overview coverage, not a claim about full-size renders or focused observation. A useful observation would reserve one section for both handle roots and one grazing crop for the material. Show the missing evidence beside the green checks.

Running `handles` on grinder_case, tablecup_ear and flank_1 returned the correct include lines but no editable root scalar in all three cases. The build had enough information to name the part. I still needed to read the include, interpret a coordinate table, distinguish an instance edit from a template edit and check every copy myself. A short file can still be expensive to edit.

| Source, counted separately with o200k_base | Tokens |
| --- | ---: |
| Entry file | 293 |
| Chassis, controls and brew group | 5,182 |
| Grinder | 1,612 |
| Service pieces | 2,109 |
| Native subtotal | 9,196 |
| Review JSON | 442 |
| Blender set and photography script | 2,261 |
| Project total | 11,899 |

The existing factory library adds 250 tokens if read. These numbers exclude tool outputs, reference images, failed attempts, documentation and reasoning. There are 138 explicit offset calls and zero attach calls in the six project mesh files. Some offsets are appropriate local coordinates. This is evidence of how I authored the model, not an engine requirement.

## The smallest workflow worth shipping

Keep one authored entry point, optional modules, inline checks and named shots. Compile a disposable index mapping regions to expressions, instance paths, dimensions, relations and witnesses. Let the agent request one region with a hard text and image budget. Return only the relevant source slice, dependent regions, previous evidence, a section or comparison, and the most informative untested condition. Reuse the viewer's existing pick, proposal, repair and undo machinery.

For example, after a click on the visible handle, the tool could return the following **illustrative** response. The proposed region names and paths are examples.

```text
tablecup / handle / lower root     service.mesh:12
template cup × 10                  choose one or all
end.x 29 mm                        world position derived
whole handle touches wall          lower root continuity untested
section at h 15.1 mm               exposed end, 0.92 mm horizontal gap
preserve                           inside wall, foot seat, rim
next evidence                      root section + grazing crop
```

Ask for a 3 mm wider cup. A passing edit should preserve both joins, wall thickness, rim treatment, coffee containment and saucer contact, and expose any newly impossible placement. Edit one cup and verify the other nine stay unchanged. Then change the template and check all instances. Repeat on an unfamiliar handled object. Log total context through acceptance, failed compilations, number of manual coordinates revisited, wall time, false alarms and blind preference on a withheld angle. Count source tokens separately. This fixture is suitable for regression, not blind scoring.

## Engine follow-up

Rechecked on 2026-12-17. The preceding sections describe the original build and its original plan. The checked-in model source is unchanged. The new [review](../examples/LineaBar.review.json) includes explicit anchors, silhouette stations and material limits. Run the nine-case [regression](../scripts/bench_espresso.py) from the project root.

```sh
cargo build --release --locked
python3 -B scripts/bench_espresso.py
./mw observe examples/LineaBar.mesh --part tablecup_ear --width 256 --surface-pixels 128 --out target/ear-inspection
./mw handles examples/LineaBar.mesh flank_1
```

All nine cases returned the expected outcome in isolated project copies. An expected rejection counts as success for the regression. Distances below use the closest triangle to a sample in the endpoint frame, which differs from measuring across a horizontal section.

| Case | What the engine observed |
| --- | --- |
| Original | Zero blockers under the regression limits. The lower root centre has a 0.937 mm gap and the retained limit is 1 mm. This is a guard against deterioration. |
| Original with a stronger seat requirement | On a 2 mm radius disk, 25 of 25 upper and 10 of 25 lower points met the 0.8 mm gap and 2.5 mm embed limits. The largest lower gap was 2.378 mm. |
| Fitted handle under the same seat requirement | A `fitted_handle` using the wall profile, upper height 39 mm and lower height 17 mm met both limits at all 50 points. The sampled maximum gaps were 0.195 and 0.562 mm. The lower height changed to clear the foot. The solids overlap at the roots. |
| Detached handle | The end failed at 9.405 mm while the start still passed. |
| Swollen housing | The width error measured 30 mm per side at height 141 mm. A [section trial](fit-sections.md) proposed the original 149 mm and measured zero residual there. These targets come from the reference model, without a calibrated product photograph. |
| Stretched flank | All measured area exceeded a 2:1 stretch ratio. |
| Oversized paint | A 1 m tile produced no area above 2:1 on the frame. The 60 mm repeat limit caught the scale error independently. A bevel raised the longest local repeat to 1,291 mm. |
| Excessive variation | Roughness span measured 0.325 against a limit of 0.12. |
| Locally sampled details | Adding `.sampling(error_px=0.15,px_per_m=4000)` to the two ellipsoid declarations kept all 55 instances and reduced their combined count from 218,240 to 8,472 triangles. The full assembly dropped to 683,748 triangles. The supplied pixel scale is an assumption about the delivery view. |

### Inspecting the material

In [live preview](viewer.md#inspect-a-finish), select `flank_1` and use **Try edit**. Geometry comes from `chassis.mesh:9` and the satin material comes from `LineaBar.mesh:5`. The brush has nominal 80 µm spacing, 1.5 µm relief and an exported roughness range of 0.275–0.306. The base now uses a 32 mm repeat. The original issue appeared even with a clean panel UV stretch measurement.

Matched headless Chrome WebGL captures used an orthographic side camera, 868 × 1038 pixels, four samples, the small studio environment, exposure −0.8 and the grinder hidden. The same renderer displayed the two exports. Green-channel standard deviation on the upper panel fell from 1.36 to 0.19 and on the base from 9.20 to 1.34 in 8-bit units. The sample rectangles were x = 75–799, y = 107–311 and x = 75–779, y = 815–929. The measurements describe visible variation under one light. Use [finish-review](finishes.md#trace-a-visible-finish) for matched passes and supported Cycles overrides. The original custom script can still add a second surface treatment.

### Editing and remaining evidence

The three [included control](history.md#edit-an-included-declaration) probes now return 26 controls for the housing, 21 for the handle and 7 for the flank. The shared handle path affects ten cups. Protect other instances when a change should be local. A guarded receipt changes one source file at a time.

[Construction operators](construction.md) support revolved walls, a fitted handle, interior fill, bounded scatter and independent loft guides. The fitted handle is a separate solid. A shared G2 transition, automatically inferred seat requirements, a complete native migration of the photography script, visual preference on unseen views and a full 4,000–6,000 token reproduction remain unverified. Keep these separate from the regression results.
