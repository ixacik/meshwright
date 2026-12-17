# Meshwright assembly feedback from the cyberdeck and reactor

This document records the original failure and acceptance criteria before the repair. See [the assembly guide](assembly.md) for the implemented workflow and its limits. The current cyberdeck uses fitted rows, a shared legend atlas and a linear slide. The old crossing scan at the end now serves as a negative regression check.

**Make it easy to describe what connects to what, then check whether the resulting assembly works.** Spatial reasoning and automatic fit checks should come before shorter syntax. The biggest token savings would come from avoiding manual coordinate calculations and repeated repair attempts.

Keep the model readable as a file. Components, loops, physical units, shared materials, live previews and source-linked inspection worked well. The [cyberdeck](../examples/Cyberdeck.mesh) took 363 lines across seven model files for 593 instances and 133,014 triangles. That excludes the shared library, artwork and review plan. It also excludes the effort of finding mistakes.

## What slipped through

**Cyberdeck.** All 5,770 [declared clearance pairs](../examples/Cyberdeck.review.json), seven contacts and four visibility checks passed. None tested the [side fins](../examples/cyberdeck/service.mesh#L22-L26) against the [rubber end stops](../examples/cyberdeck/controls.mesh#L68-L73). I centered the fin origins, then tilted each fin 14° about its base. The row extended farther at one end. The final fin on each side reached 19.856 mm along Z, past the stop boundary at 19.500 mm. Those bounds overlap by 0.356 mm along Z. A triangle test confirmed both crossings. The bounds alone do not measure penetration depth.

**Reactor.** The supplied review reports the ladder's outer face 34 mm inboard of the deck edge. That is a placement measurement. Whether the deck blocks the climb depends on the landing opening and the space a person needs to pass through it. A ladder could clear every solid and still be unusable. The reactor source was unavailable for independent measurement here.

The fins need automatic discovery of an unusual collision. The ladder needs a way to express and check intended use. Both need feedback that leads back to the editable declaration.

## Priorities and acceptance tests

### 1. Discover suspicious assembly relationships automatically

Start with the existing [crossing, contact and access tests](review.md). Scan nearby pairs, group results by source declarations, then compare instances within each pattern. Rank new or exceptional relationships first. Preserve a separate path for systematic mistakes that affect every copy.

An all-pairs cyberdeck scan checked 175,528 pairs and found 423 transverse crossings from 85 source-line pairs. Some are intentional, including keycaps overlapping their feet. Of 22 side fins, only the last one in each bank crossed an end stop. That should produce one finding near the top of the report.

Suggested output for a proposed physical audit:

```text
CHECK  Last fin crosses rubber stop in both banks (2 of 22 fins)
       service.mesh:25 × controls.mesh:73   Z bounds overlap 0.356 mm
       Inspect the rotation pivot and the row's end margins.
```

Keep three outcomes distinct. A violated declared relationship fails. An inferred problem gets a ranked warning. Missing information stays untested. Permit intentional insertion at a named joint with a depth or region limit, so an exemption cannot hide a new collision elsewhere.

Extend discovery to unsupported assemblies, unexplained gaps, disconnected pipe ends, inconsistent panel alignment and blocked controls. Use explicit human dimensions for reach, step height and handrail checks. Treat inferred scale as a hint.

**Acceptance test.** Surface the paired fin defect without a handwritten selector. Moving the row into place clears the finding. A deliberately embedded key stem produces no repeated noise. A disconnected pipe still gets flagged when every copy has the same fault.

### 2. Derive placement from the host surface

Build on [anchors, seats and pockets](realism.md). Give arrays a center pivot and distribute their transformed footprints inside a named surface with specified edge margins. Measure in the host's local frame. Let components expose mounting faces, working axes and occupied space.

**Acceptance test.** Rotate the fins, resize the backing plate or change the count. Both margins remain valid, or the compiler identifies the minimum extra span needed. The author never calculates a compensating offset.

### 3. Preserve relationships through edits and motion

Store design intent in the source. Derive placement and validation from the same declaration. Start with one-way dependencies and report cycles or incompatible limits. Keep component-specific decisions, such as a bracket design, in the component library.

| Edit | Relationship to preserve |
|---|---|
| Raise the reactor deck | Ladder spans ground to landing, brackets reach their mounts and the climb path stays open. |
| Change vessel radius | Coils follow the new surface at the specified gap and meet the collector. |
| Move a pipe socket | Both endpoints remain seated and bend limits hold. |
| Increase key height | The display clears the keys through its entire travel. |

Add a native linear slide alongside [hinges](composition.md). The [83 mm screen slide](../examples/cyberdeck/display.mesh#L25-L30) currently uses a 120 m hinge radius to approximate translation. Test an obstacle that blocks only the middle of the stroke. Report the first blocked position and distinguish sampled poses from continuous coverage.

### 4. Show the problem and its cause together

Extend [doctor](doctor.md) and [edit feedback](feedback.md) with one inspection sheet per distinct cause. Show the assembled joint, an isolated pair and a section through the measured point. Include both source lines, loop indices, local dimensions and a reusable camera. For repeated parts, put a typical instance beside the exception. Prioritize changed relationships on subsequent saves.

**Acceptance test.** The fin crop shows the last blade and stop even when the handle obscures the crossing. The ladder crop shows the landing edge and required access space. Compact output links to these views without listing every pair.

### 5. Choose smoothness from projected error

Use the existing [adaptive sampling](adaptive.md) as a foundation. Accept reference views or a viewing-distance range, a silhouette tolerance in pixels and a triangle budget. Preserve sharp design edges and matching seams. Report which visible spans exceed the target when the budget runs out.

**Acceptance test.** A small bolt and a large curved vessel share a scene. The vessel silhouette stays smooth at the target view without assigning the bolt the same segment count.

### 6. Reduce source and repair costs

- Fix atlas validation. The [four-key example](graphics.md#share-one-atlas-between-keys) reproduced four W314 warnings. Check each key against the ink inside its selected UV cell and retain detection of genuinely clipped glyphs.
- Subdivide long, thin bevel strips automatically. The cyberdeck needed a [custom perimeter helper](../examples/Cyberdeck.mesh#L19-L23) to remove thin-triangle warnings on ordinary sheet parts.
- Supply reusable components for louvers, fasteners, connectors, cable runs, knurled controls and mounting brackets. Give each component useful anchors and default fit checks.

Measure source tokens, diagnostic tokens and repair iterations together. Track confirmed defects missed, unrelated warnings reviewed and manual coordinates changed after a resize. A shorter file that takes longer to repair is a regression.

## First implementation milestone

Use the cyberdeck as a regression fixture for grouped crossing discovery and the reactor ladder as a second fixture once its geometry is available. The following reproduces the broad scan with today's CLI. Keep this exploratory plan separate from the model's declared checks.

```sh
work=$(mktemp -d)
cat > "$work/scan.json" <<'JSON'
{
  "scan_geometry": false,
  "clearance_groups": [
    {"name": "All pairs", "parts": ["*"], "against": ["*"]}
  ]
}
JSON
./mw review examples/Cyberdeck.mesh "$work/scan.json" "$work/out"
```

Inspect `geometry_checks` in `$work/out/review.json` for `blade_0_10` against `end_1_0` and `blade_1_10` against `end_0_0`. These tests detect transverse crossings. Coplanar contact, complete enclosure and usable access require separate checks.
