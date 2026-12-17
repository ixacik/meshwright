# Meshwright Walk

Open `out/Setup/Meshwright Walk.app` to explore [LivingRoom.mesh](../examples/LivingRoom.mesh). Walk starts in the living room with the glazed door closed. Walking and flight stay inside. The other rooms, their lights and their reflection captures are unloaded. Restart an already running app to switch entry points.

[Setup.mesh](../examples/Setup.mesh) retains the full flat. Both scenes include [room-layout.mesh](../examples/room-layout.mesh), so edits to the living room carry over. The layout is estimated from phone video. The short landing beyond the front door is inferred. After building, run the following from the project root for a full-flat session.

```sh
MW_WALK_SOURCE="$PWD/examples/Setup.mesh" "out/Setup/Meshwright Walk.app/Contents/MacOS/MeshwrightWalk"
```

Saved changes to the root, included files and referenced textures arrive automatically. The in-app camera stays in place. If furniture moves over the camera, walking mode finds nearby free space. A failed edit leaves the previous scene visible and shows the compiler message.

## Colemak-DH Matrix controls

The app reads the letters sent by the keyboard. This works with Colemak-DH Matrix in your Corne firmware or in macOS. Apply the layout in one place only.

```text
 Q     W     F     P
down   ↑    door  reset
 A     R     S     T
 ←     ↓     →    fly
```

| Key | Action |
| --- | --- |
| Click, Esc | Capture or release the mouse. Switching apps also releases it. |
| B | Stand by the living-room bed facing the white microfiber sheet |
| Hold left click after capture | Aim at nearby bedding to press the pile. Drag to pull up a fold and release to let it settle. |
| Hold right click | Zoom 2.5× with reduced look sensitivity |
| F | In the full flat, face a nearby door and press once to open it or close it. Step clear of its swing to let it finish. |
| W / A / R / S | Forward, left, backward, right |
| Arrow keys | Turn and look up or down |
| Shift, C | Move faster or crouch |
| Q / E | Lower or raise eye height while walking. Descend or ascend in flight. |
| T | Toggle flight and return to the previous walking height |
| 1–5 | Entrance, workstation, window, media wall and dining table |
| 6, 7, 8, 9, 0 | Hall, kitchen, bedroom, bathroom and workout room in the full flat |
| P | Return to the entrance at the default 1.40 m eye height |
| V | Switch between the handheld phone camera and steady inspection |
| G | Toggle submitted geometry, last sampled GPU duration and compiler build time |
| H | Toggle the regular hints |
| Control Command F | Toggle macOS full screen |
| Command R | Restart the local compiler connection |

## Living-room bedding

The sheet, duvet, throw and white pillowcases share `db_frote`. Regenerate the fabric maps with `python3 examples/living/frote.py` and the drape with `python3 examples/living/daybed_fabric.py`. The browser and GLB show the resting folds and material maps. Walk adds curved, tapered strands at close range. The GPU picks a stable sequence of roots on each triangle and uses the room lighting at the roots. The geometry counter excludes the indirect strand draw.

The first click captures the mouse. The next press uses the center of the view within 1.22 m. A local spring grid bends the cloth and its fibers together, with slower recovery for the flattened pile. The sheet stays fitted. The simulation does not move nearby objects or recompute the room lighting bake. The headless probe saves bedside and close-up views and checks compression, lift and recovery. Set `MW_BEDDING_FRAMES=1` to capture the full contact sequence at 60 steps per second.

## Garden rug and oak floor

The living room rug uses the `wool` material. Walk scatters tapered fibers across its horizontal top and rolls them over the 3 mm edge. The browser and GLB use the baked weave and normal maps. The 24 panels and borders use repeats from the overhead photo, including mirrored motifs where the tunnel or laundry covered the design.

The `oak_floor` material uses a 2.12 m by 1.80 m tile. The ten 180 mm courses share the same grain in the color and normal maps. The matte finish reads only the red occlusion channel from the packed board map. Keep the 0.37 end stagger in `oak_phase` synchronized with the generator. Walk uses the paper lamp's visibility bake to shade the grain in its broad reflection.

The PNGs are the build inputs. To regenerate them from the original full-resolution photos with ImageMagick installed, run the following from the project root.

