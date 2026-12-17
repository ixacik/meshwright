# Finishes, coatings and weathering

## Start with the grain

```python
asset Sample:
    oak = material("#A55A31",0.57,tile=[240mm,110mm],resolution=1024,seed=12)
        .wood(species="oak",grain=0.46,variation=0.25)
        .varnish(roughness=0.19,strength=0.76,variation=0.42)
        .edge_wear(amount=0.31,width=2mm)
        .scratches(density=0.11,direction=18deg)
    enamel = material("#324358",0.35,0.12,finish="paint",resolution=1024)
        .edge_wear(amount=0.68,width=2mm,exposed="#B8BBBC",metallic=0.94,roughness=0.22)
        .cavity_dirt(amount=0.45)
        .micro_scratches(amount=0.16,roughness=0.49)
    slab = box(220mm,24mm,96mm,2mm).material(oak).uv("box")
    pad = box(70mm,10mm,58mm,1.3mm).attach(slab.top).material(enamel).uv("box")
```

Use `finish="oak"`, `"walnut"`, `"maple"` or `"wood"` for directional growth rings with pores, fibre relief and linked roughness. The base colour sets the stain. Oak has wider rings and open pores, maple has finer grain, and walnut has stronger contrast. `finish="leather"` gives irregular pebbled grain with softer highlights in the valleys. Rotate the material using `orientation` or change the part's UV rotation. Wood runs along U. These finishes are repeating 2D textures. Model end grain separately where it will be visible.

### Layer controls

Use the following fields in either `material(...)` or a JSON material object. Distances in JSON are metres, angles are degrees and strengths range from 0 to 1. Effects are opt-in. The compiler builds the base finish, layers variations and scratches, applies graphics, then bakes edge and cavity effects.

- `variation` changes the base colour and roughness together at multiple scales. `oxidation` adds patches of rusty, rough, low-metallic material. Both work with plain colours, generated finishes and imported maps.
- `coat_variation` controls patchy thinning and roughening above the base finish. Set `clearcoat` above zero. Supply `clearcoat_map` for a painted coating. The linear PNG's red channel multiplies the clearcoat amount. Its green channel gives the absolute roughness in place of `clearcoat_roughness`. Coat variation and scratches can further modify this layer. The same RG layout exports through both texture slots of `KHR_materials_clearcoat`. Coat normals remain independent.
- `edge_wear` exposes the underlying colour on convex edges. `cavity_dirt` darkens concave creases and adds roughness and occlusion. `wear_width` sets their shared physical radius. It defaults to 2.3% of the longest local span per mesh. Start with a radius slightly wider than the bevel and several atlas texels across.
- `exposed_color`, `exposed_roughness` and `exposed_metallic` describe the surface under worn edges. Wood and leather default to a lighter, uncoated, nonmetallic base at roughness 0.66. Other finishes default to pale metal at roughness 0.23 and metallic 0.95. For plastic or a scanned wood surface, explicitly choose a dielectric substrate with `exposed_metallic=0`.
- `scratch_angle` and `scratch_spread` control the mean scratch direction and full angular range from 0° to 180°. Defaults are along U with approximately 47° spread. `scratch_roughness` sets the target roughness inside each groove. Omit it to change normals alone.

### Chained shorthand

The `.mesh` modifiers above lower to the same material fields. Each setting should be supplied once. A chain describes a single base finish and an optional varnish.

- `.wood(species="walnut",grain=0.4,variation=0.3)` sets `finish="walnut"`, `grain` and `variation`. `.brushed(scale=12cm,grain=0.16,anisotropy=0.6)` selects brushed metal with a square physical tile.
- `.varnish(roughness=0.19,strength=1,variation=0)` gives the default values for `clearcoat_roughness`, `clearcoat` and `coat_variation` when calling `.varnish()`.
- `.edge_wear(amount=…,width=…,exposed=…,metallic=…,roughness=…)` selects the edge effect, width and exposed material. `.cavity_dirt(amount=…,width=…)` and `.oxidation(amount=…)` select the other weathering effects.
- `.scratches(density=0.08,direction=12deg)` or `.micro_scratches(amount=0.12)` set a single scratch layer. Both accept `direction`, `spread` and `roughness` (default 0.52). Set the tile before using these, otherwise the shortcut uses a 10 cm square. The count rounds density times 750 or amount times 2400 up to a whole number. Length and width are 13.5% and 0.3% of the shorter tile side for regular scratches, 4.4% and 0.15% for micro scratches. Depth is 9% of width. For precise control use the metric array below.

