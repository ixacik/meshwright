# Meshwright after the 911 GT3 RS

Engineering retrospective · 16 December 2026 · Porsche 992, white and carmine

## The verdict

**I would keep the file-as-model approach and the Rust compiler. I would change what the file remembers.** The most valuable thing I knew while building the car was how its parts were supposed to relate. By the time the compiler saw the car, much of that knowledge had become lists of points.

The first version was fast to recognize as a GT3 RS from three quarters. It was also easy to disprove from half a metre away. The window line curled back on itself, the fender caught light in a kink and the vents sat on top of the paint. The user had to find those problems for me. I treated a convincing overall view and a successful build as enough evidence to move on. That was my biggest process mistake.

The strongest result came from shaping the hood, bumper and flank together, then cutting into that surface and fitting the dependent parts. The live compiler also reused **1,070 of 1,088 instances** after a local louver edit. The weakest link was everything I had to do upstream to express the edit, and downstream to decide whether it looked right.

**My next milestone would be one front corner that survives a redesign.** Widen the shoulder, move the lamp, change the louver count and vary the tessellation. Make the relationships survive, show which checks ran, and take me from a bad reflection to the control that caused it. That exercise tests almost the entire product.

## Where the illusion broke

The brief was a photo-based, high-detail exterior with dark glass and no engine or cabin work. The user's repeated request for a cohesive car was more specific than “add detail.” A painted surface must carry a reflection continuously until a deliberate crease or gap. A vent must reveal a space behind the skin. A housing needs a section that changes along its length. These are different construction problems.

| What the user saw | What went wrong and what changed | What I want the tool to check |
| --- | --- | --- |
| Raised, scalloped headlight edge and ripples near the hood | I initially built up the edge locally. The revision smoothed the base corner first and cut the socket into it. A compiler change kept a shallow return wall from biasing trimmed panel normals. | Inspect the uncut skin, then compare the trimmed skin outside the lip. Separate a shape defect from a shading defect. |
| A flat lamp with bright dots | The initial face lacked optical depth. A fitted seal, curved cover, barrel, aspheric optic and four recessed running lights gave it layers. | Section through the optical axis, check the inner cover clearance and trace expected hits through the lens at grazing angles. |
| An S at the rear of the side glass | I checked the windshield and backlight first. The offending contour was the rear quarter window. The revised upper rail drops progressively into a rounded end. | Name the exact projected contour. Test slope and curvature over the specified span in the side camera as well as the longitudinal glass sections. Allow intentional inflections elsewhere. |
| A sharp, pinched bumper-to-fender meeting | Independently shaped panels happened to meet. Sharing the three-way corner grid and relaxing it across the joins gave the highlights room to turn. | Show gap, tangent, curvature and final vertex normals separately. Sweep reflected stripes across the corner from several angles. |
| Glitches through the wing and angular endplates | Supports reached into the blade. Section-lofted airfoils, finite trailing edges, curved hooks, pivots and rolled endplates replaced the crude overlap. | Section the mount and test a keep-out volume. Mark the slot between the two blades as intentional. |
| A glued-on side inlet and oval blinker | The outline and trim had been positioned independently. The revision used a 64 mm diagonal side recess and a 16 mm indicator pocket with gasket and fluted cover. | Derive the rim, wall, floor and inset element from one outline. Check for exposed paint slivers and folded offsets. |
| An egg-shaped mirror and a rectangular brake | Asymmetric changing sections, a lower shell, recessed glass and fork stems shaped the mirror. Pads, bridges and caliper casting follow the rotor, with bleed hardware and markings. | Preserve section landmarks and wall thickness. Move the rotor radius and verify the casting, pads and wheel clearances. |
| Three strips on the fender and fins crossing the hood | The revisions cut 30 mm wheelhouse pockets with curved blades and tabs, plus 103 mm hood outlets with rolled walls, guides, stators and a recessed core. | Look between the blades from low and high views. Rays should meet the intended duct surfaces. Fit the pattern to the opening as its count changes. |
| A native viewer kept opening | The old delivery instructions explicitly launched it on each delivery. This interrupted a live web workflow. The project moved to web-only review and direct GLB export. | One stable browser session across saves, with shareable camera, selection and diagnostic state. A build should never steal focus. |

