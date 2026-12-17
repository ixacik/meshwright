# Meshwright

## Keep the roadmap current

Read [docs/roadmap.md](docs/roadmap.md) before starting Meshwright work. It is the source of truth for the vision, priorities, current capabilities, gaps and evidence. Meshwright owns modelling and live inspection. Blender handles final photographic rendering through the bridge.

Before finishing every task, compare the work and findings against the roadmap. The agent coordinating parallel work owns this final check.

- Update the roadmap in the same change for new capabilities, partial progress, regressions, discovered gaps, benchmark results and changes of direction. Include findings from modelling sessions even when no engine code changed.
- Update the relevant row, preserve its ID and add a new ID for an untracked goal. Refresh the review date and append dated evidence with the result, test or fixture and remaining limitation. Log meaningful progress even if the status stays the same. Mark a capability Verified only after its acceptance check passes.
- Whenever this file or the roadmap changes, check the other for consistency. Update both together when shared guidance changes. Keep detailed status and history in the roadmap.
- If the task produced no new evidence or change in direction, leave the tracker unchanged. In the handoff, mention the affected IDs or briefly explain why no roadmap update was needed.

## Authoring and verification

For model authoring, read [docs/AGENT.md](docs/AGENT.md) or run `./mw guide`. Start from `examples/motor.mesh` and use the shared library in `examples/materials/` where appropriate. Edit the source and rebuild generated outputs.

Prefer compact, directly editable .mesh construction and reusable operators. Use [native authoring](docs/native.md) for fields, posing, paint, strands, checks, shots and regional builds. Inspect signatures with `./mw ops` and source size with `./mw cost FILE`. If a model needs an external generator, record the missing capability and a concrete edit that would demonstrate native support. The [native authoring plan](docs/native-authoring-plan.md) describes the goal. Its syntax sketches are proposals.

Before creating or editing a requested model, run `./mw preview FILE...` with the intended .mesh or JSON source paths in tab order, even before those files exist. Immediately send the full `viewer` URL returned by the command as a clickable HTTP link in chat so the user can follow along on the same computer. Save the first useful shape early and keep editing the registered paths. If local serving is blocked, explain the launcher's recovery step and keep working on the model. See `./mw guide viewer` for controls and limits.

Use `./mw check FILE` while iterating. Use full detail only by default. Run `./mw build FILE` and inspect the sheet and report. Only generate or check lower LODs when the user asks or a target such as a game explicitly needs them. In those cases use `./mw build FILE --all-lods` or `--texture-lod` for smaller distant maps. Use `./mw pick FILE X Y` on preview.png for the responsible declaration. Use the UV, normal and material passes to diagnose shading.

Use the web viewer for every model. After checking all builds, share the same clickable HTTP review URL in the final reply. Keep the requested models in tab order. If a standalone export is needed, link the GLB directly. Do not launch a desktop viewer.

For engine changes, keep the .mesh front end and JSON input compatible with the same compiler, update the schema and guide, and verify with `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings` and `cargo test --release --locked`. For browser viewer changes, run `cargo build --release --locked` and `node --test viewer/web/live.test.mjs`.
