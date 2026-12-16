# Macintosh Classic

The single Meshwright asset includes the case, cold CRT, keyboard, mouse and cables. It uses metres with +Z toward the typist. The reference determines the visible proportions and warm ABS colour. The keyboard uses US legends. The rear panel is an approximation informed by the [Julien’s Auctions photographs](https://bid.juliensauctions.com/lot-details/index/catalog/460/lot/201213/APPLE-1990-MACINTOSH-CLASSIC-COMPUTER). The label and serial are illustrative.

## Build and inspect

Keep the examples folder structure intact. Use these commands from the root of a Meshwright checkout.

```sh
./mw preview examples/MacintoshClassic.mesh
./mw check examples/MacintoshClassic.mesh --summary --strict
./mw build examples/MacintoshClassic.mesh --summary --strict
./mw render examples/MacintoshClassic.mesh out/MacintoshClassic/keyboard.png --view examples/classic/keys.json beauty
./mw render examples/MacintoshClassic.mesh out/MacintoshClassic/studio.png --studio product --view examples/classic/photo.json --width 1800 --samples 48
```

All input textures are included. For edits to the typography or cable paths, run `python3 legends.py` or `python3 cords.py` inside this directory, then rebuild. The legends script needs rsvg-convert and uses local Helvetica and Baskerville fonts. The key positions and their atlas share the same layout in legends.py. The Apple badge and CRT profile are in badge.mesh and crt.mesh.

The optional headless studio scene imports the built GLB, adds a cloth backdrop, microtexture and area lights, and renders to the output directory. With Python 3.13 and bpy 5.3.1, run `python examples/classic/studio.py 2400 96 Macintosh-Classic` from the checkout root. The camera in photo.json matches its framing.