## Detail across many parts

For repeated stone, wood or concrete pieces, start with `.instance_variation(hue=0.07,value=0.24,phase=1)`. The seed and full instance identifier control each piece. This preserves the resolution of the original tile, including imported normals. A change to a neighbouring block leaves the other names stable. Rename a piece to give it a different sample.

For a continuous weathering pattern across seams, add `.macro_noise(scale=2m,strength=0.25)`. Use the same metre scale and seed on adjacent materials. The three noise frequencies follow assembly coordinates through rotations and reflections. For detailed patterned maps that still visibly repeat within a part, use `.stochastic_tile()` to blend three translated copies. Choose seamless irregular maps for this technique. Translation preserves grain orientation and all PBR channels use the same offsets and weights.

```python
asset Rain:
    copper = material("#976848",0.31,0.83,resolution=512,seed=8)
        .macro_noise(scale=70cm,strength=0.25)
        .oxidation(0.85,exposure=true,tint="#4B9682")
    limestone = material("#BFAE94",0.61,finish="cast",grain=0.26,resolution=1024,seed=8)
        .macro_noise(scale=70cm,strength=0.32)
        .instance_variation(hue=0.06,value=0.21)
        .stochastic_tile()
        .exposure(0.36)
        .runoff(from=copper,tint="#457663",amount=0.82,length=85cm)
    wall = box(2m,1m,40cm).material(limestone).uv("box")
    flashing = box(1m,3cm,48cm).attach(wall.top).material(copper)
```

The chains lower to these flat `material(...)` and JSON fields. Strengths range from 0 to 1. Distances use metres in JSON.

| Chain | Fields and effect |
| --- | --- |
| `.instance_variation(hue=…,value=…,phase=…)` | `instance_hue` varies relative channel attenuation, `instance_value` varies brightness attenuation, and `instance_phase` shifts each tile origin by up to the specified fraction of a tile. The empty chain sets `instance_value=0.15`. |
| `.macro_noise(scale=…,strength=…)` | `macro_scale` defaults to 1 m. `macro_noise` sets the strength of the variation in albedo and roughness. The chain defaults to 0.25. |
| `.stochastic_tile()` | `stochastic_tile=true` randomizes the phase per instance and blends triangular patches. This already includes a full phase shift. Use a separate material for mask graphics when using either phase randomization or stochastic tiling. |
| `.exposure(amount=…)` | `exposure` darkens and roughens exposed surfaces. Upward slopes receive the most rain. Sheltered areas stay dry. |
| `.oxidation(amount=…,exposure=true,tint="#4B9682")` | `oxidation` controls coverage. Optional `oxidation_tint` replaces orange rust. `oxidation_exposure=true` restricts oxide to wet surfaces, using `macro_scale` to size the patches. |
| `.runoff(amount=…,length=…,from=…,tint=…,direction=…)` | `runoff` controls stain strength. The chain defaults to 0.5. `runoff_length` defaults to 1 m, `runoff_tint` to `"#433427"`. Optional `runoff_from` is a material name. `runoff_direction` is a nonzero vector pointing with gravity and sets the direction for all rain effects. The chain accepts `direction=down` for the default `[0,-1,0]`. |

Rain tests cast a ray upward from each occupied atlas texel in the assembled rest pose. All triangles provide shelter, including glazing. With a source, the first surface overhead must use the named material, and stains fade with the distance to that surface. Leave out the source for streaks on exposed areas measured from the highest point of each piece. The streaks model vertical deposition without fluid transport around corners. A narrow cap needs to overhang the receiving wall to cast stains on its side.

### Inspect the pattern

Use `./mw render FILE repeat.png 33 19 900 repeat` to see the source tile, including phase shifts and stochastic blending. U is red, V is green and a blue line marks each tile boundary. Compare with `uv` for the packed coordinates.

Use `./mw render FILE weather.png 33 19 900 weather` to see macro noise as grey, rain exposure as green, exposure-driven oxidation as red and runoff as blue. The pass samples these fields at display resolution. Compare with `albedo` and `roughness` to spot details lost during atlas packing. Keep the whole assembly visible for rain tests. Isolating a part removes its neighbours from the diagnostic rays.

### Atlas and resolution

Edge wear and cavity dirt integrate the turning angle of nearby mesh edges within the wear radius. They respond to the mesh itself, including rounded bevels. They do not measure contacts with other objects or simulate usage history. Adjacent walls closer than the radius may influence each other.

