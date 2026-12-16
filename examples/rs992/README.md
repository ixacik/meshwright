# Porsche 911 GT3 RS • 992

Static exterior study in white with carmine wheels and graphics. The dark opaque glass hides the empty cabin. The undertray is simplified. The exterior panels, lamps, inlets, graphics and wheel profiles were reconstructed from photographs and involve visual estimates. The measured overall length is 4572 mm, height 1322 mm and mirror span 2027 mm. The wheelbase is 2457 mm and the front and rear tracks are 1630 and 1582 mm.

## Native model

Use `../gt3rs-native.mesh` as the editable entry. Its twelve section files in this folder are native Meshwright source. The root defines `shoulder_width` and `lamp_station` in millimetres and `blade_count` as a count. Keep the material PNGs in place. The original Python generator is only used to rebuild the legacy comparison asset.

```sh
./mw preview examples/gt3rs-native.mesh examples/gt3rs.mesh
./mw team examples/gt3rs-native.mesh
./mw team examples/gt3rs-native.mesh aero
./mw check examples/gt3rs-native.mesh --strict --summary
./mw build examples/gt3rs-native.mesh --strict --summary --texture-lod
./mw render examples/gt3rs-native.mesh out/GT3RSNative/quarter.png --view examples/rs992/Quarter.json
```

The six owners and their attachment frames are recorded in `../gt3rs-native.team.json`. The review file gates glass contours, seam normals, guide mounts, wheel aero, the wing slot and selected penetrations across all LODs. See [parallel authoring](../../docs/team.md), [adaptive sampling](../../docs/adaptive.md) and [benchmarks](../../docs/benchmarks.md).

## Legacy rebuild

Keep the examples directory structure in a Meshwright checkout. The generated examples/gt3rs.mesh builds directly. Edit rs992/author.py for repeatable shape changes. Running the generator replaces gt3rs.mesh. It requires Python 3, NumPy and SciPy. The sampled sections use millimetres and measure longitudinal distance aft. The compiler receives metres with +Y up, +Z forward.

```sh
./mw preview examples/gt3rs.mesh
python3 examples/rs992/author.py
./mw check examples/gt3rs.mesh
./mw build examples/gt3rs.mesh
./mw preview out/GT3RS
```

For the two studio renders, run `cargo run --release --locked --example rs992` after building. The renderer is adapted from the GLC example. It uses the compiled model and exported maps with approximate reflections, lens transmission and soft contact shadows. The browser review and GLBs contain only the car. These high-density LODs are intended for close inspection. Batch components and profile on the target hardware before real-time deployment.

## Construction

The generator fits the bumper, crown and side grids to a shared set of vertices at each end. It relaxes that connected grid across the joins and samples the tangent on both sides of each boundary. Hood openings, headlight pockets and wheelhouse vents are trimmed into the resulting skin. Each duct, guide and blade uses the same station coordinates as its surrounding opening. The core and intake grilles use material relief. There is no internal cooling system.

The mirror shells and airfoils use corresponding section outlines. The caliper bridges and pads follow the disc radius. The generator checks the upper quarter light slope and samples the gap from the projector bezel edges to the lens. These checks cover selected sections only. The surfaces are photo-based estimates and the model has no CAD or scan accuracy guarantee.

The camera JSON files can be opened with **Load view** in the browser or used for repeatable close-ups from the command line.

```sh
./mw render examples/gt3rs.mesh out/GT3RS/Fender.png --view examples/rs992/Fender.json beauty
./mw render examples/gt3rs.mesh out/GT3RS/Vents.png --view examples/rs992/Vents.json beauty
./mw render examples/gt3rs.mesh out/GT3RS/Corner.png --view examples/rs992/Fender.json zebra
```

## Surface checks

The windshield, roof and rear glass use a common surface. The longitudinal slope decreases continuously and the widthwise quadratic has constant negative second derivative. The side edges are trimmed by varying the width and fore-aft extent. The generator checks the slope and the roof rail intersection. Check for broken reflections with these commands.

```sh
./mw render examples/gt3rs.mesh out/GT3RS/Glass.png 34 31 980 zebra windshield
./mw render examples/gt3rs.mesh out/GT3RS/RearGlass.png 143 37 980 zebra backlight
```

## Sources

- [Porsche technical data, MY P](https://download.newsroom.porsche.com/dam/jcr%3A1d390f77-93c3-49c0-89c7-634f5f02b26a/S22_3515_en.pdf) for measurements and tire specifications.
- [duPont Registry](https://news.dupontregistry.com/blogs/dr-live/porsche-continues-its-reign-on-dupont-registry-live-as-gt3-rs-leads-weekly-results) for side proportions and wheel details.
- [Front and rear photographs](https://ultimategaragemy.com/cdn/shop/files/992GT3RS.png?v=1745221701) for the front fascia, aero package and rear lighting.

The included 1K PNG material packs come from ambientCG under [CC0](https://docs.ambientcg.com/license/). [Rubber004](https://ambientcg.com/a/Rubber004) supplies sidewall color, roughness and normal detail. [Fabric004](https://ambientcg.com/a/Fabric004) supplies the carbon weave. [Metal009](https://ambientcg.com/a/Metal009) supplies brushed metal detail for the rotors, exhaust and barrels. All normal maps use the OpenGL convention. Paint, lenses, tread and trim use Meshwright materials. The markings are drawn as local masks. The texture license only applies to the downloaded materials.
