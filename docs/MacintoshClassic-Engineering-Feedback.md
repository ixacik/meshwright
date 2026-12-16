# Meshwright after the Macintosh Classic

**7.5/10 overall.** I would use it again. I could make and revise a convincing product very quickly. My least reliable decision was deciding when to stop. I reviewed the keyboard from above and the complete scene from three quarters. The user caught errors with four simple close-ups.

| What I used | Rating | What mattered in practice |
|---|---:|---|
| First shape and iteration | 9/10 | A stable URL before the file existed, fast feedback, and a last good model after parse errors. |
| Solid modeling and repetition | 9/10 | A small number of named pockets, profiles and components described the enclosure, CRT, keyboard and connectors. Millimetres made physical proportions easy to reason about. |
| Freeform editing and graphics | 7/10 | The geometry was expressive. I still coordinated separate generators, an atlas, SVG typography and independent geometry by hand. |
| Finding the source of a problem | 7/10 | Pick and named instances worked well. A generated key still sent me through a template, an anonymous layout row and a Python script to find the cause. |
| Confidence before delivery | 5/10 | Compile success was clear. It was easy to miss that the relationships I cared about were untested. |
| Presentation | 8/10 | Native studio previews were useful. I moved to a separate headless renderer to control the backdrop, individual softboxes, material grain and focus for the final still. |

## Engine follow-up

Use [doctor](doctor.md) with the [independent acceptance plan](classic-review/engine.json) for the current engine. The original source and normal build remain unchanged. The command below intentionally returns 1. It produces measured failures for all four defects on each level, including the regular and wide caps as separate groups.

```sh
./mw doctor examples/MacintoshClassic.mesh --plan docs/classic-review/engine.json --all-lods --out target/doctor-exercise
```

A fresh agent ran an exploratory review without the diagnosis or plan. It reported the sideways tilt, nearly linear rows, masked rear hardware and slightly high lettering in about 95 seconds. It left the intended curvature and plug clearance unresolved. A separate CRT faceting hint could not be confirmed visually. No external modeling script was required. This was one inspection trial. It did not measure a full redesign or the time to user approval. The trial led to discovery-only status, matching issue and file numbers, an overview camera and reporting how many instances a repeated defect affects.

The following measurements used 20 changes of each type in the [17-instance benchmark](../scripts/bench_agent.py) on this checkout. Times are p50 / p95 in milliseconds. Fresh runs use two processes for rendering and doctor. The warm session also includes changed-part inspection. These workloads and the original full-size scene differ in cost.

| Edit | First PNG | Warm complete | Fresh render and review | Response bytes |
|---|---:|---:|---:|---:|
| Housing position | 2.97 / 3.8 | 49.59 / 57.89 | 84.42 / 119.07 | 3907 / 4223 |
| Key width | 3.31 / 4.78 | 48.91 / 64.54 | 84.89 / 91.02 | 3879 / 4195 |
| Type size | 3.84 / 6.95 | 50.55 / 62.35 | 86.55 / 110.65 | 4098 / 4428 |

The benchmark verifies PNG bytes, camera observations, geometric checks, coverage and verdicts against clean recompilation. The worker reuses unchanged meshes, textures and pairwise triangle tests. It checks all first hits and swept openings again on every review.

## Reproduce the misses

Run `python3 docs/classic-review/check.py` with the release executable present. It builds [the original model](../examples/MacintoshClassic.mesh) in `target/classic-review`, renders four fixed cameras and tests three LODs. **Exit 1 is expected on the original.** Open `classic.json` and the four PNGs. The [review plan](classic-review/ports.json) stays separate from the model so it can reproduce the baseline without changing normal builds. The [probe](classic-review/check.py) reads unpacked Meshwright GLBs and assumes the original instance names and key frames. It is an experiment for this asset.

The original report had 22 pocket records, one contact group, **zero explicit fits** and no sibling review plan. I reported zero failed fits without saying that zero had run. A single connected group is also compatible with substantial interpenetration. These numbers must be explained together.

### 1. Separate cap shape from cap orientation

[The key component](../examples/classic/keyboard.mesh) uses a whole-solid X bend to dish the top. [The warp implementation](../src/modifiers.rs) holds the start tangent fixed and accumulates the angle across the interval. This is sensible for wrapping a strip. I accidentally rotated the middle of the cap and bent its mounting surface. [The generator](../examples/classic/legends.py) varied the angle by width and reversed the spacebar bend. Changing the keyboard's overall incline would leave this defect intact.

| Key | Local X samples | Right minus left | Cross-slope | Centre below edge chord |
|---|---:|---:|---:|---:|
| Escape | ±5 mm | +1.268 mm | +7.23° | 0.185 mm |
| Delete | ±13 mm | +1.610 mm | +3.54° | 0.317 mm |
| Space | ±53 mm | −1.849 mm | −1.00° | −0.431 mm |

These are top-surface intersections at local Z = 0 on the actual exported triangles. All three LODs agree. None of the 3,160 key pairs triggered the crossing test. Clearance alone would have missed the roll.

**Change.** Preserve the current bend default. Add a midpoint tangent option for symmetric bends and a face-limited dish with a signed sag in mm, a protected skirt and adaptive samples through the middle. Show a before/after section with endpoint heights and centre tangent. For this fixture use a provisional 0.5° absolute roll limit across symmetric samples. Verify the sign of the sag separately so a flat cap cannot accidentally pass both requirements. Allow explicit exceptions for intentionally tilted keys.

### 2. Give marks a shared frame

The [printed wordmark](../examples/classic/fascia.svg) and [enamel apple](../examples/classic/badge.mesh) have no shared alignment rule. Measuring dark text pixels in the fascia map gives a centre about 24.29 mm above the bottom. The whole logo centres near 24.02 mm, while the fruit alone centres near 22.46 mm. The leaf changes that comparison by about 1.56 mm. Whole-bounds centering can look high against the fruit. The intended optical offset needs a design choice.

