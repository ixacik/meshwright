# Paint a feature in local coordinates

Use a mask when the detail changes color, reflection, emission or the apparent surface normal. Keep geometry for visible silhouettes, parallax, gaps and occlusion. A mask never changes vertex positions or triangle count. Even `height` only changes the tangent-space normal map.

Start with a connected skin and approve the shape under moving reflections. Then cut the aperture and fit any parts that need depth. Finally assign a masked material to the pocket floor. This puts the light graphic behind the lens, in the floor's own normalized coordinates.

```python
    line = [[0.10,0.44],[0.25,0.2],[0.87,0.27]]
    dial = material("#15212C",0.34,0.2,size=[240mm,100mm],density=3000,padding=4)
        .mask("ticks",rect=[[0.05,0.71],[0.2,0.86]],repeat=[32,1],color="#D2CFBE")
        .mask("track",path=line,width=7mm,color="#395772",roughness=0.6)
        .mask("signal",path=line,width=3mm,feather=0.5mm,
              color="#D7FFF4",emissive="#6DEBCC",height=0.15mm)
```

See [instrument.mesh](../examples/instrument.mesh) for a complete window and [corner.mesh](../examples/corner.mesh) for a lamp spanning a panel split. Use a constant for each path shared by several layers or materials. A single mask can drive all channels at once.

## Placement and scale

Coordinates run from 0 to 1 in each tile. A region floor maps the bounding rectangle of its source outline to this domain. Reshaping that rectangle carries the graphic along. The floor outline clips the graphic. The material uses UV0, independently of lightmap packing. On an ordinary patch, apply `.uv("wrap")` for the normalized design grid. Each chart mapped to the same tile receives the same graphic, including backs and edges.

`size=[width,height]` gives the physical extent of the tile in metres, default 1 m square. Use the approximate unwrapped dimensions of the target region. Widths, radii, feathers and height derivatives use this scale. It does not measure local surface stretch. If the region grows, update `size` to retain physical dimensions or drive both from the same constants.

`density` is texels per metre. The example creates a 720 × 300 interior. By default `resolution` determines the longest interior edge. Each side rounds to the nearest pixel with a minimum of two pixels. `padding` adds 0–64 replicated pixels on each border, default two. The compiler remaps the unit UV square to the interior in preview and GLB. Keep UV0 within one tile when padded. Use `repeat` on individual masks or set padding to zero for repeated UVs. Maximum padded dimensions are 4096 per side and 4,194,304 total pixels.

## Mask inputs

Each mask needs a unique `id`, one shape and one or more output channels. Up to 64 masks can be layered on a material. Supply lengths in metres in JSON.

| Shape | Behavior |
| --- | --- |
| `path=[[u,v],…], width=3mm` | Open polyline, 2–256 points, round joins and ends. Width is the full stroke. |
| `polygon=[[u,v],…]` | Closed polygon with 3–256 points, even-odd fill. |
| `circle=[u,v], radius=25mm` | Signed distance to a circle in physical tile space. |
| `rect=[[u0,v0],[u1,v1]]` | Axis-aligned rectangle with increasing corners. |
| `gradient=[[u0,v0],[u1,v1]]` | Linear coverage from zero at the start to one at the end, clamped outside. Reverse the points to invert. |
| `image="mark.png"` | Bilinear coverage from the linear red channel times alpha. Paths resolve beside the declaring file. |

Closed shapes fill by default. Supply `width` to stroke the boundary instead. `feather` sets the full smooth transition across each edge with a one-texel minimum. Gradients and images supply their own coverage. `repeat=[columns,rows]` tiles the shape across the canvas, and `mirror=true` reflects alternate cells on each repeated axis. Points normalize to one cell. Physical lengths stay constant.

Masks apply in declaration order over the existing material, including imported maps or a procedural finish. `opacity` scales coverage from 0 to 1. `blend="over"` interpolates toward the layer value. `"add"` adds its weighted value. `"multiply"` interpolates toward the product. Color math uses linear light. Supply `color` and `emissive` as sRGB hex, `roughness`, `metallic`, `ao` and `alpha` as 0–1 values. Pair `alpha` with `alpha_cutoff` for cutouts. Signed `height` is combined before applying central differences and adding the result to the original normal map. Use negative heights for grooves.

The equivalent JSON material for a painted line is

```json
{
  "color":"#15212C", "roughness":0.34, "metallic":0.2,
  "size":[0.24,0.1], "density":3000, "padding":4,
  "masks":[{"id":"signal","path":[[0.10,0.44],[0.25,0.2],[0.87,0.27]],
            "width":0.003,"feather":0.0005,"color":"#D7FFF4",
            "emissive":"#6DEBCC","height":0.00015}]
}
```

## Switching detail at a distance

In [fuel_door.mesh](../examples/fuel_door.mesh), edit `radius` and `crown`. At full resolution the left panel has a physical groove, while the right carries a baked circle on an ordinary curved patch. Both use the same radius. The left panel switches to the baked material at LOD 1.

```python
    cut = skin(-h,160)
        .screen(0.25,[0.25,0.6,1.8],1080,55deg)
        .groove(loop,1.5mm,gap/2,metric=true,until_lod=0)
        .material(enamel).lod_material(baked,from_lod=1)
```

The part-level JSON field is `"lod_material":{"material":"baked","from_lod":1}`. The switch accepts 1 (default) or 2. Author the replacement mask explicitly and share its controls with the geometric detail. Meshwright prepares it once per compiler and embeds only the materials used at each LOD.

The near view deliberately uses a dense reference grid on the left to resolve a 6 mm groove. The right panel shares its edge samples and uses only two spans across the width. After the stroke drops out, the quarter-pixel error target lets the compiler simplify the curved surfaces together. The mask adds zero triangles in every view.

```sh
./mw build examples/fuel_door.mesh
./mw render examples/fuel_door.mesh out/FuelDoor/front.png 0 0 800 beauty
./mw render examples/fuel_door.mesh out/FuelDoor/far.png 0 0 800 beauty --lod 2
./mw textures examples/fuel_door.mesh out/FuelDoor/maps --lod 2
./mw pick examples/fuel_door.mesh 669 400 0 0 800
```

The extracted PNGs are the maps embedded in the GLB. Inspect base color and emission as sRGB, normal and packed ORM as data. Picking reports the contributing masks in authoring order, local coordinates, shape coverage after opacity and the nearest zero-based segment for paths and polygons. It evaluates the source shape at the picked point, so weights can differ slightly from a filtered texel.