A cylinder is an excellent way to describe a machined pin. An ellipsoid is a poor description of an injection-moulded mirror where the lower shut line, glass recess and mounting foot all matter. **Choose the construction by what determines the silhouette and what must move together.** A blanket ban on primitives would teach the wrong lesson.

## What Meshwright already does well

- **Repeatable results.** Three fresh generator runs produced byte-identical source. I could keep cameras, compare revisions at the same angle and reproduce a sub-millimetre problem outside the viewer. Keep that property across every new authoring interface.
- **Useful geometry vocabulary.** Shared edges, network surfaces, patches, fairing, continuity constraints, regions, profile lofts, sweeps, masks and radial repetition already cover a lot. Regions were especially valuable because one edit could update a cut, wall, seal and cover. Sweeps and lofts were the turning point for parts with a changing section.
- **Fast feedback once the design reaches Rust.** The live worker, solve cache and incremental export are real advantages. Keep the web viewer thin. A stable URL, pinned views and the ability to inspect one part in place matter more to this workflow than another editor.
- **Good diagnostic building blocks.** Picking, UVs, normals, zebra, sections, first-hit review, matching and saved cameras already exist. I should have used them systematically before showing a polished render. The next improvement is getting the right few checks to run together for the feature I just changed.

The earlier F40 review showed how a connected assembly can still expose a hole. The GLC work pushed fitted openings forward. The native corner benchmark already demonstrates lamp fit, clearance and baking in isolation. This car adds the harder question of how those features behave **where several surfaces, assemblies and revisions meet**. Reuse those fixtures and extend their coverage.

## How expensive was the file as a model?

| Metric | First saved version | Revised exterior |
| --- | ---: | ---: |
| Python design source | 30,583 B | 47,927 B |
| Generated `.mesh` | 2,889,299 B | 4,725,334 B |
| Instances | 975 | 1,088 |
| LOD 0 triangles | 832,108 | 1,137,236 |
| Sampled panels | 254 | 237 |
| Profile lofts | 0 | 46 |
| Fitted region declarations | 0 | 12 |
| Ellipsoids | 6 | 0 |
| Boxes | 13 | 9 |
| Build warnings | 0 | 0 |

The revised design is 764 lines of Python and 6,212 lines of generated Meshwright. The latter is **98.6 times larger in bytes**. Panels and profile lofts alone account for 4,676,553 bytes, about 99% of it. Triangle count rose 36.7%. The matched views show why the change in *construction* matters more than the count.

These are byte measurements. I did not type 4.7 MB of numbers or measure an equivalent token bill. Generating the samples programmatically was efficient for me. The trouble starts on the next turn. Editing the built file gets overwritten, a pick can lead to `gt3rs.mesh:33` and a vast panel declaration, and a fresh agent has to reconstruct the relationship between that declaration and `author.py`.

In the generator, `upper[:203]`, a half-row starting at index 62 and the mapping `0.5 + q*t*60/124` encode design decisions through sampling choices. Change resolution and the meaning of an index can change. Station in millimetres, position on a design surface, evaluation sample index and texture UV need distinct identities. Give me a named station or a point measured along a rail, with a frame and an explicit reference surface.

The current tree includes Python helpers, functions, curves, assemblies and repetition. Those are good leverage. A helper that just prints the same sampled arrays still loses the design. Let both front ends preserve the compact feature definitions down to the shared compiler. Keep raw sampled panels as an escape hatch for scans and unusual numerical work.

### What would actually save tokens?

