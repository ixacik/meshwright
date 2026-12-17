# Generate a Meshwright asset in Python

Use Python for data-driven dimensions or layouts. The included package writes editable `.mesh` source and invokes the Rust CLI for validation, rendering and export. It uses Python 3.9 or later and the standard library. The compiler runs in a separate process. No Python interpreter is needed to compile the saved model.

From the checkout, make the package visible and register a live preview before writing your model.

```sh
export PYTHONPATH="$PWD/python${PYTHONPATH:+:$PYTHONPATH}"
./mw preview examples/panel.mesh
```

Open the returned viewer link. Run the following Python in that shell with the checkout as your working directory.

```python
from meshwright import Asset, expr, mm

panel = Asset("Panel", segments=32)
alloy = panel.material("alloy", "#AEAEAE", 0.32, 0.7)
outline = expr("rounded_rect", 60*mm, 20*mm, 4*mm)
body = panel.plate("body", outline, 2*mm).material(alloy)

for i, label in enumerate(["A", "B", "C"]):
    ink = panel.material(f"ink{i}", "#222325", 0.51,
                         size=[12*mm, 12*mm], resolution=256)
    ink.mask("letter", text=label, font_size=4*mm, color="#F6F6F6")
    cap = panel.box(f"cap{i}", 12*mm, 1.5*mm, 12*mm, 0.35*mm)
    cap.attach(body.top).offset(x=(i-1)*15*mm).material(ink).uv("fit")

panel.constraint(body.bottom, body.top, distance=2*mm)
panel.save("examples/panel.mesh")
print(panel.check()["triangles"])
panel.build("out/Panel")
panel.render("out/Panel/keys.png", azimuth=20, elevation=60, width=900)
```

The example writes one source file, one full-detail GLB, a report and inspection images. For longer sessions, run `cargo build --release --locked` once and set `export MESHWRIGHT_CLI="$PWD/target/release/meshwright"` to bypass the launcher's Cargo startup overhead. The default executable is the checkout's `mw` launcher. An explicit `Asset("Panel", cli="/path/to/meshwright")` overrides both.

## Authoring

- Supply a unique name first and the usual [Meshwright arguments](AGENT.md) after it. Use metres or multiply by `mm` or `cm`. Rotations use degrees. Lists and tuples both compile to arrays.
- `asset.let("radius", 5*mm)` declares a reusable constant and returns its reference. `expr("arc", [0,0], radius, 0, 180)` constructs a native [curve expression](curves.md). Use ordinary arithmetic on references to keep expressions in the generated file.
- Reference anchors with `body.top`, `body.side(-90,0.5)`, `pins[2].top` for radial instances, or `body.anchor("left")`. Modifiers mutate the current declaration and return the same handle. The compiler validates modifier names and operands.
- Use `asset.include("materials/factory.mesh")` and `asset.part("hex_head","bolt",4*mm,3*mm)` for a component supplied by a library. Include and texture paths resolve relative to the saved source file. Each include is read by the Rust compiler.
- `asset.source()` returns the complete text. `asset.save(path)` atomically replaces a file in an existing directory. Modify Python and save again to update the live viewer. The Python side never reads edits back into its declaration objects.

## Running checks

Before the first save, commands use standard input and resolve textures from the working directory. Save first if the model uses includes. After saving, the commands use the saved path and report an error if the model or file changed. Reconcile any independent edits before saving again.

| Call | Result |
| --- | --- |
| `panel.check(lod=0)` | Instance count, warnings, triangle count and declared checks |
| `panel.inspect(body.top)` | World position and normal of an anchor |
| `panel.inspect()` | Full inspection report |
| `panel.render("out/Panel/cap.png", part="cap1", mode="albedo", lod=1)` | One isolated part in the selected pass |
| `panel.render("out/Panel/camera.png", view="camera.json")` | Saved camera view |
| `panel.check(strict=True)` | Grouped warnings and failed fits, raising MeshError on a missed fit |
| `panel.audit(lod=2)` | Detailed clearance measurements and shading advisories |
| `panel.review("out/detail")` | 12 images in one sheet and reusable camera files |
| `panel.studio("out/photo.png", preset="softbox", samples=24, angle=(-31,24))` | CPU studio render. Create the parent folder first. |
| `panel.build(summary=True, strict=True, texture_lod=True)` | Check all LODs and downsample distant maps |
| `panel.build()` | Build at full detail. Use `all_lods=True` to include coarse levels. Default destination is `out/NAME` |

Compiler errors raise `meshwright.MeshError`. Its `report` attribute contains the structured CLI diagnostic. The bridge invokes the compiler with an argument list. Python is optional and is never evaluated by a `.mesh` file.

Run the package tests with `python3 -B scripts/test_python.py`.

## Keep a procedural surface small

Use `@asset.function` for arithmetic that runs at every sample and `@asset.component` for repeated assemblies. The Python functions run once on symbolic arguments. Meshwright stores the formula, evaluates it in Rust and records the native declarations for inspection. Changing the grid density costs a change to two numbers in the source.

Register `./mw preview examples/panel-study.mesh` and open the returned URL before saving this separate study.

