# Liberty Enlightening the World

The model covers the figure, torch and pedestal down to the entrance. The origin is at the centre of the pedestal floor. Y is up, the face looks toward +Z and dimensions are in metres. The feet sit at 27.8 m and the flame reaches 73.85 m. Fort Wood, the lower foundation, interiors and visitors are outside the model.

The forms are original Meshwright profiles, sweeps, panels and solid primitives. The final model uses no scanned geometry, imported models or photographic textures. The supplied photograph guided the silhouette. [NPS measurements](https://home.nps.gov/stli/learn/historyculture/statue-statistics.htm) and the [HAER south elevation, sheet 26](https://www.loc.gov/resource/hhh.ny1251.sheet/?sp=26) guided proportions and the pedestal. Sculptural detail, weathering and less visible elevations are interpretations.

## Build from the project root

Keep the source and its adjacent liberty folder together. The complete Meshwright source and all PNG inputs are included. Building them requires no Python packages or internet access.

    ./mw preview examples/statue-of-liberty.mesh
    ./mw check examples/statue-of-liberty.mesh --summary
    ./mw build examples/statue-of-liberty.mesh --summary --strict

The GLBs in out/Liberty embed the textures. Each level keeps the lettering and all 25 windows. The figure consists of overlapping closed parts for rendering. Manufacturing would require a separate solid union and print checks.

## Regenerate the sources

Edit author.py for changes to proportions, drapery, the face or architectural repetitions. Running it replaces examples/statue-of-liberty.mesh. The texture generator replaces the six PNG maps. These sources were generated with Python 3.12, NumPy 2.5.5, SciPy 1.18.1 and Pillow 13.0.0.

    python examples/liberty/author.py
    python examples/liberty/finishes.py

After the Meshwright build, daylight.py optionally renders the exported model with the headless Blender Python module. It adds only lighting, cameras and a procedural sky. Use a separate environment with Python 3.11, bpy 4.5.3 and NumPy 1.26.4.

    python examples/liberty/daylight.py portrait,threequarter,bust 16 100

The final two parameters set Cycles samples and image size as a percentage.

## Compact native edition

Use [liberty-compact.mesh](../liberty-compact.mesh) for new edits. All geometry and materials are editable directly in Meshwright. Keep the six texture PNGs alongside it in the liberty folder. The original author.py script only regenerates the older expanded model. See the [edit benchmark](../../docs/authoring.md#organic-editing-benchmark) for controls and repeatable comparisons.
