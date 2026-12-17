# A complete model in compact .mesh source

Planning draft · 2026-12-17 · [Roadmap](roadmap.md) · [Scottish Fold measurements](ScottishFold-Engineering-Feedback.md)

**Implementation update, 2026-12-17** — Use the [working guide](native.md) for the syntax implemented in the compiler. [ScottishFoldNative](../examples/ScottishFoldNative.mesh) reached 3,899 authored tokens. The [migration inventory](native-migration.md) and [roadmap](roadmap.md) separate verified examples from remaining requirements. The design sketches below describe the original target.

**Goal** — An agent can start with an empty file, create an unfamiliar object, inspect it, make a local change, and deliver a photographic render without writing, opening or running a model-specific Python script. A fresh agent can repeat the edit using the source and a pick.

The unit of success is an accepted edit to a convincing model. Short files that hide the work in generated includes, images, prebuilt geometry or an object-specific engine function fail the exercise.

## What counts as native

* One entry file is sufficient. Optional reusable .mesh modules keep large projects navigable. A model can supply its own functions, operators, materials, checks and shots. The built-in library is versioned. A single-file export can inline project modules while retaining source names.
* A clean build starts from the authored files and declared original inputs. Generated geometry, shader maps, hair roots, lookup tables, solver results and caches live under the build directory. Deleting them must leave the authoring workflow intact. Original scans, fonts, artwork and reference images can be explicit resource inputs. For the cat, regenerate the procedural maps from .mesh.
* The editor, command line and built-in tools expose the entire workflow. Keep native JSON input compatible through the same compiler. Existing JSON plans remain valid, with inline checks and shots lowering to the same data. The agent need not maintain sidecars.
* Distinguish **no author Python** from **no Python runtime**. The first is the priority. Today [the launcher](../mw) uses a Python adapter for Blender/Cycles. A maintained adapter can consume a compiled scene, with no modelling logic unique to a project. Require the Rust path to check, build, review, preview and export the geometry without Python. A completely Python-free photographic execution path is a separate backend decision.

## What the repository actually needs

There are 36 Python files under `examples/` in this snapshot. Grouping by primary job gives the following migration checklist. Some span categories. Historical generators with native successors count as evidence of prior needs, not proof of missing features.

| Primary job | Files | Examples | What to bring into .mesh |
| --- | ---: | --- | --- |
| Shape, layout and assembly | 12 | [Cat](../examples/scottish_fold/sculpt.py), [Viper](../examples/viper/design.py), [laundry](../examples/living/laundry_folds.py), [cords](../examples/classic/cords.py) | Spatial fields, profiles, paths, networks, soft forms and relationships |
| Paint, masks, images and surface detail | 15 | [Tabby markings](../examples/scottish_fold/coat.py), [carpet](../examples/living/carpet.py), [fabric](../examples/living/laundry_weave.py), [patina](../examples/materials/patina/make_maps.py) | Continuous attributes and composable 2D and 3D pattern functions with native baking |
| Grooming, lighting and rendering | 6 | [Cat portrait](../examples/scottish_fold/portrait.py), [setup](../examples/setup/render.py), [guitar](../examples/stratocaster/studio.py) | Strand groups, cameras, lights, material layers and shot lists |
| Calibration, verification and provenance | 3 | [F40 corner](../examples/f40_corner/verify.py), [Viper trace](../examples/viper/provenance.py) | Source ownership, parameter trials and repeatable observations. Test harnesses may remain independent. |

The cat's 4,392,771-token .mesh expansion stored sampled geometry. The compact rules already fit in 5,811 tokens of geometry, 3,185 of appearance, 4,265 of grooming and studio work, plus 397 for review. The [existing native MacBook](../examples/macbook-compact.mesh) and [Liberty](../examples/liberty-compact.mesh) demonstrate how much can move into source today. Benchmark old generators against their native replacements before adding operators.

## Design the language around three layers

1. **Engine operations** own numerically sensitive, expensive or topology-changing work. Examples include finding intersections, extracting a surface, propagating a frame along a curve, and solving a contact. Each operation has an explicit domain, accuracy controls, cost limits, source references and diagnostics.
2. **Reusable .mesh operators** combine those operations. A fluted profile, folded edge, recessed insert, seam stitch or combed pile should take a few arguments. A successful reusable technique can graduate into a standard module. Only move it into Rust when there is a measured robustness, performance or representation need.
3. **Project source** describes the distinctive choices. A particular ear fold, wheel profile or fabric pattern belongs here. The language must let me invent an operator for a shape the engine developer has never seen.

