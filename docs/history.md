# Accept and reverse a source edit

Keep [live preview](viewer.md) open while trying a change with [observe and propose](observe.md). The browser can display the proposal. Only the local history command writes the source. Each receipt changes root controls or one numeric token in a project-local include.

## One edit, one receipt

Choose a new private receipt path outside the model's dependencies. For a motor with the controls in `examples/motor.mesh`, run the following against a working copy with its materials directory. Replace `REVISION` with the digest from the preview or the first command.

```sh
./mw history motor.mesh revision
./mw history motor.mesh prepare length-edit.json length=320 --protect rail --expect REVISION
```

Preparation compiles both versions at full detail and leaves the source untouched. Inspect `edits` for the original and proposed values, `changed` for a geometry and placement summary, and `before` and `after` for shape fingerprints, fits and review coverage. No sibling plan produces a null review. The receipt contains a copy of the complete original edited file, its absolute path and the edit parameters. Keep it private and use only receipts you trust.

After choosing to accept the change, run the first command. The next two reverse it and reapply it. The live preview follows each successful save.

```sh
./mw history motor.mesh apply length-edit.json
./mw history motor.mesh undo length-edit.json
./mw history motor.mesh redo length-edit.json
```

Use a separate receipt for each subsequent edit. Undo in reverse order. A prepared receipt is immutable. The current source determines the valid transition. Apply and redo require the original bytes, undo requires the exact edited bytes. The returned `revision` describes the source after the command. The `before` and `after` fields always describe the two sides of the original proposal, including on undo.


## Edit an included declaration

When there is no named root control, `handles` looks for numeric scalar declarations and dimensioned literals in local included files. It follows the construction path through component calls, functions, loops and station tables. The fallback covers the first 32 matching tokens. Large generated declarations and expressions without explicit units may have no useful trace. Station and point indices start at zero.

For a reproducible trial, keep the supplied LineaBar model unchanged and run the following from the repository root. To accept the proposal later, run the trial on your own working copy. A control identifier is tied to one absolute project path and revision.

```sh
./mw handles examples/LineaBar.mesh grinder_case
control=$(./mw handles examples/LineaBar.mesh grinder_case | python3 -c 'import json,sys; print(next(c["name"] for c in json.load(sys.stdin)["controls"] if c.get("label")=="case.station[4].width"))')
./mw trial examples/LineaBar.mesh grinder_case "$control=128" --protect tablecup_ear --out shoulder-trial
```

This changes the width of the fifth loft station from 127 to 128 mm in memory. Inspect the before and after sheet, affected parts and review coverage. The numeric value is always in the original token's units. Pass the approved trial's `prepare_args` as separate arguments to `./mw`. The usual `history ROOT apply RECEIPT`, `undo` and `redo` commands operate on the included file. The project root and other inputs participate in every revision check.

The shared declaration determines the scope. A probe of `ear.path[5].x` on `tablecup_ear` changes all ten cup handles. A 1 mm probe of `tablecup.offset.x` targets the foreground assembly and is rejected because the foot would miss its saucer alignment. Use `--protect` to reject collateral changes. Editing one local feature of one copy independently still requires an instance parameter or separate declaration.

The opaque `name` contains a revision and token location. Use the complete string and rediscover it after any change. Never derive a path from the display label. Only regular, directly resolved `.mesh` files under the root model directory qualify. A receipt cannot combine a root edit and an included edit. The measured `affected` list names up to 24 parts. Compare `changed` with that length before assuming the list is exhaustive. Run `cargo test --release --locked --test include_history` to check repeated literals, shared instances, stale files, protected geometry and byte-exact undo.

## Controls and checks

- Supply 1–32 unique literal assignments in the original units. For `length = 312mm`, use `length=320`. For JSON, use numeric JSON pointers such as `/parts/0/form/cylinder/radius=0.57`. JSON is pretty-printed on apply. Undo restores the original formatting byte for byte.
- Repeat `--protect ID` for parts that must retain placement, geometry and material name. Check texture content and animation separately. Authored fit failures and failed or unchecked sibling review tests block a candidate. The original model may have failures. Undo can restore that original state.
- Use `--expect` on prepare to bind an edit to a preview. The digest includes the absolute path, source, includes, material files, sibling review and active match plan, referenced cameras, photos and masks. Adding a previously absent sibling plan also invalidates the digest. The history digest differs from the agent's session counter and the shape fingerprint.
- After preparation every transition checks the source and dependencies again, recompiles and reruns the checks. On a stale revision, inspect the current changes and prepare a fresh proposal. Avoid writing over an existing receipt.
- Publication locks the regular source file, rechecks inputs after compilation and atomically renames a staged file on the same filesystem. A symlink as the root file is rejected. Independent editors that ignore file locks can race the final check. The digest detects accidental changes and may vary across compiler versions. Receipts do not authenticate third-party changes.

Run `cargo test --release --locked --test edit_history` for the regression suite. It exercises a temporary copy of the Stratocaster, widening the heel by one millimetre, undoing and redoing the edit, and rejecting a stale undo after a concurrent change to an included file.
