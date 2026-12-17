# Meshwright Viewer

## Share the live model before the first edit

Pick the source paths you will actually edit and register them once, in tab order. The source files do not need to exist yet. A recent Rust toolchain, Node.js 18+ and a browser with WebGL 2 are enough. The launcher builds the release compiler as needed. There is no npm install.

```sh
./mw preview examples/Project.mesh examples/Wheel.mesh
```

**Send the complete `viewer` URL from the JSON immediately.** Use a normal clickable HTTP link in chat. Keep its random path, port and trailing slash. The `server` field alone leads to no review. The page waits for a missing source. The first successful save shows the model. Save an early silhouette, then add the parts in small working edits so the user can follow along.

For a quick trial, register `./mw preview examples/Trial.mesh`, open the link, then save a copy of `examples/motor.mesh` as `examples/Trial.mesh`. Orbit to the shaft, change the radius in the copy and save again. Keeping the copy beside the original preserves the relative include and texture paths.

| Command | Result |
| --- | --- |
| `./mw preview FILE...` | Start or reuse a background server, register tabs and print a new review URL. |
| `./mw view FILE...` or `./mw open FILE...` | Browser preview aliases in the launcher. |
| `./mw live [FILE...]` | Start a foreground server if none is running. With files, also print a review URL. Without files, use an existing URL or register one from another terminal. |
| `./mw live --restart` | Restart the server in the foreground. Refresh existing links to load updated viewer code. |
| `./mw live --stop` | Stop the server for this checkout and port. |

The default address is `127.0.0.1:43127`. To use another port, set `MW_PORT` consistently, including when stopping or restarting. Access is local to the computer running the server. Share the GLBs with anyone on another machine. Treat the full URL as private. It grants access to the registered models, source labels and diagnostics. The browser has no file editing endpoint.

The server keeps registration files under `target/live/`. Hidden browser tabs release their live connection after the model loads. Returning to a tab restores live updates and keeps its camera. Closing the last connected tab releases its compiler after a short grace period. A background server exits after an hour without streams or requests. Run `./mw live` in the same checkout and on the same port to revive old links. After clearing `target/`, register the files again. If the launcher reports an older server, restart it. If a sandbox prevents listening on loopback, start `./mw live` from a local terminal and use the registered URL. Tell the user when a link could not be verified.

## What changes live

- Use `.mesh` or asset JSON for authoring. The selected tab watches the source, includes, referenced maps, its sibling `.review.json` and the compiler binary. Editing an external generator only affects the preview after it rewrites a watched file.
- The compiler validates the selected LOD on each update and can reuse unaffected geometry and maps. Connected browsers receive revision events and fetch changed resource blocks. A missed revision triggers a full snapshot. The user keeps the camera and selected or isolated part across edits when the name survives. Keep part names stable.
- A failed save shows an error over the last successful model. Correct the file and save again. No reload is needed. A deleted source returns to Waiting. If a large size change moves the model off screen, press F.
- Existing build folders select `model.glb`. Each Meshwright GLB occupies one tab and reloads when replaced. It shows the detail level in that file. The LOD selector and exterior audit require source tabs.
- The inspector shows the compile time, bytes received, reused instances and blocks transferred when available. Its save-to-frame estimate uses recent file timestamps and the next browser frame after drawing. Background tabs, edits to dependencies and browser scheduling can affect the estimate.

## Browser controls

