"""Tileable roller marks, dragged filler and fine stipple on a 32 cm painted wall."""
from pathlib import Path

import numpy as np
from PIL import Image
from scipy.ndimage import gaussian_filter, map_coordinates

root = Path(__file__).parent
rng = np.random.default_rng(312)
y, x = np.indices((1024, 1024), dtype=np.float32)


def field(h, w):
    f = gaussian_filter(rng.standard_normal(x.shape, dtype=np.float32), (h, w), mode="wrap")
    return f / f.std()


u = x + 1.6 * field(66, 22) + .25 * field(6, 4)
drag = map_coordinates(field(32, 1.25), (y, u), order=1, mode="grid-wrap")
grain = field(.67, .67)
pores = np.maximum(0, -drag - 1.25)
tint = 244 + 2.4 * field(60, 16) + 1.5 * field(6, 3) + 2 * grain - 8 * pores
Image.fromarray(np.uint8(tint.clip(0, 255))).save(root / "plaster.png")
relief = .037 * grain + .07 * field(3, 2) + .044 * drag - .16 * pores
du, dv = [np.roll(relief, 1, i) - np.roll(relief, -1, i) for i in (1, 0)]
normal = np.stack((du, -dv, np.ones_like(x)), axis=-1)
normal /= np.linalg.norm(normal, axis=-1, keepdims=True)
Image.fromarray(np.uint8(127.5 * (1 + normal) + .5)).save(root / "plaster_n.png")
