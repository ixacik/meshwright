# Scottish Fold

Open `examples/ScottishFold.mesh` in Meshwright for the textured model. The Blender scene adds editable hair curves, softbox lighting and three cameras. The seated pose is static.

## Rebuild

Run from the checkout root with Python 3.12, NumPy, scikit-image, Pillow and Blender 5.3. Only the last command needs Blender.

```sh
./mw preview examples/ScottishFold.mesh
python3 examples/scottish_fold/sculpt.py
./mw check examples/ScottishFold.mesh --summary --strict
./mw build examples/ScottishFold.mesh --summary --strict
./mw review examples/ScottishFold.mesh --strict
blender -b --factory-startup -P examples/scottish_fold/portrait.py -- full
```

The last command writes the packed scene and three pictures to `out/ScottishFold/`. Use `-- study` for two quick renders. Keep the four PNG maps beside the scripts when moving the source.

## Sculpting a continuous surface

Edit `sculpt.py` and `coat.py`. Each anatomical region contributes a scalar field with negative values inside. The `join` function blends two fields over a specified width in millimetres. Use a broader transition at the nape and sacrum and a narrow transition at folds. Transform fields into one coordinate system before extracting the zero surface once in `skin()`. The sampling planes are closer together around the eyes and muzzle.

The ear folds, lids, head, body, legs, paws and tail share one closed indexed surface. Keep clearance between the free length of the tail and the hip to avoid an unintended second attachment. The compiler checks connectivity and winding. The generator checks the Euler characteristic and the review plan checks self-intersections. The eyes, nose, nostril interiors and whiskers have separate materials and geometry.

`coat.radius` controls the opening between the lids. It also drives coat shading and hair length near the eye. The round corneas extend under the lids. The visibility checks guard against exposing the entire iris or covering the pupil.

The GLB stores extra vertices along UV seams. The Blender script welds coincident positions on the skin while retaining per-corner texture coordinates. It checks manifold edges before grooming.
