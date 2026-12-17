"""End-to-end calibration of matched diagnostic views and final material tracking."""

import json
from pathlib import Path
import struct
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
from meshwright.finish_review import review
from meshwright.blender import _executable


class FinishReview(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.model = self.root/"sample.mesh"
        (self.root/"metal.mesh").write_text('''pitch = 80um
steel = material("#BBBBBB", 0.25, 0.95)
    .brushing(spacing=pitch,depth=1.5um,direction=30deg,variation=0.018)
''')
        self.model.write_text('''asset Brush:
    include "metal.mesh"
    plate = box(55mm,55mm,4mm).material(steel)
    studio soft(ambient=.1).finish("steel",coat=.2,grain=0.3mm,relief=1um,roughness_variation=.01)
    shot front([0,27mm,120mm],[0,27mm,0],width=160,height=128,studio=soft)
''')

    def test_native(self):
        r = review(self.model, self.root/"native", shot="front")
        self.assertEqual(len(r["views"]), 7)
        self.assertEqual(r["pick"]["id"], "plate")
        s = r["pick"]["design"]["material_source"]
        self.assertTrue(s["source"].endswith("metal.mesh:2"))
        self.assertEqual(s["parameters"][0]["literal"], "80um")
        self.assertEqual(r["pick"]["finish"]["brush"]["spacing_um"], 80)
        for path in r["views"].values():
            self.assertEqual(struct.unpack(">II", Path(path).read_bytes()[16:24]), (160,128))
        self.assertEqual(json.loads(Path(r["manifest"]).read_text()), r)
        with self.assertRaises(FileExistsError):
            review(self.model, self.root/"native", shot="front")

    def test_cycles(self):
        try:
            _executable(None)
        except ValueError as exc:
            self.skipTest(str(exc))
        r = review(self.model, self.root/"comparison", shot="front", cycles=True, samples=1)
        self.assertEqual(struct.unpack(">II", Path(r["views"]["cycles"]).read_bytes()[16:24]), (160,128))
        self.assertIn("cycles_replaces_authored_inputs", r["warnings"])
        override = r["picked_override"]
        self.assertEqual(override["source"], "steel")
        self.assertEqual(override["recipe_origin"], "shot:front")
        self.assertEqual(override["replaces"], ["coat"])
        self.assertAlmostEqual(override["recipe"]["grain_mm"], .3)
        self.assertAlmostEqual(override["recipe"]["relief_um"], 1)


if __name__ == "__main__":
    unittest.main()
