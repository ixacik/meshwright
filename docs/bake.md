# Bake rigid details into a curved floor

Choose a switch distance where the depth of the inserts no longer matters. Keep real geometry for nearby optics and silhouettes. Draw flat details directly with [masks](masks.md).

In [corner.mesh](../examples/corner.mesh), the same [region](regions.md) generates lamp_cover and lamp_floor. The projector stays rigid and fits behind the lens. One switch requests a material bake before its geometry disappears.

```python
    projector = ring(30mm,42mm,29mm,4mm).material(bezel)
        .behind(lamp_cover,focus,14mm,bake=true).detail()
```

The equivalent JSON part fields use metres.

```json
{
  "detail": true,
  "behind": {"cover":"lamp_cover","at":[0.295,0.405],"clearance":0.014,"bake":true}
}
```

At LOD 0 and 1, use a section to inspect the hardware. At LOD 2, Meshwright fits the full-resolution inserts against the distant cover and floor. It projects them onto the floor chart along their mounting axes, keeping the outermost hit. It then removes the rigid parts. Their checks in the report say `stage: before_bake`. The section at this level shows the empty cavity. The bake entry records the source triangles, map size and covered texels.

Use a dedicated opaque floor material with normal_scale and ao_strength set to 1 and dust set to 0. To switch the floor material too, supply `baked=far_material` on the region. The bake uses the dimensions of the largest existing map, falling back to the material resolution. It transfers base color, tangent-space normal, occlusion, roughness, metallic and emission. The floor retains its own clearcoat. A baked image loses parallax and may visibly shift at a grazing angle. Keep the hardware at all levels by omitting both `bake=true` and `.detail()`.

## Fine edges and contact shading

For thin spokes, dials or overlapping optics, enable extra samples on one of the rigid parts sharing the receiver.

```python
    projector = ring(30mm,42mm,29mm,4mm).material(bezel)
        .behind(lamp_cover,focus,14mm,bake=true,samples=4,ao_radius=18mm).detail()
```

Set `"samples":4` and `"ao_radius":0.018` in the same JSON `behind` object. These options require `bake=true`. Set them once for the whole floor or use identical settings on every contributing mount.

- `samples` accepts 1 (default), 4 or 16. The baker resolves visibility among the inserts separately at each sample. It averages base color and emission in linear light and renormalizes the filtered normals. Increase samples first if the edges stair-step. Use a larger receiver map if the shape itself disappears.
- Positive `ao_radius` casts 16 deterministic cosine-weighted rays per sample at the exposed floor and projected surfaces. The radius is the maximum ray length. The occluders are the original detail triangles projected onto this floor, including their alpha cutouts. The lens, surrounding shell and other floors are excluded. The result multiplies the red occlusion channel of the ORM map. Zero, the default, keeps the source ambient occlusion alone.
- Rotated and tiled receiver textures are resampled into one unique UV chart. This keeps the projected detail from repeating. Check that the output map has enough resolution for the original tile frequency.
- Inspect `samples_per_texel`, `ao_radius_mm` and `ao_rays_per_sample` in the bake entry. Increasing both quality settings can add substantial build time at large resolutions. Processing in row bands bounds supersampling scratch space.

```sh
./mw build examples/corner.mesh out/Corner
./mw textures examples/corner.mesh out/Corner/maps
./mw textures examples/corner.mesh out/Corner/maps-far --lod 2
./mw render examples/corner.mesh out/Corner/far.png --view examples/views/corner.json beauty --lod 2
```

During live LOD 2 edits the compiler reuses the fitted inserts, receiver charts and baked maps when the floor, cover, ordered contributor list and their materials remain unchanged. Editing an insert or removing one contributor invalidates that receiver. The compiler checks that the receiver material is still dedicated on each revision.

If E421 reports an ambiguous footprint, move the mount away from the border or reduce its size. E422 means the lens clearance failed. E424 means the back of the insert penetrates the floor. Deepen the recess or shorten the part. For E423, check the dedicated receiver, the detail flag, the opacity of both materials and the map resolution. A mount must cover at least one texel.
