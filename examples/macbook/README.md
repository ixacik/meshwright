# MacBook Pro 16-inch (2021)

This Meshwright asset depicts the M1 Pro exterior in Space Gray. The US keyboard has 78 individual keycaps. The lid is fixed at 105 degrees. The hinge, connector interiors and engraving are visual approximations. The grilles use normal, color and occlusion maps. The display has an original 3456 × 2234 emissive wallpaper. There are no internal electronics.

Apple's [specification and port views](https://support.apple.com/en-us/111901) provide the 355.7 × 248.1 mm footprint, display specifications and port layout. Smaller features are estimated. Dimensions in the authoring script are in millimetres. The GLB uses metres and Y up.

## Editable version

The companion [macbook-compact.mesh](../macbook-compact.mesh) is authored directly in Meshwright and uses the same display, key and underside PNGs. The speaker field is procedural. Adjust `opening` to change the lid angle. The animated hinge approximates the travel between closed and the chosen open pose. The original Python generator only writes the fixed version.

## Build in a Meshwright checkout

Preserve the examples directory structure. The supplied .mesh and PNG maps are ready to build on any system with Meshwright.

```sh
./mw preview examples/macbook-pro-16-m1-pro.mesh
./mw check examples/macbook-pro-16-m1-pro.mesh
./mw build examples/macbook-pro-16-m1-pro.mesh
```

The build produces out/MacBookPro16/model.glb, two reduced meshes, a report and inspection images. The simplified meshes retain the original texture resolution. The compiler flags high aspect ratios on the thin bevels and narrow strips.

## Regenerate on macOS

Run the following only to replace the supplied source and maps after changing the generating scripts. The generator uses Python 3, Pillow, NumPy, fontTools and the system SFNS.ttf for lettering and the lid mark.

```sh
python3 examples/macbook/maps.py
python3 examples/macbook/author.py
```

The screen is the display part with the retina material. To change the wallpaper, replace radiance.png with a PNG of the same size and build again. Keep the top central region clear for the camera.