```python
from meshwright import Asset, mm

study = Asset("PanelStudy", capture_source=True)
paint = study.material("paint", "#D89F22", 0.22, clearcoat=0.8)
depth = study.let("crown", 8*mm)

@study.function
def skin(u, v):
    return [(2*u-1)*180*mm, 4*depth*u*(1-u), -500*mm*v]

panel = study.patch("skin_panel", skin.grid(12, 18), [0, -2*mm, 0]).material(paint)

@study.component
def stud(local, r):
    shank = local.cylinder("shank", r, 8*mm).material(paint)
    local.cylinder("head", 2*r, 2*mm).attach(shank.top).material(paint)

stud("bolt", 2*mm).offset(y=depth, z=-250*mm)
study.save("examples/panel-study.mesh")
with study.session() as q:
    print(q.understand(panel)["anchors"])
    print(q.neighbors(panel, limit=2)["neighbors"])
    print(q.influence(panel, [{"name": "crown", "step": mm}], anchor="top"))
```

- `capture_source=True` emits `.source("generator.py:line")` for each primitive, including those declared inside a component. The source path comes from the Python frame and can be absolute. Keep the default off when publishing a portable file, or set a project-relative `.source("design.py:53")` manually.
- Functions accept simple named parameters without defaults. Use normal arithmetic, indexing and `abs()` on symbolic values. Use `expr("sin", angle)` for a native function. Python control flow, `math.sin` and NumPy require concrete Python values. Use them for precomputation outside a traced function.
- `skin.grid(nu,nv,...)` samples the unit square. `skin.fair_grid(2,2,0.1*mm,3,...)` refines it by chord error and turn angle. Pass the same extra arguments after each sampler's controls. For curves use `curve.sample(start,end,steps,...,closed=True)` to omit the duplicate endpoint or `curve.fair_sample(seed,tolerance,turn,...)` for [adaptive sampling](adaptive.md). Use `asset.parametric("shell", fn, 24, 8, args=[...])` for closed [parametric lofts](curves.md).
- Local names inside `@study.component` expand beneath each instance. Query `"bolt_head"` or `q.inspect(group="bolt")` in the example. Native modifiers such as `.rigid(tolerance=0.1*mm,landmarks=points)`, `.pane(...)` and `.polish(...)` use the same arguments as in the language.

## Keep one compiler session open

`Session` opens the [JSONL agent](agent.schema.json) on an existing source file. Each call checks the current revision. A failed reload raises `MeshError` and leaves the previous scene available. A query returning a failed measurement retains the report's `ok` value. Use the context manager to close the process.

```python
from meshwright import Session

with Session("examples/motor.mesh") as q:
    print(q.initial["instances"])
    body, shaft = q.batch({"op": "inspect", "part": "body"},
                          {"op": "explain", "part": "shaft"})
    print(body["parts"][0]["source"], shaft["anchors"]["top"])
    print(q.space("shaft", anchor="top", distance=0.2)["rays"])
    # Save the next change before this call.
    print(q.reload(compact=False)["changed"])
```

| Call | What it returns |
| --- | --- |
| `q.inspect(panel, geometry=True)` | One part with geometry. Handles such as `panel` encode to their compiler IDs. |
| `q.understand(group="bolt")` | A scoped overview. Pass a part instead for its local frame, anchors, references and neighbors. |
| `q.explain(panel)` | Source, design and references for a selected part |
| `q.neighbors(panel, limit=4)` | Ranked nearby parts. Use a clearance review to test the fit. |
| `q.space(panel, axis=[0,1,0], distance=0.1)` | An explicit world-space ray over 100 mm. Omit the axis for local directions. |
| `q.influence(panel, controls, anchor="top", protect=["bolt_head"])` | Measured anchor and pixel response to each control perturbation |
| `q.compare(panel, axis="v", station=0.4)` | Compare sections with the previous reload. Omit the axis for a solid. |
| `q.solve(plan)` | A bounded, read-only [edit proposal](solve.schema.json). Goal distances use mm and angles use degrees. Controls use the units written on the source declarations. |
| `q.render(["hero"], "out/study", width=512)` and `q.pick(x,y,view="hero",width=512)` | Matched render and pick at the same revision |
| `q.critique("out/critique", limit=3)` | Ranked review findings with optional closeups |
| `q.review("out/detail", plan="study.review.json")` and `q.feedback()` | Review results and compact feedback |
| `q.reload()` | New revision, changed and reused counts. Use `compact=False` for the IDs. |

Use `q.request("op", **fields)` for the full agent vocabulary. A session reads the last saved file only when opening or reloading. Call `asset.save(path)` first to publish in-memory edits.

Use `q.render(["hero"], "out/study", mode="normals", width=512)` for the surface normals. For a numerical edit, inspect the proposal before applying it. The following changes the study's named control in memory, then explicitly publishes that change.

```python
with study.session() as q:
    proposal = q.solve({
        "controls": [{"name": "crown", "min": 4*mm, "max": 12*mm}],
        "goals": [{"from": panel.bottom, "to": panel.top, "measure": "distance",
                   "target": 11, "tolerance": 0.1}],
    })
    if proposal["ok"]:
        study.update(**{edit["name"]: edit["value"] for edit in proposal["controls"]})
        study.save("examples/panel-study.mesh")
        print(q.reload(compact=False)["changed"])
```

`study.update(crown=9*mm)` works for any top-level named value declared with `let` or supplied to the asset constructor. Keep the chosen value in the Python generator if the next run should reproduce it. Check nearby attachments after a solve. The stud in this example follows the crown because both use the same named dimension. A goal on panel depth alone does not constrain the fastener gap.

## Export to Blender

`panel.blender("out/Panel/scene", render=True, samples=32, width=900)` on a saved `Asset` writes an editable Blender scene and a Cycles PNG. See [Blender and Cycles](blender.md) for material preservation, camera controls and live updates.
