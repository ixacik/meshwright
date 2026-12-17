# Export and compression

Build a `.mesh` or JSON source with `./mw build FILE`. Review the full-detail `model.glb` in the Meshwright viewer. Add `--all-lods` only when the target needs `lod1.glb` and `lod2.glb`. The `lods` array in report.json lists the additional levels built in this run. Existing files from earlier runs are left in place. These portable files contain embedded PNGs. The same source and asset schema work with every option below.

## Shared images

Meshwright compares the decoded pixels, dimensions and color space of active maps before encoding each PNG. Materials can have independent names, colors, roughness factors and other settings while sharing an image. Meshwright keeps sRGB and linear maps separate even when their pixels match. The first occurrence supplies the exported image name.

`./mw textures FILE OUTPUT_DIR` writes one PNG per unique image. Use the filenames in `materials.json` because several channel entries can point to one file. A packed clearcoat map uses red for the strength multiplier and green for roughness.

In `report.json`, `costs.unique_images` counts those images. `costs.total.texture_bytes` estimates the RGBA8 base level of the shared images. Each material's cost counts its own channels, so adding material costs can exceed the shared total. The estimate excludes mipmaps and on-disk encoding.

## Additional delivery files

Install the native [gltfpack release](https://github.com/zeux/meshoptimizer/releases/tag/v1.3) for your platform. Use a build with Basis Universal support for KTX2. Place the executable on PATH or set `MW_GLTFPACK` to its absolute path. The `./mw` launcher also checks `target/tools/gltfpack` in this checkout. A build never downloads a codec.

```sh
./mw build examples/motor.mesh out/Relay132 --meshopt --ktx2 --texture-lod
```

- `--meshopt` compresses geometry with `EXT_meshopt_compression`. Use a loader with the corresponding decoder.
- `--ktx2` transcodes color images to ETC1S and normal and data maps to UASTC in KTX2. Use a loader with a `KHR_texture_basisu` transcoder. The conversion is lossy. Inspect fine text, highlights and cutout edges at the target resolution.
- `--texture-lod` includes all levels and reduces the texture resolution for distant levels in both the ordinary and packed files. It works without gltfpack.

Either codec flag adds `model.packed.glb` and a packed copy of each requested coarse level. Keep using the ordinary files in Meshwright. The packed variants are for compatible external loaders. The [gltfpack options](https://github.com/zeux/meshoptimizer/blob/v1.3/gltf/README.md) keep named nodes and materials, extras and vertex attributes. Meshwright disables quantization and animation resampling. The packer can reorder vertex and triangle indices. Use the source model for picking and inspection.

Compare `packed[].source_bytes` with `packed[].bytes` in the build output or report. Check `extensions_required` on each file. Small assets can grow due to extension metadata. For an asset without textures a KTX2 request has no images to transcode. When rebuilding an existing directory, only the packed files listed in the latest successful report belong to that build.
