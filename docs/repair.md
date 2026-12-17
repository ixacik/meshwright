# Propose a local repair

Run `./mw repair FILE PART` on a failed fit, a failed sibling review issue naming the part, or a reported partial bearing, mounting gap or missed bearing. Meshwright tries up to two controls at a time and returns up to two distinct passing alternatives. It leaves the source untouched. Work at full detail and keep the live viewer open.

## Example

Save this as `Bearing.mesh`. The cylinder overhangs its support.

```text
asset Bearing:
    m = material()
    slide = 18mm
    width = 40mm
    guard = box(width,2mm,25mm,.1mm).material(m)
    head = cylinder(3mm,1.3mm,.08mm).material(m).seat(guard.top,radius=2.9mm).offset(x=slide)
```

```sh
./mw inspect Bearing.mesh --audit
./mw repair Bearing.mesh head slide=12,18 --protect guard --out target/repairs
```

Read `target/repairs/repair.json`. Check the seat misses under `before.fits` and compare the measurements in `alternatives`. Open each `survey.sheet` to see the proposal, previous assembly and highlighted differences in the same three camera frames. Each view records how many pixels of the target were visible. If an issue stays hidden, inspect an additional section before accepting a change.

- Use a new directory for `--out`. Omit it for a unique folder under `out/`. Set `--width` between 128 and 768 pixels per view. The default is 256.
- Repeat `--protect ID` to freeze named instances. The guard checks placement, geometry and material identity. Use a sibling review plan for additional requirements such as travel limits, clearances or contracts.
- Supply up to eight independent `NAME=MIN,MAX` ranges in the source units. For JSON, use numeric pointers such as `/parts/1/offset/0=0.012,0.018` in metres. Omit all ranges for automatic suggestions from the part and its parent. Inspect the inferred bounds before using an edit. Explicit bounds are preferable when the design has narrow limits.
- A nonzero exit with `ok=false` and an empty alternatives array means no supported issue or no passing candidate was found. Check `reason`, `rejections`, `trials` and `budget_exhausted`. The bounded search samples individual values first, then pairs, with a total limit of 96 trials. A narrow or coupled solution can escape the search.

## Agent session

With `./mw agent Bearing.mesh`, send one JSON object per line. Use the revision number returned by the full-detail reload. The result includes a separate `source_revision` digest covering file dependencies for the history handoff.

```jsonl
{"op":"reload"}
{"op":"repair","revision":1,"part":"head","ranges":{"slide":[12,18]},"protect":["guard"],"width":192,"out":"target/repair-session"}
```

Omit `ranges` for discovery. Use a fresh output folder on each request. The session keeps displaying the original model until a later change is applied and reloaded.

## Verify and accept

Each alternative includes its `edits` object, changed IDs, checks, and `prepare_args`. After choosing a proposal, pass that array to `./mw` as separate arguments from the original directory. For example, this prepares a receipt for the first alternative without changing the model.

```sh
python3 - <<'PY'
import json, subprocess
from pathlib import Path
report = json.loads(Path("target/repairs/repair.json").read_text())
subprocess.run(["./mw", *report["alternatives"][0]["prepare_args"]], check=True)
PY
```

The [history command](history.md) rechecks the proposal against the original revision, dependencies and protected parts. To accept the prepared edit, run `./mw history Bearing.mesh apply target/repairs/option-1/receipt.json`. Use the same receipt with `undo` or `redo`.

## Limits

Repairs preserve instance IDs and reject changes to the seat specification, authored fit limits and declared assembly checks. Every authored fit must pass. If a sibling review or match plan exists it must also pass. A missing plan appears as `review: null`. A detected bearing lead additionally requires every sampled planar base point to touch its parent. A vanished or unmeasurable bearing fails that check.

Discovery is advisory and bounded. Confirm that an overhang was unintentional before applying the repair. Passing these checks leaves untested surfaces, unsampled contacts, visual plausibility and artistic intent for separate inspection. The tests in `tests/repair.rs` exercise native and JSON assets, two-axis repairs, stale reviews and a reversible handoff.