Instance variation by itself keeps the original images. It writes glTF vertex colours and shifted UVs, so differently tinted copies require separate stored geometry. Edge wear, cavity dirt, macro noise, stochastic tiling and rain effects bake their maps to a single square atlas at `resolution`. Unique meshes share equal square cells. Repeated copies can share a cell for edge wear and cavity dirt alone. Assembly-space effects, stochastic tiling or phase shifts require one cell per instance. A 1024 atlas on 16 such copies gives each a 256-pixel cell before charts and gutters. Authored UVs locate grain, scratches and labels before packing. The packed coordinates become UV0, so keep the exported tangent frames for normal maps and anisotropy. The independent lightmap stays intact. Use the same weathered material on a reflected mesh and its source.

Small charts and details may lose resolution. Increase `resolution` to 1024 or 2048, or give prominent parts separate materials. Use the albedo, UV, metallic, AO and roughness views to inspect coverage. New tile variation and scratch roughness also resample affected maps at `resolution`. Leave these controls at zero or absent to preserve native scan resolution.

## Carbon fiber and metallic paint

Both finishes generate repeating base color, tangent-space normal and
packed occlusion, roughness and metallic maps. The renderer and exported
GLB use the same maps. The example below enlarges the weave and the
paint flecks for close inspection.

```python
asset Finish:
    segments = 96
    carbon = material("#48505D", 0.3, 0.12, finish="carbon_fiber", normal_scale=0.6)
    paint = material("#2E5890", 0.24, 0.37, finish="metallic_flake", normal_scale=0.7)
    a = box(0.35,0.038,0.35,0.016).material(carbon).offset(-0.19,0,0).uv("box",[3,3])
    b = box(0.35,0.038,0.35,0.016).material(paint).offset(0.19,0,0).uv("box",[3,3])
```

- `carbon_fiber` interlaces bundles in a two-over, two-under twill. Each
  neighboring bundle shifts by one crossing, creating diagonal bands. Each
  tile spans 16 bundles in both directions. The material color tints the
  strands and `grain` increases filament contrast. Set `metallic=0` for a
  fully dielectric resin surface. With a positive metallic value, the
  response falls off near the edges of the bundles.
- `metallic_flake` scatters elliptical metallic flecks under a painted
  surface. A fleck brightens the tint, increases metalness and lowers
  roughness. Its tilted normal changes the highlight as the camera moves.
  The material metallic value sets the background between flecks. A value
  below 1 leaves room for contrast. The base and optional clearcoat can
  use independent normal layers.

Set `seed` for a new arrangement and use `resolution` to choose a power
of two from 64 through 2048. The default is 512. The paint uses up to 96
flecks per axis and reduces the count below 384 texels per tile. Increase
UV scale to make the details smaller. On metre-based UVs, `[20,20]` yields
a 50 mm tile, with each carbon bundle about 3.1 mm wide. Reduce
`normal_scale` if highlights break up too much at a distance. Inspect
`albedo`, `normals`, `roughness` and `metallic` passes to check density
and alignment.

Leave the corresponding PNG map fields unset when using a generated finish.

## Automotive library and physical dimensions

Try `./mw live examples/materials.mesh` to compare the library under the same light. Include the declarations from the model's directory. The following example belongs in `examples/`.

```python
asset Hood:
    include "materials/automotive.mesh"
    panel_sample = box(220mm,140mm,30mm,12mm).material(gloss_solid_red)
    trim_sample = box(220mm,24mm,12mm,4mm).material(brushed_aluminium).offset(y=-90mm)
```

| Material identifiers | Intended use |
| --- | --- |
| `gloss_solid_red`, `metallic_blue`, `caliper_red` | Smooth pigment, metallic flecks and coated casting |
| `tyre_rubber`, `tyre_tread`, `seal_rubber` | Black rubber, generic tread-band relief and flexible seals |
| `wheel_well_felt`, `black_alcantara`, `red_automotive_weave` | Directional nap, fibre sheen and plain weave |
| `brushed_aluminium`, `polished_aluminium`, `brake_iron`, `reflector_chrome` | Directional finishing, polished alloy, rotor and reflective inserts |
| `carbon_twill`, `grained_plastic` | Resin-coated twill and molded surface grain |
| `windscreen`, `headlight_lens`, `fluted_lens` | Tinted volume, clear cover and patterned optical insert |