1. **Keep the authored expression editable.** Let one feature own its outline, section law, parents, frame, units and constraints. Give repeated children stable identities. Keep tessellated buffers in the cache. A routine edit should touch one named value.
2. **Trace the result back to its owner.** Extend `.source` through helper calls, mirrors, loop iterations, cut edges, material layers and LODs. A pick should identify the authored span, feature path, parameter and revision. If ownership is ambiguous, show the two likely controls and why.
3. **Return a small change report.** The full report was 2,599,243 bytes. The ordinary check and build replies were already much smaller at 3,272 and 3,408 bytes. For a local edit I want the changed features, worst new violation, one crop, skipped checks and a handle for more. Keep unchanged facts out of the next prompt.
4. **Measure total cost to acceptance.** Count authored tokens, context read back, images inspected, retries, human corrections and elapsed time on the same edit. A terse language that takes five repair turns can cost more than an explicit one that works on the first attempt.

## Three edits that exposed the architecture

I made each change independently in a scratch copy. All three builds passed at every LOD with zero warnings. Displacements below are changes in exported part bounding-box centres, measured in millimetres. Local skin distances require a separate measurement.

| Edit | Observed behaviour | Product requirement |
| --- | --- | --- |
| Widen the half-section at station 900 from 945 to 975 mm | One haunch moved 12.26 mm outward and the wheelhouse rim 9.74 mm. The tyre stayed put. | Show which parts follow the surface and which are fixed in the chassis frame. Verify tyre clearance separately. |
| Shift the lamp opening aft by 20 mm | The rim moved 17.06 mm aft and 8.98 mm up. The cover moved 17.23 mm aft and 9.04 mm up. The projector barrel and optic moved **0 mm**. | Declare whether the optics follow the socket, remain chassis-fixed or track an aim point. A clearance check alone cannot decide which behaviour the designer intended. |
| Change three fender blades to four | The working edit required three coordinated changes to count, pitch and chord. The result had 1,094 instances. | Accept count, end margins, overlap and a section family. Derive pitch and chord in physical distance along the opening. Report an infeasible pattern before cutting geometry. |

The headlight case is the clearest example. It was possible to make an internally consistent assembly and still leave a design relationship unspecified. I should have used the existing fitted-placement tools, including `.behind`, and declared the intended optical frame. The final file used no `.behind`, `.join`, `.source` or `.quality` calls. The engine cannot enforce intent that I throw away.

### The level of expression I want

Illustrative pseudocode only. The names show the relationships I want to preserve, and do not describe a supported syntax.

```text
corner = fair_network(hood, flank, fascia, lock=[arch, shut_line])
lamp   = pocket(corner, outline=lamp_rail, at=station(320mm), lip=rolled)
lens   = cover(lamp.rim, crown=lens_sections, seal=1mm)
optic  = mount(lamp.frame, aim=chassis.forward, behind=lens.inner, clearance=5mm)
gills  = fit_pattern(vent.walls, blade_sections, count=3, margins=ends, overlap=lap)
expect smooth(hood, flank, except=shut_line)
expect through(lens, sees=[optic, reflector], views=lamp_views)
```

Here the optic origin follows the socket while its aim remains tied to the car. A revision can change one relationship without redefining the other. The same operations should describe a camera lens in a phone, a fan grille in a laptop or a door in a curved enclosure. Keep the reusable operations in the kernel and the vehicle vocabulary in ordinary model libraries.

## Why zero warnings missed the problem

The revised car has one contact group, 16 reported checks and zero declared seams. Twelve checks concern regions and four concern wheel dimensions. Some region checks cover only depth. The generator also samples the quarter rail and asserts more than 5 mm of lens clearance at selected bezel rings. Useful evidence, with limited coverage.

**The shell and rear deck meet exactly, yet their shading can disagree.** I inspected `upper_shell.rear` against `tail_deck.front` at all three LODs. All 124 intervals matched. Maximum measured gap was 0 mm and maximum facet angle was 0.299°. The inspector still measured a peak shading-normal difference of **21.81°** near the outer shoulder. The reported “complete” result concerned positional continuity, G0.

