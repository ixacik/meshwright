# Modelling with an agent

Run `./mw how make a car windshield` for short recipes. The answers come from a local keyword index. Try `./mw describe patch` for syntax. Before creating or modifying a model run `./mw preview FILE` and share the full viewer link. Keep the same path throughout the session.

## Start with the relationship

The [coachwork exercise](../examples/CoachworkStudy.mesh) puts a curved window, integral pillar, vent, badge, print and rear lamp on one small panel. Its reusable [lamp bank](../examples/components/coachwork.mesh) uses a common carrier. Change the emitter pitch once to update the whole assembly.

| Intent | Construction | Evidence |
| --- | --- | --- |
| The badge remains rigid | Use a tangent frame, `.rigid` and `.seat` | Pairwise distances and bearing samples test different properties. |
| A print follows the skin | Use `print_on` on the host | Check the complete outline for stretch and visibility. |
| Glass defines its aperture | Give a [region](regions.md) a `.pane` with its own center, axes, crown and transition | Change the roof. Compare glass vertices, reflections and transmission. |
| A crease ends at the vent | Sculpt the primary skin first. Use local [polish](patch.md) with protected areas and a region with return walls | Inspect an oblique section and the highlight. |
| Hardware sets the recess | Use [nest and seat](realism.md) on stock or a shared region on a surface | Test the bearing, clearances and entry path. |
| A support spans two parts | Use [spanning, distribution and articulation](assembly.md) | Change the supporting dimensions and check motion limits. |
| A flexible trim follows a boundary | Use a sweep, edge follower or conforming detail | Check bends, thickness and contacts. |

A rigid guard compares a part with its own undeformed geometry during one build. To preserve an existing part's exact placement and geometry across proposals use `--protect ID`. A part that may move as a unit should use a rigid guard and explicit mount constraints.

## Ask small questions

```sh
./mw understand examples/motor.mesh --limit 6
./mw understand examples/motor.mesh --group fins --limit 3
./mw understand examples/motor.mesh --part shaft
./mw neighbors examples/motor.mesh shaft --limit 4
./mw space examples/motor.mesh body --anchor top
./mw space examples/motor.mesh body 1 0 0 .30 --anchor center
./mw explain examples/motor.mesh 'fins[0]'
./mw influence examples/motor.mesh body.top length=2 radius=1 --view front
```

- The overview groups names by prefix and ranks them by the largest bounding diagonal. Drill down with an exact instance ID. Use the actual reference list and parent for construction relationships. A shared prefix is only a naming convention.
- Positions and bounds use world metres. `space` casts six rays along the selected anchor's signed local axes by default. An explicit direction uses world coordinates. The optional final range uses metres. The queried part is excluded. Empty rays cannot guarantee room for a solid object.
- Neighbors are ranked by world bounding-box gap and center distance. A separate triangle test reports surface contact within 0.05 mm, including crossings. Full containment can escape this test. Use a [clearance review](review.md) for a physical guarantee under specified conditions.
- A pick or explanation includes the source path and operations. Each literal's `via` follows a shortest lexical dependency chain through intermediate declarations where available. This describes possible influence. Verify the effect by changing one scalar at a time with `influence`. Omit the steps for automatic discovery of up to eight root controls. Probes use 1 mm for lengths, one degree for angles and one percent for untyped values (0.001 at zero). Explicit offsets use the literal's existing units. Plain JSON controls use JSON pointers. The report includes bounds, anchor movement in mm, displacement in the frozen camera, and up to 24 changed instance IDs.
- Generated numeric data alone cannot recover the equations. `python3 examples/viper/design.py --explain RBrake2` traces a lamp back through the generator without writing the model. See [Python](python.md) for retaining source locations.

## Solve and compare alternatives

```sh
./mw solve examples/motor.mesh examples/motor.solve.json
./mw nudge examples/motor.mesh body.top 3 0 length=300,340 --view front --protect rail
./mw explore examples/CoachworkStudy.mesh roof=14,23 vent=.08,.14,.17,.19 haunch=24,36 --out target/alternatives --width 512
./mw explore examples/CoachworkStudy.mesh roof=14,23 haunch=24,36 --out target/highlights --view front --pass zebra
```