| Action | Control |
| --- | --- |
| Orbit | Drag. For two-finger orbit, press I and set **Navigation → Scroll** to **Orbit**. |
| Pan | Shift-drag, Alt/Option-drag, right or middle drag, or Shift/Option-scroll. |
| Zoom around the orbit center | Scroll vertically, pinch, or use + and −. The model or isolated part stays centered from 0.25× to 8×. Deliberate pan is preserved. Press F to recenter. |
| Frame the model | F fits the current view. R returns to the three-quarter angle. Choose a standard angle from the menu. |
| Switch models | Click a tab or press Left or Right. Each tab keeps its camera. |
| Inspect | Click a part. Press I to search by part or material and see source, quality and triangle count. |
| Isolate | Double-click a part. Double-click again or press Escape to return. |
| Change projection or detail | In the inspector choose Orthographic or Perspective and, for sources, LOD 0, 1 or 2. |
| Animate | Select **Play motion** to animate spin, [hinges](composition.md) and [slides](assembly.md). Hinges and slides cycle between their endpoints. **Stop motion** restores the static pose. Photography pauses playback. |
| Save a frame | The camera button downloads the current 3D canvas as PNG. Wait for refinement to finish for a settled frame. |

**Navigation** defaults to **Zoom** for all vertical wheel events, including fractional pixel deltas from macOS scrolling utilities. Start with **Zoom speed** at 25–50% if the utility amplifies scroll input. The range is 10–200%. **Reverse wheel zoom** flips the direction. The browser remembers these preferences. Excess motion from large bursts is discarded immediately.

**Copy view** captures the tab, LOD, camera, selected part, isolation, mode, pass and lighting settings in the URL fragment. Paste that link into chat to let another local browser or the agent inspect the same angle on the latest revision. **Copy details** adds the model, part, material and source label. Use **Pin** to save a note and view in this browser for this review. A removed part is marked unresolved. Custom HDR files, photo overlays and notes are local and do not travel with a copied link. Save a PNG to preserve the drawn revision. The separate photo overlay and UI are excluded from the PNG.

### Inspect alignment and shape

Select a part and choose **Measure**, or open **Inspector → Inspection**. Stop motion first.

- **Bounds** draws the selected part’s local box and projected centre lines in blue. Choose **Set datum** to hold a part in green, then select another. Read their centre distance and signed world offsets in millimetres. These are geometric centres of the bounds. Use the ruler for visible edges or an asymmetric badge.
- **Ruler** measures surface points on the active detail level. Click A and B for their distance and world offsets. Click C to see the A–C chord and B’s perpendicular distance from its line. For a profile, pick the two ends and midpoint in A, B, C order along the same section. The next click starts over. Picks use the selected mesh’s triangles and can differ from a visible texture cutout. **Curvature** opens the screen-space surface pass.
- **Compare revisions → Capture** freezes the current rendered frame. Drag the divider or use its arrow keys after an edit. Picks and guides always use the live model. Changing the camera or viewport hides the comparison until you choose **Match view** and restore the original viewport size. **Clear** releases the image. One capture is kept in memory per browser page.

### Turn a pick into a test

In **Review tests**, click a surface and choose **Must see**. This records the original pixel ray, even when you orbit afterwards. A **Pin** made on a surface remembers the ray too. Pick an isolated part to test whether it stays visible after the surrounding assembly returns. For a crossing test, **Set datum**, select a different part and choose **Must stay clear**. These checks use [first hits and transverse intersections](review.md). A single ray covers one location and a crossing test allows tangency.

**Export plan** downloads the current tab’s draft. Save it next to the source as `NAME.review.json`, merging its arrays if a plan already exists. The browser never overwrites the source or its plan. Drafts clear on reload. Choose **Review exterior** on the source tab to run the saved tests. Open a finding to inspect its location, source and related parts in context. Red marks the primary part, blue marks related parts, and sampled profiles appear in green. Use **Only affected** to hide surrounding geometry. Pin a finding to reopen its original evidence after an edit and rerun review for the latest result. Use the CLI for the full list if the browser reaches its 128-finding limit.

## Inspect a finish

Select a highlight on a live source model. Open **I → Try an edit** to see the material, nominal brush pitch and depth when available, tile size, sampled roughness range, peak slope and warnings. Compare **Albedo**, **Roughness**, **Normals**, **UV** and **Gloss black** without moving the camera. **Realtime** restores the lit view.