I independently compared the exported GLB normals. Of 125 shared positions, the median difference was about 0.008°, while **eight exceeded 10°**, clustered near the two outer shoulders. The largest vertex result was about 26.3° near world position (−935.55, 830.80, −1387.72) mm. The four outermost points on each side exceed 10°. The other 117 stay below 0.5°. The inspector samples along edges and the second calculation averages selected face-corner normals at vertices. The peaks need not coincide numerically. This is a local risk worth isolating under moving light. It does not establish how much of the seam a viewer sees or whether both sides should be smooth everywhere.

The default LOD 0 review had **zero explicit failures, 221 heuristic candidates and 1,132 skin edges without complete seam measurements**. There was no car-specific review plan. A deliberate gap between wing elements is one of the flagged examples. Treating every candidate as a hole would be as misleading as treating zero failures as approval.

### What I would change in the kernel

- **Define the boundary before sampling.** A shared rail should own correspondence, direction and physical span. Adjacent skins consume the same rail. Declare a smooth continuation, controlled crease, shut gap or open boundary. Use G0 for position, G1 for tangent planes and G2 for curvature where the design calls for it. Inspect the exported shading normals independently.
- **Solve the base surface before cutting it.** Extend the existing patch network and fairing to handle a constrained three-way corner with different edge sampling, pinned rails and local influence limits. The car's custom `fair_corner` relaxed a common grid for 54 passes at the front and 30 at the rear. I want to specify the locked features and error goal instead of tuning pass counts. Verify shape and striped reflections outside the edited region.
- **Keep derivatives from the parent skin through trimming.** The trimmed-panel fix in `src/fitting.rs` addressed a real defect where shallow return walls affected visible normals. Preserve `trimmed_panel_does_not_borrow_normals_from_shallow_return` and add separate tests for adjoining visible patches, mirrored seams, corner endpoints, UV splits and exported tangents. Blind vertex welding would erase intended hard edges.
- **Locate the first invalid section.** During this build, offset folds, collapsing tapered rims and thin profile caps required trial and error with backing directions, radii, thickness and resampling. For E200 or W301, report the cross-section, failing pair and controlling parameter. Return a tested feasible interval when available. Preserve the last valid preview and mark it stale when the new design fails.
- **Make missing coverage visible.** Show verified, failed, unverified and intentional separately. Suggest plausible adjacent edge pairs, rank new issues by visible area and highlight severity, and group symmetric duplicates. Let the author confirm the relationship. Never infer that all nearby boundaries should be smoothed.

## Speed and the real iteration loop

| Operation on the revised car | Wall time | Scope |
| --- | ---: | --- |
| Python generation | 1,478 ms | Median of 3 fresh processes, all identical |
| Direct release check | 819 ms | Median of 3 |
| One Fender beauty render | 1,064 ms | Median of 3 fresh processes |
| Full build | 2,631 ms | One run with all LODs, excluding the custom studio |
| First live-worker request | 1,104 ms | 64.85 MB returned |
| Repeat, unchanged | 104 ms | Median of 5, 1,088 reused, 0.29 MB |
| Carmine colour edit | 174 ms | Median of 5, 1,032 reused, 3.43 MB |
| Local louver lift edit | 111 ms | Median of 5, 1,070 reused, 0.99 MB |

The generator cost about **13 times** the warm worker time for the louver change. A faster triangle loop alone would leave most of this wait in place. The paint edit also cost more than the small geometry edit. Trace material fan-out and payload composition before deciding what to optimise.

Keep feature definitions persistent, hash their dependencies, recompute affected surfaces and trims, then send only changed geometry, transforms, material parameters or maps. Let the same evaluated scene answer pick, section and camera-only requests. Keep a persistent numerical evaluator available for trusted external authoring when needed. A generated review file should remain safe to open without executing its author's Python.

These timings cover separate stages. The worker measurement starts after the source write and stops after reading its response bytes. It excludes the generator, file watcher, browser transfer, GPU upload and frame presentation. The measurements do not establish end-to-end interactivity. Instrument save → evaluate → solve → encode → transfer → first correct frame, tagged with the same revision. Measure cold and warm runs separately, including cancelled edits.

