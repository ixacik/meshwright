# Meshwright feedback from the F40 review

The immediate goal is a front corner that holds up under moving light, close inspection and a change of proportions. Keep the existing F40 as a baseline. Use a separate fixture for revisions.

This review covers the saved generator, exported LOD 0 geometry, build reports, presentation stills, native viewer and a fresh CLI run. Authoring friction is inferred from those artifacts and from reproducing diagnostics. The original modeling session was not timed.

## What the asset reveals

The build reports 1,531 parts, 880,968 triangles, one contact group, 34 successful region checks, no reported seams and no warnings. The checks measure the regions the author defined. A connected assembly can touch in one place and open up a few centimetres away. A missing measurement should stay visible to the agent.

### A reproducible wheel-arch failure

Use the left front corner, with X positive toward the left side of the car, Y up, Z forward. The axle sits at Z = 1,225 mm. Slice the exported mesh at Z = 1,500 mm.

- The bottom of LForeBrow is at Y = 560.97 mm. The top of LFrontLiner is at Y = 527.07 mm. Their vertical separation in this section is 33.90 mm.
- Cast from (1,200, 540, 1,500) mm along negative X. The first triangle belongs to LRadiator_wall at X ≈ 424.46 mm. The body side at that station is near X = 942 mm. At Y = 520 mm the first hit is the liner. At Y = 565 mm it is the outer brow.
- The generator defines the outside wheel opening with a shaped arch and the liner with a different arc based on tyre radius. Derive the return and liner mouth from the trimmed body edge. Let the tyre envelope constrain the inner wall and clearance. Give the parts an overlap that remains valid when the arch changes.

Keep this ray as a regression case. Sweep the entire arch from side, grazing, elevated and low views. Declare allowed first hits by zone, including the tyre, liner, arch return and visible suspension where appropriate. Track failures as connected pixel regions with a representative ray, hit name, depth, camera and editable source location. Ordinary background-only tests miss this defect because the ray hits geometry.

### Shape and closure are different tests

At Z = 1,500 mm the bonnet centre rib is at Y = 578.56 mm and the highest shoulder is at 689.05 mm. The 110.49 mm difference describes the model. The real target requires matched references. The generator controls the valley with one longitudinal centre function and a common lateral falloff. Raising the centre alone changes the entire relationship between the valleys, lamp platforms and fenders.

Run the existing diagnostics from the checkout.

```sh
./mw inspect examples/f40/F40.mesh --seam Bonnet.front NoseHeader.rear
./mw inspect examples/f40/F40.mesh --seam EngineDeck.front TailHeader.rear
```

With the default zero-gap comparison these pairs report detached edges and maximum separations of 7.01 and 7.00 mm. The generator offsets the header edges by up to 7 mm. Surface edge separation alone cannot tell whether there is an open sightline, a purposeful step or overlapping solids. Specify the panel gap, flushness, inner return and backing separately. Test the final assembled geometry for visibility after trimming, sealing and tessellation.

## What an agent should do differently today

1. **Keep the reference set coherent.** Choose one vehicle variant. Match wheel centres, contact patches, windscreen corners, lamp corners and shoulder peaks. Fit cameras and freeze them. Reserve at least one view for review only. Record uncertain dimensions explicitly.
2. **Work from large to small.** Show the unpainted silhouette, then the glossy surface with a moving strip light. Match internal feature lines as well as the outline. A correct outline can hide a deep valley. Hold off on trim and fasteners until these views pass.
3. **Give mating parts shared geometry.** Use named boundaries and explicit checks where the current language supports them. Describe smooth transitions, deliberate creases and panel gaps separately. Include returns and backing at every visible opening. A dark floating plate is fragile under a camera move.
4. **Inspect the problem angles.** Check from tyre height, underneath the bumper, through the spokes, along the bonnet, and through glazing. Pick a suspicious pixel and keep its camera. Compare the same crop after each change and at every LOD.
5. **Replace visible placeholders.** The calipers, bulkheads, mirror boots and much of the dash are beveled boxes. Prioritize objects that break the silhouette or catch highlights. A hidden support can remain simple. A visible caliper needs its casting profile, recesses, mounting detail and a believable relationship to the disc.
6. **Budget by screen impact.** The wheel spokes alone account for 125,360 triangles across four wheels. The entire bonnet part uses 34,592. These counts do not dictate quality. Review projected area, curvature error and the repeat cost of detail. Bake relief where it survives the intended close-up. Keep actual geometry for silhouettes, parallax and visible cavities.

