# Meshwright

[Modelling roadmap and progress tracker](docs/roadmap.md) · Priorities, acceptance checks and measured results

Meshwright is a headless Rust asset compiler for AI agents. Give it a profile, a few dimensions, materials and relationships. It builds closed triangle meshes, places the components, checks the assembly, and exports GLBs and inspection renders. It runs locally on the CPU. The calling agent supplies the design. No model weights, API keys, Blender installation or graphics context are needed.

Use [live preview](docs/viewer.md) to model and inspect changes. [Observe](docs/observe.md) returns three pickable views, unobserved parts and ranked checks. An agent can preview a parameter edit in memory, compare it with the last saved model and test dimensional contracts. Use the optional [Blender bridge](docs/blender.md) for final lighting and Cycles renders.

For a large model assembled from separately owned source files see the [native GT3 RS](examples/gt3rs-native.mesh). Use [section contracts](docs/team.md) to work in parallel, [adaptive sampling](docs/adaptive.md) for controlled silhouettes and [clearance reviews](docs/review.md) to check adjoining parts. The example runs without a Python geometry generator.


## Inspect a design and propose an edit

The [agent modelling guide](docs/intelligence.md) starts with a small [car body study](examples/CoachworkStudy.mesh). Its glass sets the aperture curvature, the rubber seal follows the opening, and three lamps share a rigid carrier. Move the vent too far and the badge loses its support.

```sh
./mw how make a windshield
./mw observe examples/CoachworkStudy.mesh --out target/survey
./mw handles examples/CoachworkStudy.mesh outlet_wall
./mw trial examples/CoachworkStudy.mesh outlet_wall vent=0.11 --protect window_cover --out target/vent-trial
./mw understand examples/CoachworkStudy.mesh --part badge
./mw influence examples/CoachworkStudy.mesh badge.center
./mw explore examples/CoachworkStudy.mesh vent=.08,.14,.17,.19 --out target/vent-study
./mw critique examples/CoachworkStudy.mesh --part window_cover --limit 1
./mw solve examples/motor.mesh examples/motor.solve.json
```

In the [viewer](docs/viewer.md), select `outlet_wall`, find the `vent` control and choose **Drag in view**. Protect `window_cover` and inspect the comparison on release. The source stays unchanged until you explicitly apply a [history receipt](docs/history.md). For a failing assembly, [repair](docs/repair.md) can test two alternative fixes with the same handoff.

Open `target/vent-study/index.html` to compare proposals under a fixed camera and inspect failed fits. The [Python API](docs/python.md) uses the same compiler and can retain the previous revision for section comparisons. The optional [Blender bridge](docs/blender.md) creates editable scenes and renders with Cycles.

## Watch a model take shape

Run the following command and open the full `viewer` URL it prints. The browser viewer needs Node.js 18+, the Rust toolchain and WebGL 2. Everything runs locally.

```sh
./mw preview examples/motor.mesh examples/tank.json
```

For a new project, run `./mw preview examples/Project.mesh` **before the source exists**. An agent can send the link in chat immediately. The first successful save appears in the waiting tab. Source, include and texture edits update the model in place, keeping the camera and reusing unchanged GPU resources. Failed edits leave the last good model on screen.

Drag to orbit, Shift-drag to pan and pinch to zoom. Click a part for its source or double-click to isolate it. Press I for lighting, detail levels and exterior checks. Use Design to inspect surfaces, Realtime for materials and Photography for progressive rendering. Copy view shares the current angle and selection on the same computer.

On macOS, `./mw walk --build-only` creates the [native Metal walkthrough](docs/walkthrough.md) of the living room. It follows edits to `examples/LivingRoom.mesh` and its dependencies. The full flat remains available through `examples/Setup.mesh`.

The room PNGs are local. For a fresh checkout, copy the PNGs in `examples/living/` and `examples/setup/` from a working copy before opening either scene. Recreating the rug and oak maps with [surfaces.mjs](examples/living/surfaces.mjs) requires the original camera photos.

`./mw preview` starts or reuses a background server on loopback. Use `./mw live` to run a foreground server, `./mw live --restart` after server updates and `./mw live --stop` to stop it. See the [viewer guide](docs/viewer.md) for tab behavior, rendering limits, ports and final delivery.

### Optional example assets

