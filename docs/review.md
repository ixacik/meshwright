# Exterior review

Use [inline rules](native.md#keep-the-evidence-with-the-model) for topology, first-hit windows and geometric checks in .mesh or JSON assets.

Run `./mw review examples/f40/F40.mesh` to reproduce the left wheel opening defect. On LOD 0 the ray from (1200, 540, 1500) mm along −X first hits LRadiator_wall at X ≈ 424.46 mm. The independent section at Z = 1500 mm measures a 33.895 mm vertical gap. The bonnet and engine deck header edges are about 7 mm apart. A failed seam comparison alone cannot establish that the interior is exposed.

```sh
./mw review FILE [PLAN.json [OUTPUT_DIR]] [--strict] [--lod 0|1|2]
./mw review examples/f40/F40.mesh --lod 1
./mw build examples/f40/F40.mesh
```

The command automatically uses a sibling named like `F40.review.json`. With a sibling, build runs the plan at full detail by default or on all three levels with `--all-lods` and records W406 on failed tests. The command still exports the asset for inspection. Use `review FILE --strict` to exit with status 1 when the verdict is false. Use [doctor](doctor.md) to require coverage and surface the largest independent problems. Command errors such as a misspelled part return a failing exit code. Choose parts retained in every LOD for build plans or use separate files with explicit `review` commands.

The short report includes up to three distinct findings. Open its `report` path for the full metrics, per-view observations and unverified edge list. For each camera the eight largest distinct problem types and parts get marked PNG crops and saved cameras. Red marks rejected pixels and yellow marks a representative ray. Replay a crop using its reported `crop_pixel` coordinates and `view` file.

```sh
./mw pick examples/f40/F40.mesh 32 32 --view out/F40/review-lod0/issue-001.json
./mw render examples/f40/F40.mesh out/arch.png --view out/F40/review-lod0/issue-001.json clay
```

## Choosing expected first hits

Use metres in the plan. A saved camera's crop limits testing to that rectangle. Keep unrelated openings outside the rectangle or explicitly allow them. An odd width puts the center ray exactly on the target. For a single ray use a one-pixel crop. Use separate zones for grazing, low and elevated angles.

```json
{
  "zones": [{
    "name": "Left front arch",
    "view": {
      "position": [1.2,0.54,1.5], "target": [0.94,0.54,1.5],
      "projection": "orthographic", "span": 0.121,
      "width": 121, "crop": [60,60,1,1]
    },
    "allow": ["LForeBrow","LFrontLiner","LFrontTyre*"],
    "related": ["LForeBrow","LFrontLiner"]
  }],
  "guides": {"LForeBrow":"design.py:90 arc() controls the outer opening"},
  "sections": [{
    "plane":"z","at":1.5,"axis":"y",
    "lower":"LFrontLiner","upper":"LForeBrow","max_gap":0.001
  }],
  "seams": [["Bonnet.front","NoseHeader.rear"]]
}
```

- `allow` names the only permitted first hits. Alternatively, `deny` names forbidden parts, such as `["LRadiator*"]`. Use exact identifiers, trailing stars for prefixes and `background` for empty pixels. A selector must match an instance or the background at this LOD. Visible glass is a geometric hit. Set `"through_glass":true` in a zone to test the first opaque layer instead. This skips all transmissive surfaces without computing refraction. An ordinary pick will still select the glass. The inspection uses the same winding and alpha mask rules as picking.
- `min_pixels` filters four-connected regions of a single hit part. The default is one. Region counts include every qualifying region. To bound output the report keeps the first 256 regions and every marked crop.
- `related` names the mating parts. `guides` adds human-editable control or generator locations. Use `.source("design.py:90")` in generated declarations to put that provenance directly into the asset.
- A section intersects the final triangles with the given world plane. Along the measurement axis it subtracts the maximum coordinate of the lower part from the minimum of the upper part. Each result links an SVG section at equal axis scale. Negative values mean projected overlap. Check first hits too, since the extrema can occur at different depths.
- A seam pair uses the existing joint's gap and tolerance, or zero gap for an undeclared joint. The report lists skin sides without a complete full-span seam check. Free edges such as a sill may be intentional.
- Without zones, review automatically scans six orthographic directions. To enable the same heuristic inside a zone use `"scan_gaps":true`. A narrow recess or background between two different, similarly deep foreground parts is a candidate. These leads can include designed vents and can miss subpixel slits. Confirm them with a tight named zone. Candidates alone do not fail a review.

See `docs/review.schema.json` and `examples/f40/F40.review.json` for the format and a multi-angle regression.

## Quality and triangle allocation

Mark temporary geometry with `.quality("blockout")` and simplified internals with `.quality("hidden")`. Exposed instances of either kind fail review. Build checks six directions, including behind transmissive surfaces, and warns with W405. Use `finished` (the default) and `bake` for completed geometry and intended bake sources respectively. The tag is metadata, independent of geometry removal and baking operations. It survives radial instancing, generated parts, JSON reports and GLB node extras. JSON accepts the same strings in a part's `quality` property.

The report's budget list ranks parts with many more triangles than visible pixels in the chosen views. Check all intended angles before reducing geometry. For automatic coarse-level tessellation, opt into `visibility_lod = 512` at asset scope, or `"visibility_lod":512` in JSON. Set 64–1536 pixels for LOD 1. LOD 2 uses half that width with a 64-pixel minimum.

The compiler first builds the ordinary coarse scene, then measures each part's largest visible area over six axis views and four oblique views. Transmitting materials do not occlude internals during allocation. The estimate uses an equal-area disc with a 0.4-pixel chord error target and keeps the most visible copy of each radial pattern. It can reduce sampling on free cylinders, rings, ellipsoids, revolutions, pipes and sweeps, down to 12 global segments. It preserves fixed side counts, dependencies, collision geometry, mounts, sculpted parts, shared skins and LOD 0. The `visibility_lod` check reports before and after triangle counts. The extra passes cost time and a sampled view set cannot guarantee silhouette fidelity at every zoom. Verify the coarse result from the intended cameras.

## Test highlights, contours and assembly contact

A geometric review runs on the compiled LOD, independently of camera visibility. A smooth pair must close across its entire length and satisfy a shading-normal limit in degrees. For the original GT3 RS, save this plan outside the examples directory and run `./mw review examples/gt3rs.mesh out/deck.json out/deck-check`.

```json
{
  "smooth":[{"edges":["upper_shell.rear","tail_deck.front"],"max_angle":1}],
  "no_self_intersections":["upper_shell"]
}
```

Read `edge_coverage` first. Each skin has four named sides. A full-span passing declaration counts as verified for its declared requirements. An explicit sharp join, deliberate positive gap or a listed `free_edges` boundary counts as intentional. A failed side takes precedence. Partial or absent coverage stays unverified. A position-only declaration can pass even if the normals differ. Add `smooth` for a strict shading test and use a patch join to constrain tangents and curvature. A smooth rule requires a complete, zero-design-gap pair without an intentional crease.

By default, the reviewer compares both orientations of undeclared edges with coincident endpoints and measures alignment over the combined breakpoints. Matching pairs appear in `inferred_seams` and remain unverified. Discovery stops after 512 plausible pairs or one million endpoint comparisons and sets `discovery_truncated`. A shading-normal jump above 1° and at least 0.5° above the maximum facet change on an otherwise near-tangent seam (up to 5° facet angle) prompts inspection. Unverified rails that span at least a tenth of the largest model dimension are screened for a possible S bend in the X–Y or Z–Y elevation. The heuristic looks for two consecutive opposing turns of at least 3° each before a corner or a change in horizontal direction. Smooth-shaded triangles that turn more than 10° across a broad edge generate a faceting candidate. The edge length and both perpendicular face heights must each exceed 0.2% of the largest model dimension. Shared meshes are tested once. Separate contact groups and retained thin triangles also generate candidates. Set `"scan_geometry":false` to skip discovery, separate groups and thin triangle leads. This leaves explicit checks active.

For another assembly the following plan illustrates optional checks. Substitute the retained IDs and choose a span with the design intent indicated.

```json
{
  "rails":[{"edge":"side_glass.front","axes":["z","y"],"span":[0.05,0.93],"max_inflections":0,"tolerance_deg":0.05}],
  "contact":[["blade","tab"]],
  "separate":[["barrel","lens"]],
  "free_edges":["sill.left"]
}
```

- A rail test projects the actual boundary into the two named world axes. It counts sign changes between successive significant turns. Consecutive turns smaller than or equal to `tolerance_deg` are ignored. Default span is 0 through 1 in the design domain. A trimmed interruption, collapsed projection or fewer than three sampled points fails the check. The test only sees bends resolved at the selected LOD.
- `contact` and `separate` check **direct** triangle surface contact using the same separating axes and 0.05 mm tolerance as assembly groups. A tangency or penetration counts as contact. A fully enclosed object with no touching surfaces passes separation. Use fit or thickness constraints for enclosure. On contact the full report includes one witness triangle from each part.
- `no_self_intersections` checks named meshes for overlapping triangle pairs that share no vertex. A reported location is the centre of one witness triangle. The same applies to a reported pair contact. This can be expensive on dense meshes.
- The full report stores `geometry_checks` and `issues`, including the authored source and any supplied guide. Up to twelve geometric findings get a crop in the first inspected zone with a nearby visible sample on the affected part. A hidden point has no crop. The reticle marks the nearby pixel. Use `position` for the underlying geometric witness.
- `build FILE --strict` also rejects a failing sibling review plan at any LOD. It preserves the GLBs and diagnostics and reports `failed_reviews`. Ordinary builds continue to warn. Heuristic leads alone never fail a build.

## Keep reference photographs fixed

Add `"reference_plan":"match.json"` to a review plan to test every saved camera against the [matching observations](matching.md), including holdouts. The match path resolves relative to the review plan. Camera and image paths resolve relative to the match file. Calibrate cameras once and leave `fit_camera` false. This pass ignores optimization controls and never adjusts the camera or model. It compares each view's RMS pixel error to `target_px` separately. A failure saves an overlay, gives the residual in `failed_references` and fails strict builds. The full report stores `reference_views`. Re-run the CLI after changing an external reference file. Image content needs supplied landmarks, traced curves or a mask before the compiler can score it.

## Find a component that cuts through the shell

Use a clearance group when surfaces may touch at their mounts but a blade must never pierce the paint. This example compares both mirrored banks against every haunch and the crown.

```json
{
  "clearance_groups": [{
    "name": "fender aero",
    "parts": ["aero_*"],
    "against": ["*haunch*", "upper_shell"],
    "tolerance": 0.00005
  }]
}
```

Every pattern must match a retained instance at the tested LOD. Use `*` to match any substring in clearance group, profile, row profile and access selectors. Overlapping lists deduplicate pairs. Use `"exclude":[["aero_0_1","port_haunch2"]]` only for a deliberate interlock. Each exemption must name one exact pair from opposite lists. At least one pair must remain.

The test prunes disjoint bounds, reuses triangle trees within a review and records the first transverse triangle crossing per failing pair. `position` is a point on the intersection in world metres. `measurement.triangles` gives the two face indices in part order. Follow the source and related part to move or trim the intruding geometry. Inspect the complete `geometry_checks` array for the counts of tested and excluded pairs.

The default tolerance is 0.05 mm. Each witness triangle must extend beyond both sides of the other triangle's plane by more than this tolerance and share an intersection segment longer than the tolerance. This tests transverse piercings. Coplanar or tangent contact, crossings exactly on triangle boundaries, and a fully enclosed part can escape detection. Use `separate` when even tangency is a failure.

## Verify local profile, row curvature and connector access

Use a review plan for both JSON and .mesh sources. The following entries are independent. Distances are in metres, angles in degrees. Choose names unique across these three arrays. Every selector must match at each tested detail level. As in clearance groups, `*` matches any substring.

```json
{
  "profiles": [
    {"name":"Regular caps", "parts":["deck_key_*_crown"], "exclude":["deck_key_56_crown"],
     "axis":"x", "fraction":0.55, "max_roll_deg":0.5, "max_asymmetry":0.0001, "sag":[0.00003,0.001]},
    {"name":"Space bar", "parts":["deck_key_56_crown"],
     "half_span":0.05, "max_roll_deg":0.5, "sag":[-0.002,-0.0001]}
  ],
  "row_profiles": [
    {"name":"Typing arc","frame":"deck_tray","axis":"z",
     "parts":["deck_key_0_crown","deck_key_14_crown","deck_key_28_crown","deck_key_41_crown","deck_key_53_crown"],
     "sag":[0.001,0.004],"max_tangent_deg":1}
  ],
  "access": [
    {"name":"Printer plug","parts":["plinth_io_printer_socket"],"size":[0.012,0.012],
     "depth":0.025,"offset":[0,0,0],"against":["computer_housing","plinth_shell"],"visible":true}
  ]
}
```

- A profile samples the highest Y on the retained triangles at the local origin in XZ, then halfway and fully to either side along X (default) or Z. Choose `half_span` for a fixed distance from the origin or `fraction` for a fraction of half the mesh's span along that axis. Use `exclude` to omit exact matched IDs. A missed station fails. The roll is the signed angle of the chord between the outer samples, limited by absolute value. Asymmetry measures the larger absolute height difference of the two mirrored pairs. Signed sag is mean endpoint height minus centre height. A positive sag is a dish and a negative sag a crown. Set at least one of the three limits. The limits apply inside the part frame, so pitching an assembly leaves its checks unchanged. This test samples the shape only at the five stations.
- A row profile uses one representative part per station. The named frame supplies local X, Y and Z. Three or more distinct origins are sorted along the specified axis (X or Z). The midpoint height is linearly interpolated between adjacent samples, then subtracted from the mean endpoint height. Choose an ordered inclusive sag range. A tangent limit additionally compares each part's forward axis (the selected X or Z) to a three-point quadratic slope in that frame. End stations use the nearest three samples. This catches flat placement with arbitrary row angles.
- Access starts at the part's local top anchor (centre of its +Y bounding face) plus `offset` in the same frame. The rectangular opening uses full X and Z spans. Test the volume swept outward by that opening along +Y to the specified depth. By default all other parts are obstacles. Use `against` to select obstacles and `exclude` to remove exact intended contacts from that set. An empty obstacle set is an error. For an unobstructed view along the same axis set `visible` to true. This extends the envelope beyond the insertion depth and includes opaque and transparent geometry alike. The report gives the nearest blocker, triangle, witness, and clear depth. The algorithm clips triangles against the swept box, ignoring boundary tangency within 0.1 micrometre, and checks enclosure of the start point by solid angle for closed, consistently wound obstacles. Use a smaller rectangle for apertures where a square corner would deliberately intersect a round rim.
- When discovery is enabled, three or more bent parts with the same source (material fallback), over 1° of slope and more than 0.02 mm of absolute sag at 56% span prompt a single `possible_roll` lead. Explicit profile targets are omitted. These are inspection leads and cannot fail the build.

### Read the section plots

Open `geometry_checks[].section_plot.path` or the matching `issues[].measurement.section_plot.path` in `review.json`. Review writes up to 12 SVGs, one per named profile or row rule, prioritizing failed rules. For repeated parts the first failing part in ID order represents its group, otherwise the first passing part does. Check `representative`, `tested` and `failed` before applying a diagnosis to another part. All checks retain their own numerical results, including groups beyond the plot limit.

For boxes, profile lofts, lofts, cylinders and plates with a bend or dish, the purple dashed trace replays the primitive and any earlier modifiers at this LOD. The centre slope is estimated between the two inner sample stations. Up to four automatic `possible_roll` findings also get a section for inspection. Only explicit tests can fail.

Up to eight failed access tests include a section through the witness at fixed local X. The green rectangle shows the swept volume. The blue and red outlines represent the socket and blocking part where they intersect the plane. A socket narrower than the specified mating envelope may be absent from an off-centre cut.

A blue trace shows the measured local section. A profile samples 129 positions for display, with dots marking the five stations used in the test. A row joins its origins and draws the measured tilt in dark ink over the target tangent in green. The dashed chord connects the endpoints. When the rule includes sag, the green band marks the allowed midpoint height. Read millimetres and angles from the labels because the two axes scale independently. Profile `heights_mm` are local to the part. Row `stations` give distance, height, projected tilt, desired angle and full 3D tangent error in the named frame.

## Read validation coverage

Both the summary and full review return `coverage`. Each category records `tested`, `failed` and `state`. Required evidence that could not be collected appears in `unchecked` where supported. The state is `failed` if any tests failed, otherwise `unchecked` when evidence is missing, `passed` when measurements succeeded, or `untested` if no tests ran. Visibility counts explicit allow/deny zones. Automatic gap scans alone never count as a visibility test. Quality counts camera views when provisional geometry is present. A failed view may contain several separate issue regions. Clearance counts tested pairs across groups. Profiles and access count each selected part. Row profiles count each curve. Other categories count their direct checks, including references per view. Geometric evidence is in `geometry_checks`. Use `ok` for the overall verdict. Heuristic leads are separate.

## Inspect likely trouble spots

Run `./mw doctor examples/MacintoshClassic.mesh --plan docs/classic-review/engine.json` for the worked example. The plan deliberately tests the original fixture against tighter design requirements. It checks cap symmetry and dish, the arc through representative key mounts, fruit alignment with the printed name, and a clear insertion path and sightline for a recessed socket. The numerical limits in this example are inspection targets. A single photograph cannot establish exact tolerances.

Doctor also writes up to six `closeups` without any plan. Each row gives the selected part, declaration source when available, a PNG `crop`, and a saved camera `view` for replay in `pick` or `render`. Images use the same material and normal preview as marked review crops. Use `--no-closeups` to skip this step. With `--all-lods`, only LOD 0 generates these additional images.

- `repeat_front` and `repeat_side` show the largest family of at least three instances along the first member's +Z and −X axes. Grouping uses declaration source with material as a fallback. Ties favor more detailed geometry.
- `graphic` frames up to two broad regions of dark ink on untransformed planar top UVs. Padding leaves space for nearby emblems. Use explicit alignment rules to separate body, decoration and print.
- `pocket` looks into up to two named mouths, favoring openings with more nearby part centres. The search uses the inset's projected box, the pocket depth (short half-span for through cuts), and one short half-span outward.

The side view estimates stations from the first member’s local Z coordinates, binned every 0.05 mm. It compares median heights with the endpoint chord and estimates tilt. Three to 32 rows with less than 0.05 mm departure and over 1° tilt yield the `flat_with_tilt` hint. Angled families and row-spanning parts can make this approximation unreliable. Use explicit `row_profiles` for a decision.

For a masked pocket the close-up includes a `witness` with crop-relative coordinates for `pick --stack` and a `draft` plan. This plan tests a single ray where the isolated part was hidden by the most frequent blocker. Review the intended opening before adopting it. A draft is never added to the source automatically.

Repeated groups and populated pockets also save an `isolated` image. `masked_fraction` measures how often another part won the assembled first hit at pixels occupied by the isolated group. `occluder` is the most frequent blocker. Missing isolated pixels give a null fraction. Designed overlaps, assembly covers, glass and the inferred group can all affect this comparison. These images never count as a passed or failed test. Use a first-hit zone or a swept access check for a required opening.

## Verify a design at every detail level

Try `./mw build examples/StudioRadio.mesh --strict --summary` and inspect the [review plan](../examples/StudioRadio.review.json) and [fixed cameras](../examples/StudioRadio.match.json). The same plans apply to JSON and .mesh sources.

| Check | Evidence |
| --- | --- |
| [Reference views](matching.md#use-fixed-views-in-builds) | Per-view RMS and worst anchor, fixed camera and overlay, including a separate validation angle |
| [Bends](direction.md) | Signed rise relative to a named local frame, measured anchors and annotated clay image |
| [Depths](depth.md) | Geometry and visible first hits, oblique camera and section through the sample |
| [Sculpts](profiles.md#local-sculpting) | Count of displaced vertices and peak movement of a named stroke |

Use `"sculpts":[{"part":"strap","stroke":1,"min_vertices":20,"min_displacement":0.002}]` for an explicit minimum on a brush edit. Stroke numbers start at 1. Displacement is in metres. The defaults require at least one moved vertex. A missing stroke is unchecked, and insufficient movement fails. The check measures the stroke at application time. Inspect the final shape separately if later modifiers can change it.

A measured failure gives `state: failed`. Missing evidence for a requested test gives `state: unchecked`. Both count toward `blockers` and prevent a strict build from passing. `failures` and `unchecked` count them separately. An omitted category is untested. The W303 warning reports a stroke with zero movement even if the plan contains no stroke rule. A successful build alone cannot certify untested design intent.

## Optical alignment

Compare geometry with dark ink on the host's local top or with another geometric group. Supply exact instance IDs. The host can be pitched or rotated. The body determines optical weight. Decorative geometry expands the reported whole-mark bounds while leaving the body measurement unchanged.

```json
{
  "alignments":[{
    "name":"Panel signature","host":"face","body":["mark_body"],
    "decoration":["mark_accent"],"ink":[[0.25,0],[1,1]],
    "threshold":0.5,"axis":"z","offset":0,"tolerance":0.00015
  }]
}
```

Use exactly one of `ink` and `against`. For geometry, replace `ink` and `threshold` with `"against":["wordmark"]`. For [ink](graphics.md#attach-a-mark-to-printed-ink), supply normalized UV corners and an optional brightness threshold. Choose local X or Z, default Z. Offset and tolerance use metres. Offset is the desired target centre minus body centre. The signed `error_mm` is the distance to move the body on that axis after allowing the offset. The first eight rules save a face-normal camera and an SVG overlay with body, whole mark and target bounds. The measurement uses final mesh vertices and prepared texture pixels. It does not infer typography or perceptual weight from a photograph.

## Local joins, silhouettes and finish limits

The [LineaBar plan](../examples/LineaBar.review.json) uses three checks alongside contact and clearance. All coordinates in these checks are local to the part. The suffix `_mm` denotes millimetres. They also work inside the native `review(...)` declaration.

```json
{
  "region_contacts": [
    {"part":"ear","host":"bowl","anchor":"start","max_gap_mm":0.1,"max_embed_mm":0.2},
    {"part":"ear","host":"bowl","anchor":"end","max_gap_mm":0.1,"max_embed_mm":0.2}
  ],
  "silhouettes": [
    {"part":"housing","axis":"x","stations_mm":[[141,-74.5,74.5]],"tolerance_mm":1}
  ],
  "finish_limits": [
    {"part":"panel","max_ratio":2,"max_fraction":0.02,"max_roughness_span":0.08,"max_repeat_mm":60,"max_peak_slope":0.15}
  ]
}
```

- **Join** checks a named anchor independently of other contacts. Add `radius_mm` for a 25-point disk in the anchor plane and `min_fraction` (default 1) to set the required supported fraction. A sample must be on or inside the feature within 0.01 mm and meet the host gap and penetration bounds. Penetration uses nearest boundary distance and the winding of the closed host. Check the sample counts and worst witness. A disk approximates the interface. It cannot certify tangent continuity, fusion, or inner-wall clearance. A centre-only check covers just one point.
- **Silhouette** intersects triangles at up to 128 local Y heights. Each row gives the height and the two signed limits along X or Z. Each edge must meet the tolerance, even when total width is correct. Missing sections fail. Use [fit-sections](fit-sections.md) to propose a correction. The LineaBar stations record an approved size baseline. They are not measurements from a calibrated photo.
- **Finish** bounds the fraction of measured area above a UV stretch ratio. The ratio comes from the singular values of the mapping to real triangle coordinates. For metric mappings the declared physical tile dimensions cancel before measurement, so a rectangular brush tile alone does not count as stretching. Unmeasured area is reported. A completely unmeasured surface fails. The optional roughness limit bounds the sampled range of the generated map. Use `max_repeat_mm` to catch uniformly oversized patterns. It bounds the longer of the U and V repeat vectors on every measured triangle. The repeat covers the whole tile, which can contain many grooves. Inspect `repeat_position` for the worst case, including on bevels. Use `max_peak_slope` to bound the sampled tangent normal slope after strength scaling. Run `./mw finish-review` for channel and bridge evidence.

Use `python3 -B scripts/bench_espresso.py` after a release build. It checks the original plan and injects one fault at a time into independent temporary sources. The lower handle's original centre is about 0.94 mm away from the host. Its 1 mm limit catches further displacement. It does not certify a continuous joint. For a fitted joint use the stricter rule above.