## Engineering priorities

| Priority | Change | Evidence of success |
| --- | --- | --- |
| 1 | Identify unverified boundaries and unintended lines of sight. Add an opt-in exterior review with declared openings and interior zones. | The baseline flags the left arch automatically. The repaired corner passes while the radiator ducts and grille remain functional. |
| 2 | Let a trimmed surface supply named subcurves, offsets, returns and liners. Support a network of intersecting guide curves with editable sections and explicit continuity. | Move the fender crown 20 mm and widen the arch 15 mm. The return and liner follow without manual coordinate changes. A strip light flows across continuous areas and breaks at designed creases. |
| 3 | Extend camera fitting to compare interior feature curves across photographs. Report deviations in pixels per view and show the affected controls. | An intentionally deepened hood fails even when the outside silhouette is unchanged. Check a withheld angle after fitting. |
| 4 | Carry source identity from the author through generated geometry. Return a short change report and a crop for each failing area. | Picking an arch leads to the generator function or editable guide, related mating parts and the offending interval. No search through a multi-megabyte point grid. |
| 5 | Reuse unchanged geometry, baked maps and GPU buffers. Push updates into a persistent review camera. | An edit to one panel leaves unrelated wheel buffers intact. A failed edit leaves the previous good frame visible. A pinned critique survives the next revision or is explicitly marked unresolved. |
| 6 | Provide a curated material library, scale-aware import and a consistent review renderer. | The same car stays convincing in a large softbox studio and outdoor daylight at fixed exposure per environment. Report missing maps, fallback materials and channel errors. |

### Speed and concision

One warm local run took 0.88 s for check, 0.87 s for a 1,200 px studio reflection render and 2.65 s for a full build. The individual commands are fast. Each separate process reconstructs the scene. The 36.8 KB Python source emits 2.81 MB of sampled source. The full report is about 3.4 MB. A useful default response should fit on one screen.

For example, the ideal short review message for the existing car would say “Left front arch exposes LRadiator_wall 275 mm ahead of the axle. Vertical separation is 33.9 mm. Edit arc() and the liner definition. View saved crop.” Keep raw JSON available on demand. Deduplicate identical successful checks and emphasize unmeasured areas.

Proposed performance targets for a warmed session on the development Mac are first visible feedback within 200 ms for an isolated control edit and a full-quality changed corner within one second. Measure save-to-present latency over repeated real edits, including generation, validation, transfer and GPU upload. Report median and p95. Run full LOD validation separately before delivery.

### Materials and lighting

The F40 already has metallic-roughness PBR, image maps, clearcoat and transmission. The implementation substitutes painted graphics and generic finishes in important places. The tread map is 128 × 512 and drives both colour and height. The seat cloth uses the cast finish. Alloy, chrome, plastic and seal materials in the GLB have no texture maps. A uniform material is fine where it matches a smooth physical surface.

- Select high-quality scanned or measured materials for textile weave, grained vinyl, molded rubber and appropriate metal finishes. Record source, license, author, physical tile size, orientation, colour space, normal convention and local version. Store approved maps locally. Keep generic tiling surfaces separate from vehicle-specific markings.
- Match the actual paint variant. Use a calibrated pigment layer, independent clearcoat roughness and normal response, subtle orange peel and controlled highlight roll-off. Use flakes only where supported by the reference. Evaluate the reflection of a long light across the full car.
- Author tread and sidewall markings from the correct tyre reference. Separate tread depth, fine rubber roughness and raised lettering. Match fabric direction, stitching and padding at real scale. Build lamp reflectors behind lenses and reserve maps for fine optics.
- Review materials in a consistent environment with filtered HDR lighting, contact shadows, reflections, glass and controlled exposure. The existing native shader approximates transmission with alpha and hardcodes the clearcoat highlight roughness. Document every fallback against the final renderer.

## Definition of done for the next experiment

Deliver only the bonnet, nose, one front wheel arch with its liner, lamp and wheel, plus enough adjacent bodywork to inspect the connections. Keep a fixed set of reference cameras, untextured and glossy views, section measurements and allowed visibility paths. Repeat after two independent proportion changes and at all three LODs. A reviewer should be able to orbit continuously through the critical views without finding exposed internals, floating trim or a reflection kink on a surface intended to be smooth. Record every remaining approximation. Extend the method to the full car only after the corner survives the edits.