## What it would take to claim visual fidelity

**Geometry.** Establish the wheel centres, track, stance, roof arc, daylight opening, shoulder and lamp extremities from matched cameras before adding small parts. The model measures roughly 4,572 × 2,027 × 1,322 mm including mirrors, with a 2,457 mm wheelbase. Matching these dimensions still allows a wrong quarter-window outline. Use the existing tracing and matching tools to record image landmarks, lens assumptions and uncertainty. Fit several views, reserve an independent photograph and compare silhouettes, landmark errors and sections. Avoid fitting perspective distortion into the body.

**Lighting and materials.** The car used ambientCG Rubber004, Metal009 and Fabric004 maps, OpenGL normals, paint clearcoat, procedural finishes and local masks. Fabric004 is a proxy for woven carbon. The crest and lettering were drawn locally. The custom studio in `examples/rs992/main.rs` added 340 lines of example-specific work, approximated transmission and shadows, and recognised particular lens material names. A UV endpoint bug also reached that path. Promote the common behaviour into shared material semantics and rendering tests. Compare a clear cover over an optic, a normal-mapped weave, coated paint and tyre rubber at the same scale, camera, environment, exposure and tone mapping in the browser, offline review and a GLB consumer. Explain unsupported effects explicitly.

**Inspection sequence.** Show a simple clay silhouette against references, moving zebra highlights, cutaway and grazing views of openings, material and UV passes, then the finished car. Reuse the exact cameras across revisions. In the web viewer, pin a bad pixel to its feature and keep the previous revision available for a blink comparison. Preserve the same URL after an invalid edit. This would have caught more of the user's concerns before the first review.

**Delivery budget.** Dark opaque glazing and omission of the engine and cabin were deliberate. The undertray, grille relief, some panel lines and markings remain approximations. The result is a detailed exterior study. No calibrated held-out photo match or target-device performance test established 1:1 accuracy or game readiness.

| Level | Triangles | GLB size | Fraction of LOD 0 bytes |
| --- | ---: | ---: | ---: |
| 0 | 1,137,236 | 64.85 MB | 100% |
| 1 | 754,760 | 59.86 MB | 92.3% |
| 2 | 644,452 | 56.83 MB | 87.6% |

At LOD 2 the car still carries 56.7% of the triangles. The upper shell, rear deck and windshield stay at 90,780, 39,996 and 13,776 triangles respectively at every level. The reported base RGBA8 texture cost falls only from 107.7 to 104.4 MB. File size, decoded texture cost and runtime frame time are different budgets.

Use the existing visibility and baking facilities, then extend them to sampled skins. Preserve trim loops, seam correspondence, silhouette and reflection quality as screen size falls. Bake small relief where it no longer has visible parallax. Keep the actual air gap in a wing and the depth of a vent while they are visible. Budget texture resolution, draw submissions, resident bytes and shaded pixels independently. Measure transitions in motion.

## What I would build next

**Keep the compiler as the product's centre.** One deterministic design should feed the web preview, CPU diagnostics and exported assets. Keep `.mesh` and JSON compatible through the same intermediate representation. Python is useful for numerical exploration. A full migration to Python would leave the attachment, continuity and verification problems intact. I would also defer a general-purpose CAD rewrite, a second viewer and a catalogue of car-specific primitives.

