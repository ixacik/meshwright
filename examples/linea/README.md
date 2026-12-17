# Linea Bar

A full-scale exterior study of a two-group Linea Classic AV pulling a double espresso. The shell spans 692 mm including its side skins. The machine, electrical grinder, cups, coffee, pitcher, dosing cup, tamper and mat are native Meshwright parts in [LineaBar.mesh](../LineaBar.mesh) and the five sibling includes. The streams, droplets and beans are posed geometry. The boilers, wiring and burr internals are outside this exterior study. The controls and identification plate are illustrative.

## Reference notes

- [Coffee Machine Warehouse](https://coffeemachinewarehouse.com.au/products/la-marzocco-linea-2-group-stainless-steel) provided the main used-machine views. The close three-quarter photograph guided the stepped groups, sight glass, valve collars, tray and connected lettering. The side view shows the difference in depth between the upper and lower housings.
- [Second Brew Malaysia](https://www.secondbrewmalaysia.com/product-page/la-marzocco-linea-classic-2-group) and [The Coffee Lab](https://thecoffeelab.ae/products/copy-of-la-marzocco-linea-classic-2-group) provided additional views of the rail, panel layout and grille. The [manufacturer's Classic S brochure](https://www.lamarzocco.com/it/wp-content/uploads/2025/05/product_brochure_linea_classic_s_eng.pdf) served as a width cross-check only. This study combines uncalibrated views of different machines.
- [Mazzer Mini Electronic A](https://prima-coffee.com/equipment/mazzer/mini-e) informed the grinder silhouette, dosing funnel, hopper, adjustment ring and fork. The service pieces and café setting are original staging choices.

## Rebuild

Run from the checkout root. The first bridge export creates the clean studio file. For subsequent exports replace the output directory option with `--update out/LineaBar/bridge/LineaBar.blend`.

```sh
./mw build examples/LineaBar.mesh --strict --summary
./mw review examples/LineaBar.mesh --strict
./mw blender examples/LineaBar.mesh --out out/LineaBar/bridge --gpu
blender -b out/LineaBar/bridge/LineaBar.blend --python-exit-code 1 --python examples/linea/photo.py -- bar 2700 96
blender -b out/LineaBar/bridge/LineaBar.blend --python-exit-code 1 --python examples/linea/photo.py -- pull 2100 96
blender -b out/LineaBar/bridge/LineaBar.blend --python-exit-code 1 --python examples/linea/photo.py -- service 1800 72
```

The photo script uses the bridge's material IDs. It adds the wood counter, tile backdrop, window lighting, Blender interior environment, camera and Cycles surface variations. The bar view saves a separate packed Cafe.blend at widths of 1500 pixels and above. Rerunning the photo commands replaces their respective outputs. The interactive GLB keeps the equipment isolated for inspection.

The [review plan](../LineaBar.review.json) tests three sightlines, contacts including both stream endpoints, and clearances at the cups, steam tips and grinder. The five disconnected assemblies are intentional. The long cylindrical rails and wire grate produce thin triangles. The tests do not establish hydraulic behaviour or dimensional fidelity to a specific serial number.
