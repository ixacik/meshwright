# Fit a loft station from reference measurements

Use this when you know both silhouette limits at a particular local height. The measurements can come from a dimensioned drawing, calibrated orthographic views or a known-good reference model. First bring the reference into the part's local frame and convert lengths to millimetres. Photograph calibration and correspondence remain separate tasks.

The command proposes one width or depth change, checks the resulting mesh against the complete supplied plan and runs the normal fit and review checks. It leaves all source files untouched.

## A reproducible housing repair

The following example uses two known-good widths from the LineaBar regression fixture. They are test dimensions, not independent measurements of a commercial grinder.

```json
{
  "silhouettes": [
    {
      "part": "grinder_case",
      "axis": "x",
      "tolerance_mm": 1,
      "stations_mm": [[141, -74.5, 74.5], [258, -63.5, 63.5]]
    }
  ]
}
```

Save this as `housing.review.json` and run the test below on an unchanged model. Each station is `[local_y, minimum, maximum]`. Use `axis` of `x` for width or `z` for depth. The tolerance applies to each edge independently.

```sh
./mw fit-sections examples/LineaBar.mesh housing.review.json --out housing-check --protect tablecup_ear
python3 -B scripts/test_fit_sections.py -v
```

The unmodified housing returns `within_tolerance`. The test changes the fourth station's 149 mm width to 209 mm in a temporary project. The tool measures a 30 mm error at each edge, chooses `case.station[3].width` in the included mill file, proposes 149 mm, remeasures the edges and verifies the unchanged second station. Only the grinder case changes. The test also covers a Z section in centimetres, centreline mismatch, missing sections and a deliberately undersized correction budget.

## Read the proposal

- The output directory must be new. It contains `fit.json`, the baseline review and, when a trial ran, the candidate review and a fixed-camera comparison. Inspect the `sheet` image and the complete `geometry_checks` in both reports.
- The solver selects the station furthest outside tolerance and looks up a [traced control](history.md#edit-an-included-declaration) at the same local height. The correction assumes a direct, symmetric span in explicit length units. Use `--control LABEL` for a named direct width or depth. The command rejects ambiguous matches. It never guesses an interpolation between unrelated controls.
- `--max-step-mm` bounds the change in either direction and defaults to 100. The handle's own bounds also apply. Repeat `--protect PART` for each part that must stay unchanged.
- `needs_center_control` reports a shift that a symmetric width change cannot fix. `missing_section` reports an unmeasurable station. `improved_but_blocked` means the worst section improved while the full proposal still failed at least one requirement. No prepare command is supplied for these outcomes.
- `verified_proposal` includes the argument array for [history prepare](history.md). Check the affected instances before accepting. A shared control can affect every copy. The source revision and SHA-256 digest of the supplied plan are recorded in `fit.json`. The history command rechecks the project's sibling review and match plans. A separate experimental plan is checked during fitting only. Rerun fitting if it changes, or include durable requirements in the sibling review.
- Exit 0 means no change was needed or the proposal passed. Exit 1 means a measured limitation or blocked proposal. Exit 2 reports invalid inputs, an unavailable control or a compiler error.

For a manual experiment, add `--sections housing.review.json` to an ordinary `./mw trial` command. The additional review runs on the in-memory proposal. A failed additional review sets `blocked` and withholds `prepare_args`. Keep using the normal fit and visual checks for regions outside the sampled heights.