```sh
node examples/living/surfaces.mjs rug /path/to/overhead.jpg
node examples/living/surfaces.mjs oak /path/to/floor.jpg
```

The headless probe saves `Garden.png` at standing height, `Wool.png` at the near binding and `Oak.png` facing the floor lamp.

## Media wall finishes

Run `python3 examples/living/finishes.py` with NumPy, SciPy and Pillow to regenerate the normal and roughness maps for the molded purifier shell, cabinet lacquer, painted boards and rolled plaster, plus the lamp's paper emission map. The shell shares the wrap used by the printed logo. The TV wall repeats the roller pattern horizontally, keeping the transparent corners of the cutaway mask outside the front face. The cabinet uses a 360 mm tile.

Compare `Finishes.png` at an angle with `Purifier.png` from the front. Look for a moving, soft highlight on the housing, a faint reflection in the lacquer and texture on the wall under the lamp. Check `Media.png` at room scale.

```sh
MW_PROBE_VIEWS=Finishes,Purifier,Media ./mw walk --probe out/LivingRoom/finishes 1920
```

## Local build

Use macOS 14 or newer with a Metal device, an Xcode Swift toolchain, Node 18+ and the usual Meshwright Rust dependencies. Run these commands at the root of the checkout.

```sh
./mw walk --build-only
./mw walk --probe out/LivingRoom/metal 1920
sh viewer/walk/test-live.sh
```

The first command creates an ad hoc signed app. The second builds and runs a headless GPU check across the camera presets with zoom, room boundaries and the closed entrance. Run `MW_WALK_SOURCE="$PWD/examples/Setup.mesh" ./mw walk --probe out/Setup/metal 1920` to test the seven door swings and connected walking routes. The last runs a regression on an isolated copy of the room, introduces an incomplete include, adds a new prop, changes its material and compares frames. A bare `./mw walk` builds and opens the window. The bundle records the local Node and project paths. Rebuild if either moves or if the Swift sources change. Reopen for changes to Room.metal, Camera.metal or Storm.metal. Room edits need no restart.

## Live rendering and performance

The app starts a private local Node process using the browser's `watch` and `packet` functions. It works with the browser closed. Each subscriber has its own persistent compiler worker. When a file changes the worker evaluates the source, then sends a delta. A serial background loader validates the buffers and reuses GPU textures and unchanged material groups. The main thread swaps in the complete revision. A new revision also updates shadow maps and room reflections. The G overlay's build time excludes file polling, GPU upload and the first frame. The regression logs total time from the saved edit to offscreen GPU completion.

The native path keeps full source detail, packs vertices into 40 bytes, uses 16-bit indices where possible and culls material groups outside each camera frustum. The phone camera targets 60 Hz in the foreground and 15 Hz in the background. The steady camera targets the display refresh rate up to 120 Hz, with two frames in flight and a display budget of 8,294,400 pixels. Walk plays authored `.spin(rpm)` motion automatically. The pedestal fan in `examples/living/media.mesh` turns at 12 RPM. Its five blades follow the hub while the guards stay fixed. In steady mode, once the view settles, GPU drawing can pause if neither the wet glass nor a spinning part is in view. Lightning wakes the renderer even if the camera faces away from the window. GPU timings exclude presentation and input latency.

For future edits, use `./mw team examples/Setup.mesh` to check section budgets and `./mw check examples/LivingRoom.mesh --summary` for the isolated room. Reuse shared materials and repeated parts. Monitor the submitted triangle counts in each camera and check GPU times on the target device. Walk collision uses wall limits, a circle for the table and simple footprints for the main furniture. Add new substantial obstacles in `WalkFloor` when needed. Lighting, reflection bounds, presets and collision are specific to this flat. The seven leaves are keyed by assembly prefix in `viewer/walk/Doors.swift`. Keep hinge coordinates and starting angles in sync with `examples/setup/door.mesh` and `examples/flat/hall.mesh`. Edits retain the player and current door state. The browser and GLB show the authored poses.

For external engines with meshopt and Basis support, use the [packed export](export.md) pipeline. It produces three geometry and texture levels for distribution. The live feed reads source directly, so no codec conversion runs during an edit.