The key design rule is **one surface can have many independent editable regions**. A region can overlap another region, cross a material boundary or span multiple parts. Selection, dependencies, sampling, review, painting and grooming need the same identity. A merge should retain contributing regions. A cut should identify both the host and the cutter. Ambiguous correspondence must be reported.

## Primitive inventory

The names below describe capabilities. Some already have excellent syntax. Preserve those names and supply combinations and missing operations before adding synonyms.

| Family | Build on | Needed for complete native authoring |
| --- | --- | --- |
| Values, expressions and collections | [Block functions and samplers](curves.md), [components and patterns](composition.md) | Typed lengths, angles, vectors, frames, colors and bounds. Named arguments, defaults, records, ranges, bounded map/filter/fold, deterministic indexed noise, interpolation tables and functions returning geometry or fields. Preserve existing bare-number files. |
| Coordinate systems and queries | Anchors, rays, local transforms, [spatial queries](intelligence.md) | First-class frames along curves and surfaces, parallel transport with twist control, project, closest point, signed and unsigned distance, tangent, curvature, geodesic distance, inside, occlusion, area and attribute sampling. Declare query dependencies and reject cycles. |
| Curves, outlines and sketches | Profiles, arcs, SVG, offsets and sweeps | Shared path values in 2D/3D, Bézier and spline evaluation, fit through landmarks, split, trim, extend, intersect, offset, resample by arc length, variable-radius spine and branching graph. Preserve named stations through sampling. |
| Rigid solids and detailing | Existing stock, plate, extrude, revolve, loft, sweep, pipe, cuts and [seating](realism.md) | General unions, differences and intersections with explicit precision, shell, thicken, draft, chamfer, variable fillet chains and corner treatment. A cutter can also drive its insert, seal, reveal and fit check. Preserve planar and cylindrical faces where required. |
| Designed surfaces | [Patch networks](patch.md), G2 joins, fairing, regions and adaptive grids | General bounded parametric sheets, periodic seams, poles, trimmed spline patches, rail networks, boundary constraints, thickening and offsets with error estimates. Today's [parametric](curves.md) closed form requires level rings with increasing Y. Retain its compact fast path. |
| Implicit volumes | [Blend and sdf](blend.md), [envelopes](organic.md) | Composable bounded scalar fields, analytic distances and general sign fields, anisotropic sections, swept profiles, smooth min/max/difference with local widths, warps and masks. One shared extraction with local resolution and topology checks. Support conversion from closed solids. |
| Sculpting and topology | Indexed cages, Loop subdivision, strokes, conform, bend, taper, wrap | Stable region selection, symmetry with per-side overrides, grab, crease, smooth, inflate, pinch, flatten, directional displacement, preserve-volume options, local relax/remesh, inset, bridge and edge loops. Offer direct sparse cage edits for shapes that resist formulas. |
| Constraints and assembly | [Assembly](assembly.md), [solve](intelligence.md), [repair](repair.md) | Persistent coincidence, tangency, thickness, clearance, contact, support, rigid vs conforming attachment, protected regions, bounded multi-control solves, remaining freedom and minimal conflicting goals. |
| Attributes and graphics | [Finishes](finishes.md), [masks](graphics.md), UVs and text | Scalar, color and vector fields in rest, local, world, UV and path coordinates. Curves, gradients, distance masks, repeat, warp, noise, cells, blend modes, layers, fonts, atlas packing and physical units. Reuse an expression for albedo, roughness, normal, height, displacement, transparency, emission and distribution. |
| Materials and volumes | PBR, printed graphics, glass, [photography plans](blender.md) | Layered physical materials, fibres, sheen, subsurface and transmission. Bounded density, emission and scattering volumes for clouds, foam and smoke. Report unsupported preview or export channels. |
| Repetition, populations and strands | Arrays, path following, [Python field helpers](fields.md) | Surface and volume sampling by area, density and exclusion, stable IDs, instancing, variation, branching, aggregate strand primitives with length, direction, clumping, curl, taper and collision. Keep millions of instances out of the source and inspector part list. |
| Soft construction and motion | Hinge, slide, [cloth](cloth.md), catenary helpers | Editable rest poses, pinned panels, sewn edges, gravity, contact, pressure, ropes, deterministic settling, joints, weights, constraints, pose curves and corrective fields. Cache simulated results with a reproducible recipe. |
| Scenes and scale | Components, [world planning](world.md), viewer and Blender bridge | Nested references, instancing, terrain and height fields, partitions, selective rebuilds, cameras, environments, lights, exposure, depth of field, output passes, named shots and render presets. |
| Evidence and inspection | [Observe](observe.md), [review](review.md), matching, history | Inline intent predicates, reference landmarks, held-out cameras, region pixel budgets, per-edit crop comparisons, source spans, measured sensitivities, material and geometry protection, multi-file transactions. |

