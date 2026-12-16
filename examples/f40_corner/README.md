# F40 front quarter

This study isolates the front-left wheel opening, bumper and half of the clamshell. It leaves the [original F40](../f40/README.md) unchanged. Edit [FrontQuarter.mesh](FrontQuarter.mesh) directly. No generator is needed.

From the Meshwright checkout, start a live review and open the loopback link it prints.

```sh
./mw live examples/f40_corner/FrontQuarter.mesh
```

## What moves together

| Control | Trial change | Inspect |
| --- | --- | --- |
| `fender` | 948 to 968 mm | The crown rail, arch, return, lining and backing move outward. The wheel stays put. |
| `arch_radius` | 350 to 365 mm | The horizontal half-opening grows. Both lower splash guards follow their respective jambs. |
| `lamp_tip` | 0.705 to 0.741 | The normalized outline expands, carrying the rim, seal, cover and rigid lamp mounts with it. |
| `crown` | 627 to 607 mm | The centre of the transverse shoulder section drops while the wheel arch remains fixed. |

The outboard shelf is formed by `.shoulder(break_line,rise,bend_width,round=0.32)` before any apertures are cut. Move the UV knots of `break_line` to steer the fold. The height sequence peaks at `shelf_rise = 54mm` near the brow and falls to zero at both ends. Change `bend_width = 58mm` to spread the transition over a wider or narrower strip of the surface. The pop-up lid, lamp and adjoining flank follow the shaped skin.

The bonnet uses four longitudinal curves and seven transverse sections. Each intersection has one named control. G2 describes interpolation inside this network. The last 90 mm of each transverse section turn toward the flank. The flank continues that bend over a 36 mm strip, with a measured G2 join at the bonnet. Inspect it with `./mw inspect examples/f40_corner/FrontQuarter.mesh --seam flank.rear bonnet.right`. Outer positions, shading normals, tangents and cross-section bends are checked at the final samples. The panels remain individually closed shells. The header uses both named boundaries with positional checks, so it can still have a crease.

- [nose.mesh](nose.mesh) defines the cheek, intake pockets, front apron, belt backing and splash guards.
- [optics.mesh](optics.mesh) fits separate reflector carriers and lenses behind the curved cover. The far LOD bakes the inserts into the lamp floor. The duct ramp and vent blades are mounted to their recesses.
- [wheel.mesh](wheel.mesh) builds the five-spoke casting, bead and tread ribs, split caliper, pads, brake disc and internal vanes. The spokes have a constant 26 mm depth and 4 mm edge rounds. Their width tapers and flares into the fastening flange. The spoke faces, hub shoulder and flange share one plane at 205 mm from the barrel datum. A zero-radius union fuses the casting while keeping that plane flat. The [automotive library](../materials/automotive.mesh) supplies the finishes. The sidewall lettering and light graphics reuse the original study's PNGs.

## Reproduce the checks

```sh
d=examples/f40_corner
m="$d/FrontQuarter.mesh"
./mw check "$m"
./mw build "$m"
./mw review "$m"
./mw pick "$m" 64 64 --view "$d/arch.json"
./mw render "$m" out/FrontQuarter/studio.png --view "$d/studio.json"
./mw render "$m" out/FrontQuarter/under.png --view "$d/under.json"
./mw render "$m" out/FrontQuarter/clay.png --view "$d/studio.json" clay
./mw render "$m" out/FrontQuarter/strips.png --view "$d/studio.json" studio-reflections:45
python3 "$d/verify.py"
```

The centre pixel of [arch.json](arch.json) reproduces the [original leak ray](../../docs/F40-Engineering-Feedback.md) from (1200, 540, 1500) mm along −X. Here the ray reaches the felt backing, `arch_back`. The liner joins the red return along its actual sampled edge. At the axle and 275 mm ahead of it, the section checks measure vertical overlap of the two shells. A negative signed gap means their vertical ranges overlap. The separate seam checks test the shared edges directly.

[verify.py](verify.py) works in temporary copies. It builds the baseline, each of the first three edits separately and all three together. It checks all three LODs, including compiler warnings, lid gap and backing, lamp fit, far bake, selected seams and six exterior views from [FrontQuarter.review.json](FrontQuarter.review.json). It also checks that the derived parts actually move and the tyre stays fixed. The static tyre constraint pads a 314 mm radius, 245 mm wide cylinder by 10 mm. It checks the generated return, liner and backing at rest. Steering lock and suspension travel are outside this test.

## Reference and limits

The front axle is centred at Z = 1225 mm. The wheel centre is X = 797 mm and Y = 314 mm. These dimensions use the [road car's 2450 mm wheelbase, 1594 mm front track and 245/40 ZR17 front tyre](https://automotivemasterpieces.com/cars/au-17040/technical-specifications). The [European road car gallery](https://rmsothebys.com/auctions/mo25/lots/r0017-1990-ferrari-f40/) is a visual reference for comparison.

[match.json](match.json) contains synthetic projections of the compiled bonnet. Two views guide fitting. The oblique camera stays out of the optimization and measures the result independently. Four cross-sections at V = 0.32, 0.38, 0.43 and 0.50 sample both sides of U = 0.38. The two forward traces stop before the pop-up lamp opening. A longitudinal crest trace also checks the outer shoulder.

Run `python3 examples/f40_corner/calibrate.py` to compare against the stored measurements and test recovery from a deliberate 20 mm depression of the crown in a temporary copy. The test requires the initial mismatch to exceed the target, the crown to recover within 0.1 mm, the fender to stay fixed and all three views to pass. After an intentional change to the nominal design, `python3 examples/f40_corner/calibrate.py --write` projects the new reference pixels with Meshwright's own camera and validates the edit before replacing the synthetic plan. Keep photo annotations in a separate plan. Follow the [shape fitting guide](../../docs/matching.md) to trace photographs. Photographic agreement remains unmeasured.

The centre plane and aft cut deliberately expose the study boundaries. The body sections, duct interiors, optical layout, wheel casting and caliper contours are approximations. The slotted tread and vent details use procedural surfaces and authored relief. There is no scanned bodywork, functioning suspension, full radiator pack or complete chassis. The exterior checks cover specified rays and seams. Other open or unpaired boundaries remain visible in the review report.
