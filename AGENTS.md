# Meshwright

For model authoring, read [docs/AGENT.md](docs/AGENT.md) or run `./mw guide`. Start from `examples/motor.mesh` and use the shared library in `examples/materials/` where appropriate. Edit the source and rebuild generated outputs.

Before creating or editing a requested model, run `./mw preview FILE...` with the intended .mesh or JSON source paths in tab order, even before those files exist. Immediately send the full `viewer` URL returned by the command as a clickable HTTP link in chat so the user can follow along on the same computer. Save the first useful shape early and keep editing the registered paths. If local serving is blocked, explain the launcher's recovery step and keep working on the model. See `./mw guide viewer` for controls and limits.

Use `./mw check FILE` while iterating. Run `./mw build FILE` to check all LODs and inspect the sheet and report. Use `./mw pick FILE X Y` on preview.png for the responsible declaration. Use the UV, normal and material passes to diagnose shading.

Use the web viewer for every model. After checking all builds, share the same clickable HTTP review URL in the final reply. Keep the requested models in tab order. If a standalone export is needed, link the GLB directly. Do not launch a desktop viewer.

For engine changes, keep the .mesh front end and JSON input compatible with the same compiler, update the schema and guide, and verify with `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings` and `cargo test --release --locked`. For browser viewer changes, run `cargo build --release --locked` and `node --test viewer/web/live.test.mjs`.
