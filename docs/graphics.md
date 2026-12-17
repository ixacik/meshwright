# Graphics on a material

Set `size` on a material to the physical size of its UV tile, or let the compiler infer it from the marked part. Check placement in `./mw textures FILE OUTPUT_DIR` and inspect layer IDs with `./mw pick`.

## Mark a part directly

Put marks on the actual part. A separate box for text leaves an edge and can intersect the host. Chain several marks for different positions on one face.

```python
asset Saddle:
    steel = material("#DCE0E2",.15,1)
    saddle = plate([10mm,20mm,1mm],1.4mm,[[[0,2mm],[4mm,8mm,2mm],0,.2mm]],bevel=.2mm)
        .material(steel)
        .engrave("LEFT",size=1.5mm,offset=[-3.3mm,1.5mm],rotate=-90,density=18000)
        .engrave("RIGHT",size=1.5mm,offset=[3.3mm,1.5mm],rotate=90)
```

For `.label`, `.engrave` and text masks, `offset=[dx,dy]` moves the anchor from `at` (default centre) in physical units. Positive values move right and down, along local X and Z on a standard top face. The displacement applies inside each repeat and atlas cell before rotating the text about the new anchor. The anchor must remain in the cell. JSON uses metres.

```python
asset Markings:
    graphite = material("#202022",0.48,resolution=256)
    alloy = material("#A3A3A6",0.41,0.68)
    bright = material("#E3E4E6",0.14,1)

    key = box(18mm,1.2mm,18mm,0.3mm).material(graphite)
        .label("command",size=2.7mm,at=[0.5,0.76],emissive="#666666")
        .label("⌘",size=4.8mm,at=[0.85,0.26],align="right",ink=0.025mm)
    insert = plate([24mm,12mm,1mm],1mm).material(alloy)
        .engrave("A2485",size=3mm,depth=0.06mm)
        .decal(svg_path("M 0.08 0.2 L 0.18 0.5 L 0.08 0.8 Z"),material=bright)
        .offset(x=26mm)
    grille = plate([12mm,12mm,0.5mm],1mm).material(alloy)
        .perforate(1.5mm,pitch=4mm,stagger=0).offset(x=-22mm)
```

These shortcuts copy an already declared material for the marked part. Other parts keep the original finish. Identical repeated marks share one baked material across a grid, array or mirror. The compiler infers the tile size of a box, plate, extrusion, loft, cylinder or ring. Use `tile_size=[width,height]` on the first mark for a different form. An explicit `density` on a mark overrides the material's texels per metre. Every mark on one material shares the same tile and density.

- `.label` uses white by default. `.engrave` applies a recessed normal map and darkens ambient occlusion. Its default depth is 0.08 mm. Neither changes vertex positions.
- `.decal` takes a polygon in normalized tile coordinates. A named `material` transfers base color, metallic, roughness and any constant emission. Explicit channel settings override those values. Add `height` for relief, or use a plate inlay for actual geometry.
- `.perforate` takes a physical diameter and pitch. The default `representation="auto"` generates real through holes at LOD 0 on a fresh rectangular `plate([width,depth,radius],height)` with up to 64 holes, then uses a registered PBR texture at LODs 1 and 2. Denser fields, other forms, existing cuts, custom UV transforms and touching circles use a texture throughout. `representation="baked"` always bakes. `representation="geometry"` requires the close-up mesh and reports unsupported combinations. Without an explicit density the compiler targets six texels per hole, up to 2048 texels on the longest axis. The optional `inset` is a clear margin on all four sides. For physical holes, keep it greater than the corner radius and bevel. The usual default is the larger of those two lengths plus 5% of the pitch, capped at one quarter of the space left by a single hole.
- The default projection is `.uv("top")`. It fits the top surface in local X and Z. Side walls and underside sample the upper-left corner so keep the first texel clear of marks. This mapping works before part rotation. Supply `.uv("wrap")` for a patch with authored coordinates, or `.uv("fit")` to repeat the mark on every face.
- The shorthand lowers to mask layers on a distinct material with top UVs. Close-up perforations also use `plate.detail_cuts` and `lod_material`. JSON can specify the same fields directly.