Run the relevant generator from the repository root before opening these examples in a fresh checkout. Git ignores the generated files.

| Example | Generator |
| --- | --- |
| Hand | `python3 examples/hand/detail.py` |
| Patina maps | `python3 examples/materials/patina/make_maps.py` |
| [Scottish Fold](examples/scottish_fold/README.md) (expanded) | `python3 examples/scottish_fold/sculpt.py` |
| [Liberty](examples/liberty/README.md) | `python3 examples/liberty/finishes.py` for both editions, plus `python3 examples/liberty/author.py` for the expanded model |
| [GT3 RS](examples/rs992/README.md) (legacy comparison) | `python3 examples/rs992/author.py` |

## Author with .mesh

Run `./mw doctor FILE` to see an overview, targeted close-ups, grouped findings and untested relationships. For delivery, require relevant categories with `--require visibility,clearance`. Build and doctor use full detail only unless additional levels are requested with `--all-lods`. The [inspection guide](docs/doctor.md) covers the persistent agent, filtered queries, saved views and review plans.

Read the [agent guide](docs/AGENT.md) or run `./mw guide` for the grammar, materials, UV mapping, inspection commands and export contract. The [example motor](examples/motor.mesh) includes a [shared material library](examples/materials/factory.mesh), a printed plate, procedural finishes, collision metadata and a rotating shaft.

```python
asset Rotor:
    radius = 12cm
    enamel = material("#326782", 0.36, finish="cast", wear=0.48)
    steel = material("#CBD0D5", 0.28, 0.92, finish="brushed")
    body = cylinder(radius, 34cm).fillet(8mm).material(enamel).uv("wrap", [3,2])
    shaft = cylinder(radius/5, 90mm).attach(body.top).material(steel).spin(45)
    bolts = cylinder(7mm, 6mm, sides=6).material(steel)
        .attach(body.top).radial(count=8, radius=radius-2cm)
    check(body.top, shaft.origin)
```

### Model a product in one source file

Start with `./mw guide --task laptop`. The [MacBook](examples/macbook-compact.mesh) uses a milled deck, 78 individual keys, a hinged lid and patterned speaker grilles. Its [components](examples/components/electronics.mesh) and [finishes](examples/materials/electronics.mesh) are reusable. The [ribbon chair](examples/ribbon-chair.mesh) uses a continuous changing cross-section for the seat and back.

```sh
./mw preview examples/macbook-compact.mesh examples/ribbon-chair.mesh
./mw describe plate
./mw examples --feature hinge
./mw check examples/macbook-compact.mesh --summary --strict
./mw build examples/macbook-compact.mesh --strict --summary
./mw review examples/macbook-compact.mesh --visual
./mw render examples/macbook-compact.mesh --studio product --angle -31 24
```

Open the inspector and press **Play motion** to cycle the lid. Change `opening` in the source to adjust its resting angle. See [assemblies](docs/composition.md), [curves](docs/curves.md), [machined solids](docs/plate.md), [lettering and perforations](docs/graphics.md), [shading and fit](docs/shading.md) and [studio lighting](docs/studio.md). Use the [Python front end](docs/python.md) to generate portable source from data. See [authoring benchmarks](docs/authoring.md) for reproduction steps.

## Review existing builds

