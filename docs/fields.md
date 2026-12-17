# Surface populations and hanging cables

For direct .mesh authoring see [scatter and scatter_box](construction.md#stable-populations) and [catenary, frames and sprout](construction.md#paths-frames-and-growth). [FieldStudio.mesh](../examples/FieldStudio.mesh) combines them with a planted scene. These native operators use sampled geometry and indexed randomness. The Python helper below uses callable surfaces and a different random sequence.

The [Python authoring package](python.md) can sample procedural fields, keep surface attachments in the generated source and generate paths at a specified hanging length. Set `PYTHONPATH="$PWD/python"` from the checkout. The following example compiles in memory.

```python
from meshwright import Asset, mm
from meshwright.fields import scatter, catenary

def skin(u, v):
    return [u * 120*mm, u * v * 10*mm, -v * 120*mm]

asset = Asset("Study")
paint = asset.material("paint", "#41868C", .33)
metal = asset.material("metal", "#A78055", .25, .89)
native = asset.function(skin)
panel = asset.patch("panel", native.grid(8, 8), [0, -2*mm, 0]).material(paint)

def density(site):
    if not (.05 < site.u < .95 and .05 < site.v < .95):
        return 0
    return site.normal[1] ** 2 * site.v

sites = scatter(skin, 40, 4*mm, seed=18, mask=density,
                scale=(.65, 1.35), area_grid=16)
for i, site in enumerate(sites):
    peg = asset.cylinder(f"peg{i}", 3*mm * site.scale, 8*mm)
    site.attach(peg, panel).material(metal)

path = catenary((0, .1, 0), (.2, .12, 0), .22)
asset.sweep("lead", path, mm, bend=2*mm).material(metal)
print(asset.check(summary=True, strict=True))
```

This study leaves the cable separate from the panel, so the compiler can report W403 for two disconnected groups.

## Place a population

`scatter(surface, count, radius, *, seed=0, mask=None, scale=(1,1), attempts=None, area_grid=0)` returns a list of immutable sites. Each has `u`, `v`, `position`, `normal` and `scale`. Positions use metres. A site has a spherical exclusion radius of `radius * site.scale`. Pairwise separation is measured in XYZ, so folds and seams still respect the spacing. The check covers the site centers. Inspect actual geometry for overhangs, collisions and edge clearance.

- Give a callable over the unit square that returns three numerical coordinates. The normal follows the cross product of the U and V derivatives, estimated by finite differences. Singular samples are skipped. The example uses ordinary arithmetic so the same function can also generate a native patch.
- Candidates use uniform UV coordinates by default. To compensate for stretching, choose an `area_grid` from 1 to 256. The sampler weights each cell by its estimated physical area at its midpoint. Increase resolution to resolve sharp changes. This is an approximation.
- A mask accepts a site and returns a probability from 0 to 1. Booleans make a hard selection. `scale` is a positive uniform range. With a fixed integer seed, deterministic inputs yield a stable sequence. Increasing the requested count preserves the previous prefix.
- The budget defaults to 40 proposals per requested site. Crowded, masked or singular regions can produce fewer sites than requested. Check `len(sites)` when the count matters.
- `site.attach(part, host)` emits a native `.attach(host.surface(u,v))`. The host must expose matching UV surface anchors. The compiled host controls placement and orientation, including after edits. Re-run the generator to recheck population spacing, masks and density after changing the underlying function.

## Route a suspended line

`catenary(start, end, length, *, segments=32, up=(0,1,0))` models a uniform, perfectly flexible inextensible line under constant gravity in the negative up direction. It solves the slack from the endpoint separation and requested arc length. The result is a list of XYZ points in metres, including both endpoints. A taut line is straight. For slack lines the anchors need some horizontal separation. Coincident anchors and lengths shorter than the chord are errors.

Use 2 to 65536 segments. The samples are equally spaced along the analytic arc. Straight chords and the compiler's corner rounding shorten it slightly. Inspect the sweep bend radius, nearby obstacles and clearances separately. Endpoint coordinates are evaluated in Python, so regenerate the source when moving the anchors.

Run `python3 -B scripts/test_fields.py` to check spacing, area weighting, masks, arc geometry and native compilation.
