# Which example scripts still matter?

2026-12-17 · [Authoring guide](native.md) · [Plan](native-authoring-plan.md) · [Roadmap](roadmap.md)

These 37 paths are relative to `examples/`. The original plan counted 36. This inventory classifies the primary dependency in the current checkout. “Superseded” means an editable successor exists for that job. “Directly expressible” identifies a way to author the same kind of construction, without claiming an exact conversion. Keep originals for comparison.

| Status | Files | Evidence or remaining work |
| --- | --- | --- |
| Superseded | `scottish_fold/sculpt.py`, `scottish_fold/coat.py`, `scottish_fold/portrait.py` | [ScottishFoldNative.mesh](../examples/ScottishFoldNative.mesh) contains geometry, fur, pigment, checks and three named shots. See the [edit benchmark](../scripts/bench_native.mjs). |
| Superseded | `liberty/author.py`, `macbook/author.py`, `rs992/author.py` | [Liberty](../examples/liberty-compact.mesh), [MacBook](../examples/macbook-compact.mesh) and [GT3 RS](../examples/gt3rs-native.mesh) already have native geometry. Some of these still use artwork or maps. |
| Directly expressible | `classic/cords.py`, `living/toy_folds.py` | Sample paths, vary sweep profiles, loft sections or displace a sheet. The original fitted control data still needs transcription. |
| Directly expressible | `classic/studio.py`, `stratocaster/studio.py`, `viper/studio.py` | Author camera, lights, floor and focus as shots and studios. Custom processing, if needed, remains a separate step. |
| Missing kernel operation | `viper/design.py`, `f40/design.py`, `glc/glc.py` | [CoachworkStudy](../examples/CoachworkStudy.mesh) exercises a protected glass boundary and adjustable vent. Full precision trim networks, fillet chains and conversion of all fitted surfaces remain open. |
| Missing kernel operation | `living/daybed_fabric.py`, `living/laundry_folds.py` | [FieldStudio](../examples/FieldStudio.mesh) resettles a seat against a support. Layered folds still need robust cloth self-contact and bending constraints. |
| Missing reusable algorithm | `classic/legends.py`, `macbook/maps.py`, `living/book_prints.py`, `living/daybed_prints.py`, `living/device_prints.py`, `setup/maps.py`, `setup/thermostat.py` | Native text, masks and printed panels cover the simple cases. Rebuild the specific drawing and typography layouts or supply original artwork. Check registration after resizing. |
| Missing reusable algorithm | `liberty/finishes.py`, `living/finishes.py`, `materials/patina/make_maps.py`, `setup/plaster.py` | Spatial fields cover colour and roughness. Port the calibrated layered weathering, transmission and fine relief recipes and test highlights at grazing angles. |
| Missing reusable algorithm | `living/carpet.py`, `living/frote.py`, `living/laundry_weave.py`, `living/pet_fabric.py` | [Appearance tests](../tests/appearance.rs) exercise seeded pile on a patterned rug. Floral motifs, worn fibres and weave-specific normal maps still need recipes. |
| Missing reusable algorithm | `liberty/daylight.py`, `linea/photo.py`, `setup/render.py` | A shared Cycles adapter accepts compiled lighting, shots and homogeneous fog. Bespoke atmosphere, light rigs and shader overrides need separate comparisons and ports. |
| External test infrastructure | `f40_corner/calibrate.py`, `f40_corner/verify.py`, `viper/provenance.py` | Keep independent verification separate from model construction. Native field traces cover new forms. Existing generated samples still need their own mapping. |

## Repeat the checks

* Run `cargo test --release --locked --test construction --test coachwork_study --test implicit --test appearance --test native_review` for the mechanical, vehicle, branching, cloth, posing, appearance and region fixtures.
* Run `cargo test --release --locked fold_one_mm` for isolated eye, rear pigment, distant surface and pick checks. Run `node scripts/bench_native.mjs` after a release build for full strand and transfer measurements.
* See [native authoring](native.md) for the full-detail build, single-file bundle and Cycles path. Blender uses its maintained Python adapter. The cat requires no project-specific generator or stored samples.