Compare eight finishes under the local HDR panoramas with `./mw preview examples/Calibration.mesh`. See [lighting and photo alignment](docs/viewer.md#comparing-finishes), [procedural finishes and wear](docs/finishes.md) and [compressed delivery](docs/export.md).

The viewer runs entirely in the browser. Pass build directories or individual Meshwright GLBs in tab order. Each build directory selects its `model.glb`. Use the printed URL on this computer and share the GLBs for use on another computer.

```sh
./mw view out/Relay132 out/Aster
```

## Freeform surfacing

Try [the curved corner](examples/corner.mesh) first for a fitted lamp. One outline drives the pocket, seal, transmissive lens, projector fit and light signature across a real panel gap. Follow the [two-edit exercise](docs/regions.md), check the [distant bake](docs/bake.md) and reproduce the [acceptance suite](docs/benchmarks.md) with `python3 scripts/review.py`.

[Bonnet](examples/bonnet.mesh) shapes a single panel from 42 landmarks, mirrored ridges and recessed openings with rolled lips. [Alloy](examples/alloy.mesh) blends ten twisting spokes into the hub and outer rim. Both are native authoring examples with [topology tests](tests/benchmarks.rs) at every level of detail.

```sh
./mw build examples/bonnet.mesh
./mw render examples/bonnet.mesh --mode zebra skin
./mw inspect examples/bonnet.mesh --surface skin
./mw build examples/alloy.mesh
./mw render examples/alloy.mesh --mode studio-reflections casting
./mw guide surfacing
```

For fitted hardware, continuous carved surfaces and lettering on curved parts, see the [realism guide](docs/realism.md) or run `./mw guide realism`. The [Stratocaster exercise](docs/Stratocaster-Engineering-Feedback.md) demonstrates these techniques on a full instrument.

The [surfacing guide](docs/surfacing.md) covers boundary-driven panels, curved profiles, bridges, subdivision, local sculpting and remeshing. See [benchmark cameras](docs/benchmarks.md) and [numerical diagnostics](docs/diagnostics.md) for checking a design under moving reflections and comparing joins.

## Run it

Use a recent stable Rust toolchain with Cargo. The included launcher builds the release binary as needed. For compiler commands without the shell launcher, use `cargo run --release --locked --` in place of `./mw`. Use the launcher for `preview`, `view`, `open` and `live`.

```sh
./mw build examples/motor.mesh
./mw pick examples/motor.mesh 380 270
./mw render examples/motor.mesh out/uv.png 33 19 768 uv
./mw render examples/motor.mesh out/nameplate.png 0 0 512 beauty nameplate
./mw build examples/motor.json
./mw build examples/tank.json
./mw inspect examples/tank.json 'body.side(-90,0.68)'
./mw measure examples/motor.json conduit.end collar.top
./mw check examples/motor.json
./mw schema
```

Asset commands accept a .mesh or JSON file. Use `-` for standalone source on stdin. Success writes JSON to stdout. Failure writes JSON with an error to stderr and exits nonzero. The default output is `out/<asset name>/`. Pass a second path to `build` to choose another directory. Existing files of the same names are replaced.

| Output | Use |
| --- | --- |
| model.glb | Full-resolution binary glTF with named nodes, shared radial mesh data, UVs and PBR materials |
| lod1.glb, lod2.glb | Optional with `--all-lods` or `--texture-lod`. Rebuilt at half and quarter segment counts, with a minimum of 12. LOD 2 also removes parts marked detail |
| preview.png | 900 px shaded three-quarter view |
| sheet.png | Three-quarter, front, right, top, rear clay and world normals in reading order |
| report.json | Part bounds, anchor frames, triangle counts, contact groups, checks, warnings and LOD summaries |

## JSON workflow

1. Read `./mw schema` or `asset.schema.json`. Start with the silhouette. Use a revolved profile for round forms and a loft for housings.
2. Connect parts with `on` and name the ports for pipes. Keep repeated features in one radial pattern. Use small negative local Y offsets to seat wide flanges into curved surfaces.
3. Run `check` during iteration. It checks full resolution. Use `inspect` without an anchor for world bounds and contact groups. A group separated from the main body may be floating or fully enclosed. Verify intentional separations visually.
4. Use `measure` for the vector and distance between two anchors. A normal dot product near −1 means the normals oppose each other. Put important distances in `checks` to catch regressions when dimensions change.
5. Run `build` to validate full detail. Review the sheet for awkward proportions, intersections, excessive sharpness and placement. Change the source JSON and rebuild.

## JSON example

The six bolts follow the flange if you change the column height. Changing a flange radius still requires you to choose the bolt circle radius. Try adding a 0.0032 m Y offset to the flange to see the distance diagnostic.

```json
{
  "name": "Pedestal",
  "materials": {
    "paint": {"color":"#197679", "roughness":0.36, "grain":0.16},
    "steel": {"color":"#B4C4CE", "roughness":0.28, "metallic":0.85}
  },
  "parts": [
    {"id":"column", "material":"paint",
     "form":{"revolve":{"profile":[[0.4,0],[0.4,0.07],[0.24,0.16],[0.23,0.7]],"smooth":true}}},
    {"id":"flange", "on":"column.top", "material":"steel",
     "form":{"cylinder":{"radius":0.36,"height":0.065,"bevel":0.008}}},
    {"id":"bolts", "on":"flange.top", "material":"paint",
     "radial":{"count":6,"radius":0.29},
     "form":{"cylinder":{"radius":0.035,"height":0.03,"sides":6}}}
  ],
  "checks": [{"from":"column.top","to":"flange.origin"}]
}
```

## Coordinates and forms

Lengths are metres. The coordinate system is right-handed with +Y up, +Z front. Angles are degrees. Names use ASCII letters, digits, hyphens and underscores. Forward references work. A part has one parent attachment or a world transform. Cycles fail with a diagnostic.

- `on` places the child origin at a named anchor and maps its local +Y to the outward normal. `offset` is measured in the attachment frame. `rotate` applies local intrinsic XYZ rotation. Omit `on` for world placement.
- `origin` is the authored frame. `center`, `top` and `bottom` refer to the local bounding box. A ring's top is on its axis, inside the bore. Use `side(angle,fraction)` for the outermost surface hit along a horizontal ray. Zero degrees faces +X and −90 faces +Z. The height fraction lies strictly between 0 and 1.
- `radial` repeats around the parent frame's Y axis starting at +X plus optional phase. The offset moves the whole circle. Each copy rotates with the pattern. Reference a copy as `bolts[0].top`.
- `checks` assert Euclidean distance between anchors, defaulting to zero with 0.1 mm tolerance. Checks must reference retained parts at every LOD. A triangle budget produces a warning.

| Form | Parameters |
| --- | --- |
| cylinder | Radius and height, optional rounded bevel. Explicit sides give a faceted prism with fixed tessellation |
| ring | Inner and outer radii and height, optional bevel. Works as a washer or open sleeve |
| revolve | Ordered [radius, height] pairs. Heights increase strictly. Only endpoints may touch the axis |
| loft | Increasing [height, width, depth, corner radius] sections. Radius must be positive and smaller than each half-span |
| extrude | Strictly convex [x, z] polygon and positive height. Either winding works. Omit the repeated closing point |
| sweep | Ordered [x, y, z] path, tube radius, and bend radius for corners. Uses transported frames and circular fillets |
| pipe | Named from and to anchors, radius, bend and optional lead. Leave placement fields unset. Both pipe and sweep expose start and end |

Set `smooth` on revolve and loft for shape-preserving cubic interpolation. Bend radius must exceed tube radius and fit between neighbouring corners. Pipe routing handles aligned facing ports, parallel outlets and perpendicular outside corners, with a direct bridge between outward leads for other cases. Inspect the path for interference with nearby geometry.

Materials take a hex sRGB color, roughness and optional metallic, grain and dust in the range 0 to 1. Grain produces embedded tileable base color, normal and packed occlusion, roughness and metallic textures. See the [map reference](docs/AGENT.md#imported-pbr-maps) for PNG inputs. Dust darkens upward-facing surfaces using vertex colors. The preview uses a studio lighting approximation. Engine lighting and texture filtering will differ.

## Implementation and limits

- `spec.rs` and `solve.rs` decode input, resolve dependencies, sample attachment surfaces and enforce checks. The JSON Schema describes the authoring format. The compiler additionally checks geometric constraints.
- `geometry.rs` and `mesh.rs` generate and validate indexed solids. Adjacent bands share vertices, including around the UV seam. `uv.rs` builds texture charts, lightmap UVs and tangent frames. Each edge must have two opposite uses. Zero-area triangles and nonpositive total signed volume fail validation. Thin triangles produce warnings.
- `contact.rs` checks touching or intersecting surfaces across parts with bounding volume trees and triangle separating axes. The axis tolerance is 0.05 mm. Fully nested shells without surface contact count as separate. Coincident or penetrating parts can still count as connected.
- `export.rs` splits render vertices at attribute seams. `render.rs` uses software rasterization, directional shadows and screen-space ambient occlusion.
- Parts stay separate unless explicitly blended. Volumetric operations approximate the surface at a chosen grid spacing. Narrow gaps can close at lower resolutions. G2 base patches and derivative-fitted bridges do not certify Class-A continuity across a finished assembly. Intersection inspection excludes triangles sharing a vertex. The GLBs are visual game assets. Check scale and performance in the target engine.

## Verification

```sh
cargo test --release --locked
cargo clippy --all-targets --locked -- -D warnings
cargo fmt --check
cargo build --release --locked
node --test viewer/web/live.test.mjs
```
