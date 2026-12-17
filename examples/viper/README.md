# Dodge Viper GTS · SR II

This static model follows the supplied front three-quarter photograph, including the dark split-spoke wheels, bright lips, sill extensions, elevated wing and white stripes. The 2002 Final Edition provided additional views and dimensions. The photo alone does not establish a model year or factory trim. The wing supports, badges, cockpit and underside are approximations. The engine bay and operating mechanisms are outside this exterior study.

## Rebuild

The full-detail model has a 175,000-triangle budget. Use a Meshwright build with `silhouette` and `profile_sweep(...,steps=...)` support. The wheel spokes use the section keys and path waypoints directly. Brake-disc drilling and rim rivets use material masks. The hood grid shares stations with the scoop to keep the paint clear of its floor.

From the Meshwright root, keep the relative layout of the extracted examples directory.

```sh
./mw preview examples/Viper.mesh
./mw check examples/Viper.mesh --summary --strict
./mw build examples/Viper.mesh --summary --strict
./mw doctor examples/Viper.mesh --require visibility,clearance
```

The GLB in out/Viper uses metres, positive Y up and positive Z toward the nose. The body spans 4.488 m along Z and reaches 1.194 m above the road. Overall width including mirrors is 2.147 m. The axles sit at Z = 1.424 m and −1.020 m with tracks of 1.520 m and 1.540 m.

For parametric changes, edit design.py. Its station table uses millimetres measured rearward from the front bumper. Running the generator rewrites examples/Viper.mesh. The saved source builds directly with the shared automotive material library. Python, NumPy and SciPy are only needed for regeneration.

```sh
python3 examples/viper/design.py
```

To follow the rear lamp back to its Python controls without writing a model, run

```sh
python3 examples/viper/design.py --explain RBrake2
```

The JSON lists the generator call, sampled functions and downstream transforms. For this part, inspect `oval`, `tail_lamp`, `stern` and `roll_tail`. This is a dynamic trace of calls inside each shape helper. Values calculated beforehand, library internals and native wheel components lie outside that trace.

For clickable source labels in a separate build, register the new path, open the returned viewer link and generate it using

```sh
./mw preview examples/Viper-traced.mesh
python3 examples/viper/design.py --trace examples/Viper-traced.mesh
./mw check examples/Viper-traced.mesh --summary --strict
./mw explain examples/Viper-traced.mesh RBrake2
```

The generator adds `.source("viper/design.py:…")` to Python-generated parts and writes `examples/Viper-traced.trace.json` keyed by part. Both modes leave `examples/Viper.mesh` untouched. Use `--trace -` for source on standard output without a sidecar.

The [Blender bridge](../../docs/blender.md) creates an editable Cycles scene from the existing model without installing `bpy` in the generator environment.

```sh
./mw blender examples/Viper.mesh --render --studio automotive --angle 35 13 --width 1600 --height 960 --gpu
```

Rebuild after editing. To reproduce the studio views use a Python environment with Blender's bpy module. The optional gpu argument selects Metal where available. Lighting, cameras and the seamless background belong to the stills.

```sh
python3 examples/viper/studio.py front 2400 48 gpu
python3 examples/viper/studio.py rear 1920 36 gpu
```

The sibling review file checks visibility through selected sightlines, tyre and wing clearance, mirror separation, and physical contacts at the shafts, wing and running boards. The model also checks wheel spacing and reports the fit of each side window. These checks cover named relationships only. They do not measure photographic fidelity or guarantee a watertight printable solid.

## References

- [GTS specifications and dimensions](https://www.ultimatecarpage.com/spec/115/Dodge-Viper-GTS.html)
- [Final Edition specifications and colours](https://www.supercars.net/blog/2002-dodge-viper-gts-final-edition/)
- [ACR wheel and trim reference](https://bringatrailer.com/listing/2002-dodge-viper-27/)
- [Side profile and fuel cap](https://www.dreamcarsellers.com/2002-dodge-viper-gts-final-edition-c-293.htm)
- [Rear lighting and bumper](https://www.mecum.com/lots/FL0116-235229/2002-dodge-viper-gts-final-edition/)
- [Quarter and flank views](https://collectingcars.com/for-sale/2002-dodge-viper-gts)
- [Plan and elevations used for visual proportions](https://getoutlines.com/blueprints/8580/2003-dodge-viper-gts-coupe-blueprints)

All geometry was generated for this model. Reference photographs are not embedded.
