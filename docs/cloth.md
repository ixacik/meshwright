# Settle a sheet over a height field

Start with [settle and sheet](construction.md#posing-and-settling) for a .mesh panel with pins, stitches, pressure, contact friction and planar, spherical or signed-distance supports. See the daybed in [FieldStudio.mesh](../examples/FieldStudio.mesh). The Python helper below also accepts a callable height field.

Use this offline Python builder for a blanket on a low cushion, a tarp over a shallow mound or a sheet between pins. It computes a single resting candidate in metres. The frozen result compiles as an ordinary [indexed solid](organic.md#arbitrary-closed-triangle-cages) with a lower skin and closed rim.

```python
from meshwright import Asset
from meshwright.cloth import drape

def cushion(x, z):
    return max(0, .1 - .8 * (x*x + z*z))

sheet = drape(.8, .6, cells=(16, 12), thickness=.003,
              floor=cushion, pins={(0, 0): .07}, steps=120)
print(sheet.max_strain, sheet.last_motion, sheet.contacts, sheet.sampled_penetration)
model = Asset("Cover")
sheet.add(model, "cover").material(model.material("linen", "#E0D5BD", .8))
print(model.check(strict=True))
```

The floor can be a constant or a deterministic function of X and Z that returns world height in metres. Supply the free surface of the support, including any desired gap. The function itself creates no solid. Add matching support geometry separately if needed. Use `sheet.form()` as the `form` property of a JSON part instead of calling `sheet.add`. Regenerate after moving the support or pins.

## Controls

- `center=(0,.2,0)` locates the initial lower face. Pins map integer grid positions to fixed lower-face Y coordinates. Grid indices run from zero to the cell count inclusive along X then Z. The origin of the grid is its minimum X, minimum Z corner. Pins below the support fail.
- The solver integrates gravity with damped Verlet steps. Each iteration projects edge lengths, shear diagonals, longer bending links and one-sided floor contact. The default `dt` is 1/60 s and `gravity` is 9.81 m/s². Use 0–1 weights for `stretch`, `bend` and `damping`. Higher stretch weights resist edge extension more strongly. These are position correction factors, sensitive to resolution and iteration count.
- Use up to 96 cells per axis, 1,000 steps and 32 iterations per step. The product of cell count, steps and iterations is limited to two million. Thickness is measured vertically, from one micron to the shorter cell span.

## Read the evidence

`max_strain` is the maximum absolute relative length error on active links. `last_motion` is the largest final-step displacement in metres. Increase steps or damping for large residual motion. `contacts` counts lower vertices touching the floor. `sampled_penetration` is the worst floor intrusion in metres sampled at lower triangle centroids and edge midpoints. Refine the grid or add clearance where a curved support enters a triangle.

This approximation keeps horizontal motion within 20% of each cell span to preserve a single-valued sheet. It cannot form overhangs, rolled hems or self-contact folds. It has no friction, shell elasticity, arbitrary mesh collision or convergence guarantee. Floor samples may miss narrow obstacles. Inspect the result in section before relying on its fit.

Run `cargo build --locked` and `python3 -B scripts/test_cloth.py` from the checkout to exercise both native input formats.
