# Ferrari F40 • Rosso Corsa

Static European road-car study with covered headlights and left-hand drive. The bodywork is a visual reconstruction from multiple cars. The emblems, instrumentation, seat construction, engine bay and underbody are approximations. The model is intended for exterior review. The doors, lamps, steering and running gear are fixed.

## Build and inspect

Keep the two example directories together. Run these commands from the Meshwright checkout containing this example.

```sh
./mw check examples/f40/F40.mesh
./mw build examples/f40/F40.mesh
./mw preview out/F40
./mw render examples/f40/F40.mesh out/F40/front.png --view examples/f40/studio.json
```

The perspective camera reproduces the front framing with Meshwright's preview lighting. The presentation stills use a separate ray-traced studio with softbox reflections and a floor. The web viewer uses its own lights and approximates transmission.

## Editing

F40.mesh and the PNGs are ready to compile. They include the shared factory materials from the sibling materials directory. For a parametric edit, modify design.py and run `python3 examples/f40/design.py` from the checkout. This overwrites the local F40.mesh and texture sources. The generator uses Python 3, NumPy, SciPy, Pillow and macOS supplemental fonts. Text has a fallback on systems without the fonts. No Python dependencies are required to build the included .mesh.

The generator uses millimetres and writes metres. Positive Y is up and positive Z points forward. The axle centres lie at Z = ±1.225 m. The 4.358 m nominal body envelope excludes projecting fittings. The measured overall length with the number plate lights is 4.377 m and width including mirrors is 2.152 m.

## Reference photographs and technical data

- [Technical specifications and tracks](https://automotivemasterpieces.com/cars/au-17040/technical-specifications)
- [Top Gear profile and wheel gallery](https://www.topgear.com/car-news/classic/might-just-be-best-ferrari-f40-sale-today)
- [RM Sotheby's European road car](https://rmsothebys.com/auctions/mo25/lots/r0017-1990-ferrari-f40/)
- [Continental AutoSports overhead view](https://www.continentalautosports.com/ferrari-range/ferrari-f40/)
- [Autocar rear view](https://www.autocar.co.uk/car-review/ferrari/f40-1987-1992)
- [Road & Track cockpit](https://www.roadandtrack.com/reviews/a45022774/ferrari-f40/)
- [Silodrome engine compartment](https://silodrome.com/us-spec-ferrari-f40/)

The photographs served as visual references. Surface maps and markings were authored for this model.