[The motor plan](../examples/motor.solve.json) sets a 320 mm local Y separation at the housing while freezing the rail. Use the [solve schema](solve.schema.json) for up to 16 controls and 64 simultaneous goals. `x`, `y` and `z` measure the second anchor relative to the first in the first anchor's frame. `distance` is unsigned. These four measurements use millimetres. `angle` measures outward normal separation in degrees. Each tolerance is positive and weights the corresponding residual. The search makes bounded probes and secant steps along one control at a time. It can stop at a local minimum. A missed goal returns the best trial and a failing status. Only a passing solution can write a new sibling via `--out`.

`nudge` requests a signed image displacement in full-frame pixels, positive right and down. Supply bounded root controls. Use the returned `target_met` and residual to decide whether to accept the best proposal. Like [fit-shape](matching.md), it may return a partial improvement. A single projection leaves depth ambiguous. Use multiple cameras and reserve an oblique holdout for validation. A fit plan can set `protect` and `require_fits` to reject invalid trials.

`explore` accepts a Cartesian product of up to 32 combinations. Supply a new directory. Its index.html shows the original and each alternative under the same camera. Drag the divider to compare, or focus it and use the arrow keys. Select a rejected trial to see the reason. The report records changed IDs, warnings and rejected trials. A compiled shape with a bad seat retains its image for debugging. An impossible shape gets a diagnostic. In this example vent .17 loses the badge's bearing land and .19 puts its center over an opening.

To keep a chosen combination, register a new sibling output path with preview and run `./mw apply examples/CoachworkStudy.mesh roof=23 vent=.14 haunch=36 --out examples/Chosen.mesh`. Repeat `--protect ID` to freeze several parts. Protection checks frame, points, triangles, UVs, normals and material assignment. Lighting, material contents, animation and texture changes need separate review. All proposal commands leave the input untouched. Root .mesh controls must be unique numeric assignments. JSON edits preserve values and reformat the document. These commands check authored fits but do not run the external review plan. Run `./mw critique FILE` before accepting a candidate.

## Recover a reference outline

`./mw trace mask.png --mode dark --threshold 128 --width-mm 72 --tolerance 1.5` follows closed pixel boundaries. Use `light` for a light subject or `alpha` for transparency. Contours are ranked by absolute area, with holes marked. Use `--index 1` for the next contour. Output pixels use image coordinates. Supplying the selected contour's physical width adds an editable, centered .mesh point list with Y up. Simplification tolerance uses pixels. Review corners, winding, holes and any contact with the image edge. Thresholding requires a separable mask. Use [the manual tracing tool](../scripts/trace.html) for photographs with shadows or occlusions. Keep projected dimensions distinct from measurements of a rectified plane.

## Keep the scene in memory

Run `./mw agent FILE` with one [request](agent.schema.json) per line or use [Python Session](python.md). In a fresh session try the following sequence. Save a shape edit before the second reload.

```jsonl
{"op":"reload","compact":true}
{"op":"batch","revision":1,"requests":[{"op":"understand","limit":3},{"op":"explain","part":"badge"},{"op":"space","part":"badge","anchor":"top"}]}
{"op":"influence","revision":1,"part":"body","anchor":"surface(0.5,0.4)","controls":[{"name":"roof","step":2}]}
{"op":"reload","revision":1,"compact":true}
{"op":"compare","revision":2,"part":"body","axis":"v","station":0.4,"range":[0.2,0.8]}
{"op":"critique","revision":2,"out":"target/study","part":"window_cover","limit":1}
```

Compare uses the previous successful revision at the same detail level. Omit the section fields for ordinary solids. Read-only solve takes the plan inline. Influence and solve reparse the saved file to test candidate edits and reject a baseline asset mismatch. Keep files stable during a request. Failed reloads keep the last valid scene. Revision numbers belong to one process.

## Review and hand off

Run `./mw check FILE --agent --brief --strict` during iteration. Then run [critique](doctor.md) to review declared constraints, uncovered properties, assembled and isolated crops, sections, reflected stripes and transmitted grids. Visual leads need judgment. Use [Blender and Cycles](blender.md) for final lighting or native editing. Run [the modelling benchmark](benchmarks.md) to measure the cost of each workflow.