These are authored procedural recipes. A nominal tile or tint does not identify a scanned material or a particular paint code. Use `finish="molded"` for fine cellular grain, `"suede"` for directional nap, `"fabric"` for a 32-thread plain weave, `"tread"` for tyre grooves or `"fluted_lens"` for eight repeating optical ribs. The tread repeats along V, with U across its width. Turn it 90° for a cylinder that unwraps around U. Normals cannot change the silhouette. Model deep grooves, wheel deformation and lamp reflectors separately. Use vehicle-specific artwork for lettering.

- `tile=[95mm,50mm]` sets the dimensions of one repeat on surface and box charts. `orientation=90deg` rotates UVs in metric space before division by tile size. The part's own UV scale, rotation and offset still work. Fit, wrap and atlas charts keep normalized coordinates, so tile size does not affect them. Use `size` and `density` to place local mask graphics.
- Tiled panel inserts reuse the master skin's metric grid. Swept edges and liners use the area-weighted average physical lengths per chart. Nonuniform curvature and taper can still stretch texture details. Check the density and seams in the UV and albedo views.
- `anisotropy` goes from 0 to 1. `anisotropy_rotation` rotates its direction from the tangent, in degrees. `sheen_color` takes an sRGB hex colour and `sheen_roughness` goes from 0 to 1. CPU review approximates sheen under studio illumination. The GLB carries the glTF material extensions for compatible renderers.
- For an independent clearcoat normal, provide a linear +Y `clearcoat_normal_map` or set `orange_peel` between 0 and 1 with a positive clearcoat strength. `clearcoat_normal_scale` defaults to 1. A clearcoat without either option follows the geometry normal.

## Physical surface scratches

```python
    paint = material("#961C22",0.26,0.12,clearcoat=0.9,clearcoat_roughness=0.15,
                     tile=[80mm,60mm],scratches=[36,6mm,0.16mm,0.008mm],seed=7,resolution=1024)
```

`scratches=[count,length,width,depth]` places tapered grooves per metric tile, predominantly along U. Change `orientation` to rotate the grain. Use a count from 1 to 4,096 and positive dimensions. Length cannot exceed half the shorter tile side. Keep width within length and depth within half the width. The JSON array uses metres. A fixed seed reproduces the same pattern across all parts sharing the material.

The grooves wrap across tile edges and modify the existing top normal layer, including imported PNG or generated relief. A coating receives the marks when clearcoat is positive. Other materials receive them in the base normal map. These marks affect reflections and export as ordinary normal textures. They leave the silhouette unchanged. Use surface or box UVs at unit scale for physical dimensions. Allow at least two texels across a mark to resolve the groove. Narrower marks soften with the texel footprint. A work limit protects large maps from excessive stamp counts.

## Find and install a measured surface