**Change.** Support groups mixing printed ink, relief and geometry in one physical face frame. Expose ink bounds, cap height, baseline, body-only and whole-mark bounds. Permit an explicit optical correction. Show those guides over a face-normal crop and store the accepted offset. Make the same group reusable at another size. Test changing font and scaling the badge with the leaf included in drawing but excluded from the alignment target. Raster-only text needs a supplied region or mask.

### 3. Check what can enter the opening

[The pedestal](../examples/classic/pedestal.mesh) positions the socket bank relative to a horizontal base. The cabinet pitches back independently. Its lower rear edge falls into that bank. The existing clearance review found **17 crossing pairs** against the upper housing. The housing was the first hit for **190 of 190** samples in a 1.9 × 1.0 mm window at the top of the printer socket on every LOD. That is a local witness, not a percentage for the whole socket.

**Change.** Make a pocket expose a mouth frame, floor and inset contour. Bind the connector bank and surrounding housing relief to that frame. Give each socket a usable aperture and an optional mating envelope. Test both direct visibility along the insertion axis and clearance of the plug's swept volume, exempting intended contacts. Report the obstructing part, witness, source and a section. Keep the existing crossing and first-hit checks. A moved socket should carry its test window with it. Our current world-space camera intentionally tests the original location.

### 4. Author the typing profile once

The [keyboard](../examples/classic/keyboard.mesh) has a flat tray, flat shell, constant cap mounting height and a 5° assembly tilt. The five independent row angles give changes of pitch without the corresponding changes of height. The photo calls for a curved profile, but a single oblique image does not determine an exact radius or how the shell and key stems split that curvature.

**Change.** Let an assembly sample a section curve by distance. Its position determines row height and its tangent determines pitch. Keep switch and cap rigid. Use the same datum for the rim, wells and keypad with independent offsets. Specify separate curves where the tray stays flat. Compare a true side silhouette and row centres to the approved curve, then validate the front edge against the photo. Test a new pitch, wider spacebar and a spanning Enter key. Include a straight-board control so intentional flat designs remain valid.

## What to ship first

1. **Show coverage and save failure views.** Give every check category a count and state such as passed, failed or untested. Keep the compact output to the biggest issues and link to details. A model without a review plan can still compile. Provide an opt-in delivery check that requires named coverage and exits nonzero for missing or failed requirements. Today `review` returned exit 0 with JSON `ok: false`. A wrapper must inspect the JSON.
2. **Turn inspection into a repeatable test.** Extend the viewer's existing Pin and Copy details actions. Select a port or region, choose “must see this surface” or “must stay clear”, preview the proposed test and export the camera and rule into the review plan. Reopen a failure with the same revision, camera, sample and source. Separate intentional offsets from regressions.
3. **Choose close-ups by what could go wrong.** [The visual reviewer](../src/render/visual.rs) selected a key, rear louver and coil. Add complementary low front and side views of repeated parts, face-on graphics and rear socket crops. Compare isolated and assembled feature masks. Use unexpected masking as a lead until the author identifies the usable area. Rank one root cause affecting 80 keys above dozens of repeated narrow-triangle notices.
4. **Preserve editable intent through compilation.** Pass stable named parameters, units, loop values, source spans and generator provenance into picks. A click on Escape should expose the row angle, bend amount, axis, interval and evaluated displacement. A click on the hidden rim should identify both the rim and the blocking housing. Add new authored operations to the shared compiler with equivalent JSON, schema, examples and tests.
5. **Reduce generator work.** Start with library components for dished caps, row placement, badge layout and aperture checks. Add a curve-following coil with pitch, radius, ends and a chord-error budget. The current cable required a Python script and four sweep chunks to stay below the waypoint limit. Integrate legend atlas packing with named keys so the key layout and graphics cannot drift.

## Performance and agent interaction

Local wall-clock medians of three fresh release processes each, using the same source, ordinary filesystem caching and no Rust rebuild. These describe this machine during the review. The workloads differ.

| Operation | Median |
|---|---:|
| Pick a point | 269 ms |
| Focused clearance and first-hit review | 283 ms |
| Inspect | 427 ms |
| Render the saved keyboard view | 581 ms |
| Strict summary check | 1,067 ms |
| Twelve-view visual review | 1,124 ms |
| Strict build of all levels, GLBs and sheets | 2,755 ms |

The live worker took 550 ms for its first frame and a median of 89 ms for seven unchanged requests, reusing 356 instances. These figures exclude browser drawing, watcher delay and real edits. Full inspection returned 443,322 bytes. One pick returned 1,235. The separate 2400 × 2052 Cycles still took about 151 seconds. Moving that render after the close-up checks is the simplest time saving on a rejected design.

**First speed experiment.** Let one revision-scoped request reuse the live scene for filtered inspection, selected camera renders, picks and impacted review rules. Return changed instances, bounds, tests run, skipped coverage, timings, crop paths and the shortest source path to each cause. Invalidate rules for nearby moving occluders too. Compare incremental and clean results after moving the cabinet, changing one key width and changing only typography. Benchmark real edits, bytes, p50 and p95 to first visible result and to completed review. Keep full export as a separate final step.

**Acceptance test.** Give a fresh agent the photo and the flawed baseline without the user's crops. Measure time to first useful view, which of the four problems surface before delivery, false alarms, number of external scripts, rework after a dimension change and time to verified output. Include a deliberately raised logo, a flat keyboard and a correctly recessed connector as controls. The goal is to catch objective failures, surface subjective choices and preserve all four decisions across edits.
