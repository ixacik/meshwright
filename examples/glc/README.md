# 2020 Mercedes-Benz GLC 300 SUV

A static Meshwright exterior study of the facelifted X253. The glass is opaque. The doors, wheels and mechanical details are fixed. The underbody is simplified. This model combines a silver finish, twin-blade grille, panoramic roof and split-spoke wheels. It approximates the visible shapes from photographs and does not specify a factory option package.

## Build from the Meshwright project root

Use Python 3.10 or later and the Meshwright revision that supports the panel, box and ellipsoid forms. The generator requires only the Python standard library.

```sh
python3 examples/glc/glc.py
./mw build out/GLC_2020/glc.json
cargo run --release --locked --example glc
```

The last command is optional. It ray traces the front and rear views from the compiled meshes with a studio environment and a simulated floor shadow. Add `-- --quick` for smaller test images. The exported GLBs contain only the car. Meshwright's standard inspection renders are in preview.png and sheet.png.

## Edit

Change the paint in the iridium material in glc.py. The main dimensions and wheel stations use millimetres measured rearward from the front bumper. The generator converts these to metres with Y up and Z forward. The wheelbase checks apply on both sides at every detail level.

The body uses panels made from rectangular grids of corresponding surface points. Meshwright closes each panel with the back vector and rejects local folds along that direction. The hood, wheel openings, curved glazing and lamp surrounds share section functions with adjacent trim. The samples are explicit, so the two lower levels retain those contours. This is a high-detail assembly with overlaps between trim and panels. Budget for mesh simplification and part batching before real-time use.

## References

- [Mercedes-Benz USA specifications](https://media.mbusa.com/news/2020-mercedes-benz-glc-300-and-glc-300-4matic-suv-specifications) for length, wheelbase, height and width with mirrors.
- [Car and Driver](https://www.caranddriver.com/mercedes-benz/glc-class/specs/2020/mercedes-benz_glc-class_2020-mercedes-benz-glc300_2020) and [MotorTrend](https://www.motortrend.com/reviews/2020-mercedes-glc-300-glc-63-first-drive-review) for hood, headlights and grille.
- [Formula Imports](https://www.formulaimports.com/used-vehicle-2020-mercedes-benz-glc-300-premium-multimedia-park-asst-lighting-pano-roof-camera-c-2172/) for the side profile, window outline and wheels.
- [CarsGuide](https://www.carsguide.com.au/luxury/mercedes-benz-glc-76945) for tailgate, rear lamp signatures and bumper.