Keep the mathematical escape routes explicit. A curve is a function of one parameter, a sheet of two, a solid boundary can be a zero crossing in three dimensions, and an attribute can be evaluated on any of them. Sparse custom topology, bounded procedural construction and solvers cover cases that continuous functions alone cannot express. Distinguish true distance from a general scalar function. Using a warped function as a metric can silently break offsets and clearance.

## What concise authoring should feel like

These are **proposed syntax sketches**, with project functions omitted. They are examples of the interface to design. They do not compile today.

```mesh
asset Fold:
    units mm
    control upper_left = 1.5 in [0,5]
    control upper_right = 1.5 in [0,5]
    control curl = 18deg

    trunk = envelope(spine, sections=girth)
    head = sculpt(skull, cheeks, bridge, muzzle, ears)
    tail = tube(tail_path(curl), radius=tail_radii)
    skin = union(trunk, head, width=neck_width)
        .union(tail, width=fade(tail.root, 32, 5))
        .keep_apart(tail.free, trunk.hip, gap=3)

    for side in [left,right]:
        orb = sphere(11.5).at(head.socket[side])
        gap = opening(side, top=choose(side, upper_left, upper_right))
        skin = drape_edge(skin, over=orb, aperture=gap, region=lid[side])
        require visible(orb.center, from=front)
        require covered(orb.upper, by=lid[side], from=front)

    coat = extract(skin, error=0.6, near={lid:0.08, toes:0.25})
    coat.paint(tabby(rest), roughness=0.82)
    coat.strands(flow=comb, length=nap, avoid=openings, seed=1408)
    require closed(coat) and components(coat)==1 and genus(coat)==0
    shot portrait = camera(face, lens=100mm, studio=window)
```

`opening`, `tabby`, `comb`, the section data and the anatomical names are authored by the agent. The reusable `drape_edge` operation describes a surface covering part of a curved insert. The same idea fits a rubber boot over a ball joint. A painted border uses a mask. A physically raised cord uses a sweep. These choices must stay distinguishable in clay and in the pick trace.

For a hard-surface model, use a different combination of the same building blocks.

```mesh
    seat = offset(display.outline, 0.25mm)
    bezel = stock.pocket(seat, depth=display.thickness)
    glass = display.rigid().seat(bezel.pocket)
    gasket = sweep(seat, section=seal_profile)
    require clearance(glass.edge, bezel.wall) in [0.2mm,0.3mm]
```

Changing the outline once should update all four features. The user can protect glass curvature explicitly. Provide a conflict explanation if the prescribed shape can no longer fit.

## Delivery order

Each milestone ends in a small working example and a surprise edit. Keep the existing compiler and viewer usable throughout.

### 0. Establish the baseline

Record source and expanded dependency tokens separately, including project modules, inline checks and shots. Count original resources and generated bytes separately. Capture total agent context, failed edits, time to first shape, edit-to-frame latency, transmitted bytes and independently rated images. Keep the existing cat, native Liberty, MacBook, guitar and Viper results as comparison fixtures. Use [the existing blind protocol](benchmarks.md) for unfamiliar subjects.

### 1. Ship a single working field from source to pick

1. Reuse the expression parser and block functions. Add a bounded typed expression representation that survives parsing. Serialize equivalent field nodes through the JSON schema. Lower ordinary existing forms unchanged. Preserve source spans, stable names, units, local frames, dependencies and parameters on each node.
2. Start with ellipsoid, variable-radius path, transform, mirror, smooth union and subtraction. Allow a bounded user function for shape and blend width. Evaluate in Rust using finite work and memory budgets. Reuse existing volume extraction where applicable. Start with a uniform grid and explicit bounds. Report unresolved thin features and insufficient bounds.
3. Emit a single surface and a separate mapping from hits to contributing nodes, named regions and local coordinates. Probe the controls to verify the direction of movement. Preserve ambiguous hits at blends. Extend existing pick, trial, protect, history and observe operations.
4. Demonstrate a curved branch emerging from a soft body with another section passing close without touching. Pick root and tip separately, adjust only the root blend, inspect the underside and undo. Repeat on an unfamiliar branching shape. This is the first implementation slice.

### 2. Make the native cat geometrically complete

Add adaptive local feature sampling with shared boundary samples and crack-free joins, a continuous aperture over a separate insert, regional deformation, anisotropic envelopes and sparse paths. Move [the anatomy and extraction](../examples/scottish_fold/sculpt.py) into compact source. Preserve separate upper and lower boundaries and side-specific expression controls.

