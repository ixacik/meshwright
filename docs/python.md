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

The example writes one source file, three GLBs, a report and inspection images. For longer sessions, run `cargo build --release --locked` once and set `export MESHWRIGHT_CLI="$PWD/target/release/meshwright"` to bypass the launcher's Cargo startup overhead. The default executable is the checkout's `mw` launcher. An explicit `Asset("Panel", cli="/path/to/meshwright")` overrides both.

## Authoring

- Supply a unique name first and the usual [Meshwright arguments](AGENT.md) after it. Use metres or multiply by `mm` or `cm`. Rotations use degrees. Lists and tuples both compile to arrays.
- `asset.let("radius", 5*mm)` declares a reusable constant and returns its reference. `expr("arc", [0,0], radius, 0, 180)` constructs a native [curve expression](curves.md). For Python-side arithmetic, calculate dimensions before passing them to the builder.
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
| `panel.build()` | Build summary, including LOD counts. Default destination is `out/NAME` |

Compiler errors raise `meshwright.MeshError`. Its `report` attribute contains the structured CLI diagnostic. The bridge invokes the compiler with an argument list. Python is optional and is never evaluated by a `.mesh` file.

Run the package tests with `python3 -B scripts/test_python.py`.