| Order | Work | Evidence required to ship |
| --- | --- | --- |
| P0 · Make failures reproducible | Preserve the revised car. Add a separate GT3 RS corner fixture extending the existing native lamp benchmark with the fascia, flank, hood outlet and gills. Save the previous camera set, explicit review plans and deliberate failures. | A displaced optic, a paint sliver, a bad normal at a zero-gap seam and a kinked window rail each fail the right test. A deliberate shut line and wing slot pass. |
| P0 · Preserve design relationships | Carry named rails, surface frames, local coordinates, mounting policies, pattern ownership and source spans through both front ends and the solver. | Shoulder +30 mm, socket +20 mm and blade count 3→4 each take one authored value. No manual offsets. Pick the mirrored fourth blade at every retained LOD and recover the same authored owner. |
| P0 · Make highlights dependable | Add constrained multi-patch fairing and derivative tests at trimmed three-way junctions. Separate design continuity from exported shading. | Double tessellation density without moving anchored features beyond tolerance. The shoulder regression locates the outliers. An approved sharp boundary keeps its edge. |
| P1 · Shorten the correction loop | Keep evaluation and review incremental. Expose a revision-linked result with a crop, source location, dependent features, proposed fix and unverified checks. | Measure at least 30 edits per class, p50 and p95 from save to correct frame. Verify stale results cannot replace a newer revision. Compare total agent tokens and correction turns with the current generator. |
| P1 · Establish image and runtime budgets | Pair matching and held-out photos with shared optical material tests, adaptive LOD and target-device captures. | Report projected contour error, material deviations, triangle and texture cost, draw count and frame time at named distances. Review motion across LOD transitions. |

### Proposed first acceptance test

Build the new corner in compact native source without a numerical geometry generator. Retain the Python version as an independent comparison. Start with **0.05 mm** positional tolerance and **1°** maximum shading-normal deviation for a declared smooth painted join, excluding named creases. Use the lamp's **5 mm** clearance requirement across its declared inner surface and test the louver openings from both grazing cameras. These are initial fixture targets to calibrate against the reference. Other assets need their own tolerances.

Run the three edits independently and together, then undo and rebuild from a clean process. Compare geometry, named relationships, normals and matched views across all LODs. Reject a case where increasing sample density changes the physical design. Keep a deliberate failure for every success criterion. Give the same task to a fresh agent with only the source and short guide. Track the number of manual corrections the user has to make.

**The standard I would use for Meshwright is whether the next edit stays small, predictable and visibly correct.** If the user says “move that lamp back,” I should be able to change one value, see exactly what followed, and know which evidence supports the result.

## Evidence and replay notes

This is a snapshot of the local checkout on 16 December 2026. SHA-256 prefixes for the revised generated source and the release executable were `272d4cd7ffb8ad36` and `90f0d8acac1fb80c`. The paired images in the illustrated edition use the same release compiler, lighting and cameras for both saved designs. They isolate design revisions under a common renderer. They cannot isolate the earlier compiler fix or establish photo similarity.

- **Design and sources** — `examples/rs992/README.md` records the photography, Porsche dimensions, material provenance and rebuild steps. `examples/rs992/author.py` owns the design. `examples/gt3rs.mesh` is its generated snapshot. `examples/rs992/*.json` hold the review cameras.
- **Engine paths** — `src/fitting.rs` and `tests/regions.rs` cover trimmed normals. `src/live.rs`, `src/solve/cache.rs` and `src/export.rs` are the starting points for evaluating cache and payload behaviour. The matching, diagnostic, region, review, optics and benchmark guides under `docs/` describe capabilities available at review time.
- **Independent seam scan** — Intersect the two GLB position sets. For faces with exactly two shared vertices, select candidate skin faces with unit face normal Y above 0.005 and absolute Z below 0.45. Average the attached vertex normals per side at each shared point and compare their directions. This orientation filter is specific to this fixture. Repeat for all three exports.
- **Timing inputs** — Alternate the original with paint `#DA2029` → `#DA4029`, then separately change the louver lift coefficient from 18 to 21. Use the same LOD 0 worker. Fresh-process CLI timings used the release binary directly, excluding Cargo. MB denotes decimal megabytes.

Run from the repository root against the generated snapshot. The final commands write review outputs.

```sh
./mw inspect examples/gt3rs.mesh --seam upper_shell.rear tail_deck.front --lod 0
./mw inspect examples/gt3rs.mesh --surface upper_shell --lod 0
./mw review examples/gt3rs.mesh
./mw render examples/gt3rs.mesh out/GT3RS/Corner.png --view examples/rs992/Fender.json zebra
```