**Gate** — Rebuild without precomputed vertex tables. Prove one closed skin with no unintended tunnel, no self-intersections and a free tail. A pick on a lid and a pick on the tail must expose distinct useful controls. Lower just the left upper lid by 1 mm. Verify exposed area decreases and the right eye, lower lid, cornea, paws and tail remain within stated tolerances. Compare matched frontal, grazing, rear and underside crops.

### 3. Keep surface appearance stable

Move [the coat](../examples/scottish_fold/coat.py) into shared spatial functions. Supply mappings independent of triangle enumeration, deterministic rest-space randomness and local material baking. Use the same functions on a patterned rug and a manufactured panel with print. Chunk internal resources without cutting the physical skin.

**Gate** — Replay the [one-number edit](ScottishFold-Engineering-Feedback.md#reproduce-the-probes). Distant fixed-camera albedo and clay must remain unchanged in a deterministic test. Verify protected samples directly as well. Report bytes by changed resource. Target an edit packet under 10% of the full snapshot for this fixture, down from 92.5%. Measure browser latency separately.

### 4. Remove the last model-specific render script

Add seeded populations, interpolated guides and compact strand batches, then inline shots, lights and review rules. Compile one scene description for the viewer and the maintained Cycles bridge. Use the same density, direction and exclusion masks in both. Show the preview approximation and list any unsupported output features such as native groom curves in a plain GLB.

**Gate** — Delete derived files in a clean fixture. Preview, build, inspect, review and render the cat, including whiskers, about two million hairs and three named shots, from .mesh alone. Change the lid again. No strands should cross the protected opening. Reuse the same operators for carpet pile and plant growth.

### 5. Close the other paths out of the language

| Fixture | Capability to exercise | Withheld edit |
| --- | --- | --- |
| Viper or another vehicle | Spline tables, networks, trims, optical inserts, continuous boundaries | Change one fender while protecting windshield curvature and gaps |
| MacBook and mechanical assembly | Sketch constraints, cutters, rigid seats, patterns and coupled dimensions | Move a port and preserve wall thickness, legends and seat depth |
| Living room | Fold and weave fields, procedural artwork, draping, instances and lighting | Resize the daybed, resettle fabric and preserve printed scale |
| Tree and flower | Branching, growth, thin sheets, curl, fields and stable populations | Bend one branch while preserving unaffected leaves and attachments |
| Articulated hand or shoe | Sparse cages, skin weights, deformation, seams and contact | Change the pose or last width and inspect deformation from a withheld angle |
| Large landscape or interior | Region streaming, instancing, terrain, bounded volumes and observation | Change one region while measuring distant resource stability |

For each historical generator, label the dependency as superseded, directly expressible, missing reusable algorithm, missing kernel operation or external test infrastructure. Port one example per distinct gap. A Python file existing in the repository is not itself a reason to add a primitive.

## Token budget and the everyday agent interface

* **Proposed first target:** at most 4,000 authored `o200k_base` tokens for native cat geometry, appearance, groom, checks and shots, including all project-specific helpers. Count shared standard modules separately. Record the measured split even if the target is missed. Require human comparison at the same camera and detail before claiming a saving.
* **Edit target:** from a fresh session, reach a real control within two observations. Return the relevant source slice, units, dependency scope, a small crop and the next legal actions. Give large buffers and reports handles. Offer more detail on demand. A clean edit should take a scalar change, a compact comparison and one accept or undo.
* **Discoverability:** build searchable signatures, valid combinations, examples and diagnostics from one operator registry. Let `mw how` retrieve the shortest valid recipe for a relationship. Keep explicit defaults inspectable. A terse spelling that costs three failed builds is expensive.
* **Quality guard:** track hidden edits and blind visual preference independently of syntax length. A perfectly connected skin can still have the wrong silhouette. A high count of sampled IDs can still miss a poor expression. Use region scale and protected appearance in the same report as topology.

## Implementation boundaries

The initial touchpoints are [language parsing](../src/language.rs), [form definitions](../src/spec.rs), [schema](../asset.schema.json), [volume extraction](../src/blend.rs), [provenance](../src/language/provenance.rs), [agent operations](../src/agent.rs) and [observation](../src/observe.rs). Later stages touch texture generation, [resource packets](../viewer/web/model.mjs), exports and the [Blender bridge](blender.md). Preserve old inputs, document diagnostic limits and run the [project verification commands](../AGENTS.md) at each implementation stage. This plan adds no new executable syntax.