## Author the material separately

```python
asset Console:
    key = material("#202022",0.48,size=[18mm,18mm],resolution=256)
        .mask("word",text="command",font_size=2.7mm,at=[0.5,0.76],
              color="#F1F1F1",emissive="#666666")
        .mask("shortcut",text="⌘",font_size=4.8mm,at=[0.85,0.26],
              align="right",ink=0.025mm,color="#F1F1F1")
    mesh = material("#A1A1A5",0.42,0.68,size=[16mm,112mm],density=16000)
        .mask("holes",perforation=0.42mm,pitch=0.66mm,
              color="#17171A",height=-0.08mm,ao=0.26,metallic=0,roughness=0.79)
    cap = box(18mm,1.2mm,18mm,0.3mm).material(key).uv("top")
    grill = box(16mm,1mm,112mm).material(mesh).uv("top").offset(x=24mm)
```

All [mask channels](masks.md) work together. Use a negative `height` for engraving, positive for embossing. Height bakes to a tangent-space normal map. For visible openings and silhouettes, cut geometry instead.

## Type

- `text` is one line, up to 256 characters. `font_size` is the physical em height. Capital letters occupy about 73% of it. Aim for at least 16 pixels per em for small labels. The outlines are flattened at bake density with a 65,536 segment limit.
- `at=[u,v]` places the visible bounds, default `[0.5,0.5]`. V increases downward. `align` sets the horizontal reference to `"left"`, `"center"` or `"right"`. Vertical alignment centers the visible bounds. `rotate` turns clockwise around the reference point in degrees.
- `tracking` adds space between glyphs, from zero to one em. `ink` expands or contracts the outline by up to 10% of one em. `width` makes an outline stroke instead of a fill.
- The compiler embeds a portable [DejaVu Sans subset](../src/masks/DejaVuSans-subset.ttf) with ASCII, Latin-1, Latin Extended-A, basic Greek, arrows, mathematical symbols and keyboard marks. It uses glyph advances without complex shaping, kerning or system font fallback. Unsupported characters report the code point. For a custom outline face, add `font="face.ttf"` or `font="face.otf"` to the mask or label. The source path is relative to the file that declares the material or places the marked part. Meshwright watches this file for changes. Only the baked textures enter the GLB. Use a PNG mask for complex scripts.
- JSON uses metres and degrees. The equivalent mask for a centered mark is `{"id":"mark","text":"F1","font_size":0.0027,"color":"#EEEEEE"}`.

## Share one atlas between keys

Supply `text` as a row or rectangular grid of strings to label up to 256 cells in one layer. Each cell has its own local `at` coordinate and clips its text to the cell. Use `""` for a blank cell. Size and density apply to the entire tile, and the 65,536 edge budget is shared. Scale and offset each part's top UVs to select a cell. In an assembly this keeps the map and material shared.

```python
asset FunctionRow:
    keys = material("#202022",0.48,size=[64mm,16mm],density=16000)
        .mask("numbers",text=["F1","F2","F3","F4"],font_size=3mm,
              color="#FFFFFF",emissive="#656565")
    for i in range(4):
        cap = box(16mm,1mm,16mm,0.3mm).offset(x=i*19mm)
            .material(keys).uv("top",[0.25,1],[i*0.25,0])
```

## Patterns and icons

`perforation` specifies the hole diameter. `pitch` sets nearest-neighbor spacing and must be at least that diameter. The physical grid fits whole circles centered on the tile, up to 4096 along either axis. `stagger=0.5` is the default hexagonal layout. Use `stagger=0` for square rows. Choose a density of at least six texels per hole for relief. The distance function checks two rows per sample regardless of hole count.

For other masks with `repeat=[columns,rows]`, supply `stagger` between 0 inclusive and 1 exclusive to shift alternate rows right by a fraction of a cell. It defaults to zero. A `rect` accepts physical `radius` up to half its smaller dimension.