```sh
./mw build examples/Setup.mesh --strict --summary --texture-lod --meshopt --ktx2
```

On supported hardware MetalFX temporal scaling combines jittered linear HDR color, depth and motion vectors into the display image. The renderer uses full input resolution through 2.5 megapixels, 82% on each axis through five megapixels and 70% above that. Native resolution with temporal antialiasing is the fallback. Set `MW_NATIVE_RESOLUTION=1` to test that path.

## Camera and close-up checks

The window starts in **Phone** mode. Press **V** to switch to **Steady** for a wider inspection view, or launch with `MW_PHONE=0`. The current position, aim, zoom and room state carry over. The steady view keeps the basic light meter and lens effects.

Phone mode uses a 54° vertical field of view before stabilization crop. The camera follows your turns with a short delay, rolls into pans and picks up a little motion from each step. Flight removes the step motion. The contact ray follows the camera. In dim light the shutter stays open longer, focus settles more slowly and shadow detail loses color. Fast pans skew verticals slightly as the sensor reads down the frame. Bright sources add glare. Fine grain updates at 30 Hz and color noise changes more slowly.

The standard headless views use Steady for reproducibility. Set `MW_PHONE=1` for handheld stills. To capture an eight-second walk from the entrance toward the desk and turn to the lamp, run the following after building. Set `MW_PHONE=0` for a steady comparison along the same route.

```sh
MW_NO_LIGHTNING=1 MW_PHONE_FRAMES=1 MW_PROBE_VIEWS=Entrance \
  "out/Setup/Meshwright Walk.app/Contents/MacOS/MeshwrightWalk" --probe target/phone-walk 1920
```

Walk meters a 16 × 16 grid of the linear light image. The center carries more weight for exposure and focus. Dark pixels and bright displays contribute less to white balance. The camera resets on cuts and holds the exposure through lightning. Lens blur, shutter motion, highlight compression and noise run after temporal reconstruction so the history stays in linear light.

Use `MW_PROBE_VIEWS=Purifier,Media,Evening` with the headless probe to check the fins at 2.5×, the cabinet and the room together. Check the lettering and dark grille during movement with `MW_PHONE_FRAMES=1 MW_PROBE_VIEWS=Purifier`. The latter writes 151 frames at 30 samples per second. Turn lightning off with `MW_NO_LIGHTNING=1` when comparing frames for flicker.

## Storm at the living-room window

Press **3** and look up at the three upper panes. Hold the right mouse button to inspect the drops. Walk shows occasional bright flashes. Set `MW_NO_LIGHTNING=1` before launch to keep the rain without flashes. `MW_BLACKOUT=1` removes both. The storm runs in Walk for LivingRoom and Setup. Studio previews and the GLB retain the static window material.

`Storm.swift` advances the beads at 60 steps per second while the panes are in view. A moving bead picks up water, leaves a thin film and sheds smaller beads. `Storm.metal` uses the height of the water on the outer face of the glass to bend the view of the clouds and rain and reflect the room. Keep its 2.304 × 0.576 m wet area aligned with the exposed glass in `examples/living/window.mesh`. The simulation approximates contact-line pinning and drag. It pauses out of view with a short catch-up on return.

Between strikes, two simulated streetlights below the sill catch the wet edges of the drops. The living-room camera meters 1.6 stops darker to preserve the night sky. The first strike starts at three seconds on the storm clock. Later strikes come 12 to 28 seconds apart. A shared pulse drives the bolt, the sky and a shadow map through the window opening. The dominant light direction stays fixed as the bolt moves between strikes. The pleated shade diffuses the flash. Static room captures and the indirect grid stay at their evening levels.

The probe saves `Rain.png` up close, `Storm.png` and `Lightning.png` facing the panes, and `Flash.png` and `DeskFlash.png` to compare with the Window and Desk views. To capture the first five seconds at 30 fps, run the following after building.

```sh
MW_PROBE_VIEWS=Rain,Lightning,Flash MW_STORM_FRAMES=1 \
  "out/Setup/Meshwright Walk.app/Contents/MacOS/MeshwrightWalk" --probe target/storm-frames 1600
```

## Lighting