The importer uses Python 3.9+ and the local compiler. Search [ambientCG](https://ambientcg.com/) and narrow results to photogrammetry and photometric stereo with `--scans`. Check the preview and source record before choosing a texture. Its [license page](https://docs.ambientcg.com/license/) lists CC0 1.0 for downloadable assets. Some materials are procedural or lack measured dimensions. Confirm the scale from a known detail, or record the estimated scale in your model comments.

```sh
./mw materials search fabric --scans
# Example only. The 300 mm tile is an estimate.
./mw materials fetch Fabric087 --resolution 1 --name seat_cloth --tile 0.3 0.3
```

Use `--resolution 1`, `2` or `4` for the PNG ZIP resolution in thousands of pixels. Pass the reported archive digest back with `--sha256 HEX` to require identical bytes on another machine. Network access occurs only during the explicit search and fetch commands. Unsupported packs fail without replacing an earlier material.

To import a local directory or ZIP, verify the redistribution rights yourself and supply the actual source, author and license. Never commit restricted third-party maps to a public project.

```sh
./mw materials import ./approved-cloth --name seat_cloth_v2 --tile 0.45 0.3 \
    --orientation 90 --source "Internal scan 17" --author "Studio" --license "Internal use"
```

Supply one PNG per channel, all at the same dimensions. Names can carry an underscore-separated prefix such as `Seat_2K_Color.png`. Include `Color` or `Albedo`, `NormalGL` or `NormalDX`, and either `Roughness` with optional `AmbientOcclusion` and `Metalness`, or a single packed `ORM`. An `Emissive` map is optional. For a plain `Normal.png` use `--directx` if green points downward. OpenGL normals take precedence when both conventions are supplied unless `--directx` selects the DirectX map. Convert colour profiles before import. The importer validates dimensions, channel combinations, PNG decoding and compiler syntax. It cannot infer whether a file's contents match its name.

The default location is `examples/materials/NAME/`. Override the parent with `--output DIR`. Include `materials/seat_cloth/material.mesh` in a model beside the example directory's other models, then use `.material(seat_cloth)`. The emitted `manifest.json` contains a JSON material object under `material`, channel dimensions, colour spaces, hashes and normal convention. Resolve map paths relative to the declaring file if moving that JSON object. The GLB carries material provenance under `extras.meshwright`. Run `./mw textures FILE OUTPUT_DIR` to check the final packed channels, actual export dimensions, source information and channel defaults such as geometry normals or uniform colour. Keep reviewed packs versioned and together with their maps.

## Micrometre brushing

```python
asset Brush:
    pitch = 80um
    steel = material("#BBBBBB", 0.25, 0.95)
        .brushing(spacing=pitch, depth=1.5um, direction=30deg, variation=0.018)
    plate = box(55mm,55mm,4mm).material(steel)
    studio soft(ambient=.1)
        .finish("steel",coat=.2,grain=0.3mm,relief=1um,roughness_variation=.01)
    shot front([0,27mm,120mm],[0,27mm,0],width=640,height=512,studio=soft)
```

A JSON material uses `"brushing":{"spacing":0.00008,"depth":0.0000015,"direction":30,"variation":0.018}`. Pitch and peak-to-valley depth are in metres. The native `um` suffix means one millionth of a metre. Use pitch from 1 to 10,000 µm and depth up to one quarter of that pitch. Direction runs from surface U toward V in degrees. Rotation of the part carries the finish with it. Variation bounds additive roughness before clamping. Both optional fields default to zero.

A metric brush generates a sinusoidal tangent normal map and correlated roughness variation shared by native inspection, the web viewer and glTF. Before quantization, maximum slope is π × depth / spacing. Normal scale changes the applied strength. Use metric surface or box UVs at unit scale. Explicit UV rotation, rescaling, fitted or packed UVs and geometric distortion change the physical result. A normal map cannot move the silhouette. Use a separate layer for labels and scratches. Avoid combining `.brushing` with `finish`, `tile`, `grain`, `orientation` or `wear`. Inspect repetitive patterns at the intended viewing scale, since fine periodic ridges can alias in distant views.

Legacy plain-grain, paint and brushed materials without a tile or additional masks, weathering, wear or auxiliary artwork use finer defaults. Standalone paint repeats over 32 mm and plain grain over 48 mm. Untiled standalone `finish="brushed"` uses irregular ridges at a nominal 80 µm correlation length and 1.5 µm relief instead of a regular grating. For a legacy custom scale, retain the explicit tile or `.brushed(scale=...)` modifier. Use `.brushing` when you need a specified pitch.

## Trace a visible finish

Save the previous example as `target/Brush.mesh`. Pick a location near the centre of its plate and use an unused output directory.

```sh
./mw finish-review target/Brush.mesh --shot front --out target/brush-review --pixel 320 256 --cycles --samples 16
```

Alternatively use `--view path/to/view-1.json` from an observation. For saved views, add `--photo path/to/plan.json` with `--cycles` to include additional shader settings. Omit `--cycles` for native passes only. Choose a width of 64 to 1536 pixels. Both dimensions must be in range. Native shots use the horizontal sensor and crop a square diagnostic camera to the shot aspect ratio. An odd difference between dimensions can shift registration by half a pixel. Depth of field and the final lighting are specific to Blender.

Read `finish.json` for the camera, selected part and material, linked glossy geometry and reflection checks, albedo, roughness, shaded normals, UVs and beauty. The command returns 1 for a background sample and 2 for a failed inspection. A successful pick can still carry warnings. The ordinary `pick` command and agent reply also expose `finish`. For traced native declarations, `design.material_source` records file, lines, operations and up to 24 direct named input declarations with literals where available. Imported artwork and arbitrary Blender node expressions may need separate inspection.

`finish.roughness_span` and `peak_slope` sample the delivered maps, including normal strength. Warnings mark sampled roughness span over 0.20, peak tangent slope over 0.25, requested brush variation that can clip roughness and legacy brush periods over 0.5 mm. These thresholds are advisory and can miss sparse features. The estimates precede camera filtering, shader overrides and per-vertex shading. For the final render inspect `picked_override` and `cycles.finish_overrides` as well. See [shot finishes](blender.md#shot-finishes).