```python
    plate = material("#10141C",0.4,size=[40mm,40mm],resolution=512)
        .mask("bars",rect=[[0.2,0.15],[0.8,0.85]],radius=0.4mm,
              repeat=[8,16],stagger=0.5,roughness=0.65)
        .mask("heart",polygon=svg_path("M 50 90 Q 0 42 5 25 Q 20 0 50 25 Q 80 0 95 25 Q 100 42 50 90 Z",
              scale=0.01,steps=8),color="#EB466B")
```

`svg_path` accepts path data for one contour. Scale a 100 × 100 drawing with `scale=0.01` to place the outline in the 0–1 mask domain. Keep the polygon within 256 points. JSON accepts the resulting coordinates through the regular `polygon` field.

## Font source

The bundled face was subset from the DejaVu Sans distributed in Matplotlib's `mpl-data/fonts/ttf`. Its [license and copyright notices](../src/masks/LICENSE-DejaVu.txt) accompany the font. To regenerate that subset with FontTools, run the following command next to the original font. Normal builds use the included subset directly.

```sh
pyftsubset DejaVuSans.ttf --unicodes='U+0020-007E,U+00A0-017F,U+0391-03C9,U+2000-206F,U+20AC,U+2122,U+2190-2199,U+21A9,U+21AA,U+21B9,U+21E5,U+21E7,U+2200-22FF,U+2303,U+2318,U+2325,U+2326,U+232B,U+23CE,U+23CF,U+25A0-25FF,U+2600,U+2605,U+2606,U+263C,U+266A,U+2713,U+2716' --layout-features='' --no-hinting --output-file='DejaVuSans-subset.ttf'
```

## Repeated filled artwork

Use `.polygons("badge",polygon=[outline_a,outline_b],color="#BF1021")` on a material for separate filled polygons with one style. This lowers to ordinary mask layers. See the glyphs in `examples/gt3rs-native.mesh` and the door graphics in `examples/rs992/flanks.mesh`.

## Drive the legend and the key from the same layout

`legend_grid(layout,columns)` returns a row-major rectangular string grid. The last row is padded with blank cells. Each layout row begins with a unique, nonempty string ID and its printable text. Later columns are yours. Use at most 256 cells including padding.

`legend_uv(layout,columns,id)` finds the named cell and returns `[scale,offset]` for top mapping. Renaming, inserting or reordering keys updates their atlas placement on the next compilation. Duplicate or missing IDs are errors. JSON uses the expanded text grid and UV scale and offset directly.

```python
asset CurvedPad:
    include "examples/components/controls.mesh"
    layout = [["esc","Esc",-19mm],["home","Home",0],["end","End",19mm]]
    shell = material("#393937")
    atlas = material("#e4dfd1",size=[54mm,18mm],density=12000)
        .mask("legends",text=legend_grid(layout,3),font_size=3mm,color="#151515")
    guide = [[0,2mm,-19mm],[0,0,0],[0,2mm,19mm]]
    for id,legend,z in layout:
        key = sculpted_key(18mm,18mm,9mm,0.45mm,atlas,legend_uv(layout,3,id),shell)
            .follow(guide,z=z)
```

Save the snippet in the project root or adjust the include path. Choose cells with a matching aspect ratio when changing the key width. `inspect FILE --part key_0_crown --geometry` returns the text atlas metrics. The first tile origin is its upper left corner. Each label includes its zero-based column and row, vector ink bounds before feathering and stroke, baseline origin, direction, and cap height in mm. Cap height uses the font metric with the top of H as fallback. A font missing both values reports null.

## Attach a mark to printed ink

`host.ink(u0,v0,u1,v1,threshold)` resolves the centre of visible dark ink inside an increasing normalized rectangle on a planar local +Y face. Use untransformed `.uv("top")`. Texture padding is removed before mapping. A pixel with at least half opacity and weighted sRGB brightness below the threshold is ink. An empty region is an error. For example, `mark = panel_mark(1mm,paint).attach(face.ink(0.25,0,1,1,0.5)).offset(x=-18mm)` moves the body with the wordmark and leaves the accent above it. JSON uses `"on":"face.ink(0.25,0,1,1,0.5)"`. Choose a tight rectangle that excludes unrelated artwork. Test against the result with [optical alignment](review.md#optical-alignment).
