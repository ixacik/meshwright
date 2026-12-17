# Meshwright in one screen

Before creating or editing a model run `./mw preview examples/Part.mesh` and immediately share its full viewer link. Keep editing the same file. Indent with spaces, use double quotes and give each part a material. +Y is up, +Z is front. Lengths default to metres, angles to degrees. Solids start at the centre of their base.

```python
asset Part:
    alloy = material("#9D9DA2",0.39,0.68)
    dark = material("#25252B",0.5)
    slot = [12mm,4mm,2mm]
    panel = plate([96mm,50mm,5mm],3mm,[[[0,0],slot,0,0.25mm]],bevel=0.25mm)
        .material(alloy).shading("machined")
    component post(h):
        shaft = cylinder(2mm,h).material(dark)
        cap = cylinder(3mm,1mm,0.2mm).material(alloy).attach(shaft.top)
    posts = post(8mm).attach(panel.top).offset(-38mm,0,-15mm)
        .grid(4,2,step=[25mm,0,30mm])
```

- For compact organic geometry try a multiline `fn` and `parametric` in [Liberty](../examples/liberty-compact.mesh). Run `./mw guide curves`. Use `./mw check FILE --agent --since-last` for short edit reports and `./mw guide feedback` for automated close-ups.
- Use `fn` for scalar and outline expressions, `component` for shapes and local assemblies. Use `for i in range(6):`, `mirror(x):`, `.array`, `.grid` or `.radial` for repeated parts.
- `./mw describe loft` gives syntax. `./mw examples --feature plate` finds actual files. `./mw guide TOPIC` opens composition, curves, plate, shading, graphics, patch, masks, studio, viewer or other chapters.
- Run `./mw check FILE --summary` after edits, then `./mw build FILE --summary` for full detail. Add `--strict` to fail on a missed fit. Only when requested or needed by the target, add `--all-lods` for all levels or `--texture-lod` to also shrink coarse textures. Inspect out/NAME/sheet.png and report.json. `./mw pick FILE X Y` identifies the source at a preview pixel. Share the same review link after the build.