Choose **Try edit** on the selection bar or **Find controls** in the inspector to trace the material declaration and up to six direct inputs. This works even if no editable geometry controls are found. **Copy details** includes the selected finish and latest source result. Map statistics cover the material as exported. Use [finish-review](finishes.md#trace-a-visible-finish) to inspect a pixel alongside Blender overrides.

## Try a parameter edit

Use `./mw preview examples/CoachworkStudy.mesh`. Select `outlet_wall` in the view or the inspector's part list. Click **Try edit** in the selection bar, or open **I → Try an edit → Find controls**. This option is available for a successfully loaded source revision. If it is missing with a source selected, restart the preview server and refresh the browser.

1. Choose `vent`. The control list shows traced root parameters and their saved values. A probe reports movement at existing vertex indices or, when topology changes, the shift of the bounding box. Some formulas live in an include or external generator and have no editable root parameter.
2. Drag the slider or enter `0.11` in **Value**. The allowed range limits exploration. The geometry can still fail within that range. Expand **Protect parts** and select `window_cover` to require its placement and geometry to stay fixed.
3. Choose **Preview edit**. Check the scalar diff, changed parts, review status and fit failures. Click the comparison sheet to enlarge it. Rows show the proposal, saved model and pixel differences with matching cameras. The live model stays on the saved revision. Try `0.19` for an example of a rejected edit.
4. Use **Cancel** to discard the trial. A new selection, build or tab also clears it. An unblocked full-detail result offers **Copy prepare command**. Inspect and run it from the checkout to prepare a separate history receipt. This does not apply the change. The viewer has no source write endpoint.

For a direct edit, choose the control and protected parts first, then click **Drag in view**. Drag the green handle at the selected part’s centre along the arrow and release to preview. For the vent, moving right in Front view increases its value. **Esc** cancels the gesture. Orbiting or changing the camera also disarms it. Normal orbit controls remain available elsewhere on the canvas.

The handle projects a small change in the selected control onto the current camera. It estimates the new value from the saved model, snaps to probe increments and stays inside the displayed range. Its position is approximate on nonlinear surfaces. Release runs one fresh compilation. If the centre stays still, moves mainly in depth or falls outside the view, change the view or use **Value**.

**Review on save** and manual reviews keep a separate comparison history for each tab and detail level during the browser session. **Finding groups** counts failures, sampled issues and physical leads by their identifying parts, kinds and zones. Several pixel islands can belong to one group. Select a current issue to inspect the witness. **Previous findings** lists groups missing from the latest review.

- **New** and **Persistent** compare two reviewed revisions. **First seen** means the earlier report was incomplete for that category.
- **Resolved** means a previously reported test group disappeared from a comparable report. Inspect any change to the set of tests before concluding a repair succeeded. Disappearing advisory leads are labelled **No longer listed**.
- **Unconfirmed** covers missing findings when the scan or result list was truncated, tests went unchecked or measured coverage fell. Changing a sibling review or match plan resets the baseline.

### Record an intentional contact

Choose **Acknowledge with reason** beneath an eligible physical lead. Enter a short explanation, such as “The threaded insert intentionally overlaps this sleeve.” Expand **Acknowledged physical leads** to read the reason, inspect the original witness, or **Reopen lead**. Counts, declared failures, strict builds and the source stay unchanged.

These notes live in this browser for this preview URL and model tab. They match only the same detail level, named parts, geometry buffers, authored world poses, motion settings and reported measurements. A change to that evidence makes the lead active again. Restoring the exact evidence can restore the note. Only contact, gap and enclosure groups with complete pair identities are eligible. Truncated groups, unidentified peers and declared checks cannot be acknowledged.

## Look development and checks

**Realtime** uses WebGL 2 for metallic-roughness shading, normal maps, clearcoat, anisotropy, sheen, emission, shadows, screen-space ambient occlusion and tone mapping. It filters the panorama for six GGX roughness levels, concentrated near the sharp end of the range, on the GPU when you change environments. A separate lookup table accounts for view angle and roughness. The roughest level also supplies diffuse irradiance. Rotation and camera movement reuse the filtered lighting.

The viewer filters textures at up to 8× anisotropy when supported. It uses half-float render targets when available and 8-bit targets otherwise. Normal variation across a pixel softens tiny highlights. Floor shadows soften with caster height. Realtime smooths high-contrast edges during motion and accumulates eight samples at rest before converting to sRGB. Design uses four samples. Glass uses screen-space refraction with a thickness and tint approximation. Offscreen objects and multiple glass layers can differ from a production renderer.

### Comparing finishes

Open `./mw preview examples/Calibration.mesh examples/materials.mesh`. The two rows of labelled spheres and collars expose eight finishes to identical lighting. Inspect chrome for the shape of the lights, rubber for diffuse shading, and the two oak samples for the effect of varnish. Rotate the environment at a fixed camera angle to check the highlight width and grain direction. Switch to **Design** to inspect the underlying texture channels.

**Studio HDR** and **Loft HDR** use the bundled [Poly Haven panoramas](../viewer/web/light/README.md) with calibrated exposure. They work offline. The original procedural room remains under **Classic studio** alongside Daylight and Night. **Load HDR** accepts a local equirectangular Radiance RGBE `.hdr` panorama with `-Y +X` orientation up to 16 megapixels, subject to GPU limits. The custom panorama keeps its original exposure.

- **Key light** changes the directional light while leaving the environment intact. Set it to zero to isolate reflections and indirect illumination.
- **Light radius** changes the angular size of the key, in radians displayed as degrees. A larger source broadens direct highlights and softens distant shadows. Zero preserves the base and coat lobes subject to pixel filtering.
- **Occlusion** adjusts the screen-space contact shading and floor contact pass. Geometry under overhangs casts a tighter floor shadow than elevated parts. The screen-space estimate can miss off-screen neighbors.
- **Rotation** turns the environment and key together. **Exposure** adjusts the displayed result between −16 and +16 EV. **Reset** restores all lighting controls. Copied links and pinned views include the controls.

### Align a reference

Choose **Geometry → Save Cycles camera** for a [Blender render](blender.md#match-the-live-viewport) using the current framing. This exports the viewport as a bridge-specific camera file. It leaves the model and the Blender scene unchanged.

Use **Load view** with a camera JSON from `./mw save-view`, `./mw fit-camera` or a review crop to repeat framing, including an off-center crop. The CPU and browser renderers use different lighting models.

1. Choose **Overlay photo**. In the reference panel choose **Photo** to drag the image. Adjust scale, roll and opacity. **Reset alignment** returns it to the center and keeps the marks attached.
2. Switch to **Model** to orbit or select a part. Choose **Landmarks**, enter an anchor such as `body.center` and click its location in the photograph. Drag a numbered point to reposition it. Select a row to update its anchor or delete it. Escape returns to model control.
3. **Camera JSON** saves the current pose and full-frame landmark pixels. **Aligned PNG** exports the matching square image without markers. For [camera fitting](camera.md), use a perspective view and at least four landmarks spread across the image and in depth. Reloading a camera sets its pose. The editable photo and points stay in this browser session per tab and are cleared on page reload.
4. Use **Trace photo** for curves, world coordinates, and [multi-view fitting](matching.md).

**Design** provides clay, zebra, curvature, seams, gloss black, a three-axis section slider, normals, wireframe, a UV checker, lightmap UVs (gray where absent), individual material channels, part IDs and silhouette. Rotate the light while viewing zebra stripes. The curvature colors estimate normal change on screen. The Seams pass outlines visible part boundaries. For measurements, inspect the declared joins under Checks or run `./mw inspect FILE --seam A.right B.left`.

**Last edit** in the inspector lists changes relative to the last successfully displayed model at the same detail level. Click a changed part to frame it in the assembly. Removed parts remain in the list for reference. Playback and changing detail level do not count as geometry edits.

Enable **Review on save** in Checks to run a review after saves settle for 450 ms. The setting is per source tab. Reviews run one at a time and the viewer discards stale results. Keep it off for the lightest edit loop. Both manual and automatic review include declared fits and [dimension contracts](observe.md), plus advisory physical leads in groups of eight. Groups involving a part in the last edit appear first when that part is the representative or one of the recorded examples. The viewer can show up to 128 groups and marks partial scans. Click a finding to inspect support and related geometry. A possible overhang can be intentional. Declare a seat when contact is required.

Use **Review exterior** on a successful source revision to inspect its current LOD. It uses the same visibility tests as [`./mw review FILE --physical`](review.md). Click an issue to load its camera and select the hit part when available. Without a plan, narrow visible openings are leads to investigate. Add expected first hits and measured gaps in a sibling review plan for explicit tests. Run the CLI for persistent issue crops, section diagrams, cameras and the full report.

**Photography** progressively accumulates 64 samples once movement stops. It rasterizes the first hit and traces up to two secondary bounces through opaque geometry for diffuse and glossy lighting. Secondary hits use a simplified diffuse material. The viewer falls back to progressive raster sampling if there are no eligible triangles, more than 1.2 million opaque triangles, or the ray structure cannot be built or uploaded. Isolate a part or choose a coarser LOD to reduce the load. Check final appearance in the target renderer.

## Share the finished model

Build and check every LOD and inspect the sheet and report. Share the original live URL so the user keeps the same camera and pins. For an existing build, pass each folder or GLB in the desired tab order.

```sh
./mw build examples/motor.mesh
./mw build examples/tank.json
./mw preview out/Relay132 out/Aster
```

Use the complete HTTP link from the `viewer` field. For a portable copy, share the individual GLBs with embedded textures. To compare detail levels side by side, run `./mw preview out/Relay132/model.glb out/Relay132/lod1.glb out/Relay132/lod2.glb`.

## Study the form

Open the [Studio Radio](../examples/StudioRadio.mesh) with `./mw preview examples/StudioRadio.mesh`. Press **I** to open the inspector.

- In **Form study**, select a sculpt stroke and press **Focus** for an isolated oblique clay view. **Show moved vertices** marks up to 64 samples, including the largest displacement. These markers show stroke-time coordinates and can appear through the surface. The two **Before and after** plots compare local sections at the same scale. The displayed peak and vertex count use all moved vertices.
- Use **Sweep light** to move a reflection over gloss black, or **Clay** to inspect the shape without material detail. Switch to Realtime for its finish.
- **Section** clips along X, Y or Z. Flip the retained side and move the bottom slider. The profile uses triangle intersections at that station. Isolation narrows the slider range. **Pin section** keeps a copy in amber for comparisons with the current teal section along the same axis. Compare revisions at the same reported coordinate. The pin lasts for this tab until cleared or reloaded.
- Use [Build comparison](matching.md#use-fixed-views-in-builds) to capture aligned reference views. **Checks → Review exterior** shows test coverage for this revision and detail level. Expand a direction, reference or depth result to open the camera or enlarge an image. Sculpt results report actual movement. The browser limits embedded review imagery to 12 MiB. The CLI writes all evidence to the review directory.

## Local geometry upload costs

For a compatible geometry delta the viewer copies unchanged runs into a new WebGL buffer and uploads the remaining bytes. This keeps the displayed buffers available until the new frame succeeds. Revisions skipped by the browser fall back to a full snapshot. Small runs, shifted index values and heavily fragmented edits can still require full uploads.

The timing panel distinguishes transferred bytes from geometry bytes uploaded by the CPU. The latter excludes textures, GPU-local copies, allocation and later wireframe generation. Compare the save-to-frame measurement separately. Run `node --test viewer/web/pages.test.mjs` to compare incremental buffer contents with a full upload.