The living room starts in evening light. The rear desk strip and monitor ring cast amber light on the wall. The paper floor lamp and angled reading lamp light the opposite side. The monitor shows the Liberty model and the laptop shows a code editor. The TV, iPad, phone and ceiling fixture stay off. The web viewer uses studio lighting for inspection. Use Walk or the headless probe to see the room lighting. The probe saves a wide view across the dining table as `Evening.png`.

The walkthrough uses the flat's emissive materials. The visible lights, reflections and diffuse transport share the relative intensity settings in `WalkBatch.litMaterial`. The renderer finds the main fixtures by part name and updates their positions from the geometry bounds on each edit. When adding a fixture, keep its material, part names, dimensions and emission direction in sync with `fixtures` in `Renderer.swift`. Small emissive details also contribute through the diffuse grid. Very small details can be missed by the finite ray samples.

The two computer screens use static images. Regenerate both from the repository root with `node examples/living/screens.mjs` and librsvg installed. The script renders Liberty twice and lays out the first 30 lines of `examples/motor.mesh`. Walk samples the average linear color of each screen map when the scene loads or changes. Each panel casts light and shadows like a disk of the same area, facing along the panel's local +Y axis. Reflections show the image itself. Check `Desk.png`, `Laptop.png` and `Media.png` in the headless probe.

On a scene edit the GPU integrates the rear desk strip and monitor ring against the wall, traces visibility to the paper shade and reading lamp on eight surfaces, then solves three diffuse bounces in a 60 × 34 × 42 directional grid with roughly 8 cm spacing. Full-flat mode uses a 64 × 18 × 66 grid over the entire apartment. The reading light follows the axis from the shade collar to the diffuser. With fragment ray tracing, nearby static objects sample visibility at three heights on the paper shade. The projected strip contribution stays fixed while visibility samples move, so a clear line of sight gives steady light. This transitions to shadow maps between 1.05 and 1.55 m. Other receivers use shadow maps with a filter that widens with emitter size and blocker distance. A separate depth array tracks moving doors. The grid and secondary rays use static geometry, so moving objects and doors can disagree with their reflections and bounced light.

The Metal compute shaders sample 64 rays per grid cell per bounce. A separate pass smooths the bounced light along each of the eight surfaces and stores it in a 96 × 64 texture per surface. Camera and reflection rays share this result. Direct lighting and contact shadows retain their own detail. The paper lamp uses 48 samples across the height and visible arc of its shade. The bake stores the weighted sum of visible light directions and the total weight for each receiver. Walk uses each pixel's normal to shade the surface and estimates the highlight width from the spread of those directions. All three paper sections share one emission map whose linear average modulates the lamp power. Bloom uses a soft luminance threshold and two cubic filters in linear HDR before temporal reconstruction.

Check `Ceiling.png` for colored spots above the window and in the glass. Check `Lantern.png` for a checkerboard above the paper shade and blocky halos on the adjacent fan. Both are part of the headless probe.

On devices supporting ray tracing in fragment shaders, smooth materials below 0.19 roughness trace the reflected scene from the current viewpoint. Thin glass uses the authored index of refraction and thickness to estimate the ray displacement. It blends with raster transmission to preserve overlapping layers. As roughness increases from 0.33 to 0.77, reflected light fades from the room capture to the local irradiance field. This prevents sharp screen reflections on matte plastic. The renderer uses a single living-room capture at 640 pixels per face or six local captures at 320 pixels per face for the full flat. The G overlay shows the active rendering mode.

Use the following diagnostic runs after building. The blackout frames should have zero RGB across the entire image. The other runs isolate the reflection and direct-light paths.

```sh
app="out/Setup/Meshwright Walk.app/Contents/MacOS/MeshwrightWalk"
MW_BLACKOUT=1 "$app" --probe target/blackout 640
MW_NO_REFLECTION_RT=1 "$app" --probe target/captures 960
MW_NO_RT=1 "$app" --probe target/direct 960
```

The walkthrough is a real-time approximation. The [Cycles lighting script](../examples/setup/render.py) reads `out/LivingRoom/model.glb` and writes stills beside it. It uses the same emitters and relative intensities with path-traced light transport.
