"""Run after cargo build --locked with python3 -B scripts/test_cloth.py."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
from meshwright import Asset
from meshwright.cloth import drape

CLI = os.environ.get("MESHWRIGHT_CLI", str(ROOT / "target/debug/meshwright"))


class Cloth(unittest.TestCase):
    def test_curved_support_reproducibility_and_native_compilation(self):
        def hill(x, z):
            return max(0, .1-.8*(x*x+z*z))

        options = dict(cells=(8, 6), thickness=.003, floor=hill, pins={(0, 0): .07})
        sheet = drape(.8, .6, **options)
        self.assertEqual(sheet, drape(.8, .6, **options))
        self.assertGreater(sheet.contacts, 0)
        self.assertLess(sheet.last_motion, .001)
        self.assertGreater(sheet.sampled_penetration, 0.)
        self.assertEqual(sheet.points[63], (-.4, .07, -.3))
        for (x, y, z), (u, v, w) in zip(sheet.points, sheet.points[63:]):
            self.assertEqual((x, z), (u, w))
            self.assertAlmostEqual(y-v, .003)
            self.assertGreaterEqual(v, hill(u, w))
        model = Asset("Cloth", cli=CLI)
        sheet.add(model, "cloth").material(model.material("linen"))
        self.assertEqual(model.check(strict=True)["triangles"], 4*(8*6+8+6))
        data = {"name":"Cloth", "materials":{"linen":{"color":"#999999","roughness":0.55}},
                "parts":[{"id":"cloth", "material":"linen", "form":sheet.form()}]}
        with tempfile.TemporaryDirectory() as d:
            source = Path(d)/"sheet.json"
            source.write_text(json.dumps(data))
            out = subprocess.run([CLI, "check", str(source), "--summary", "--strict"],
                                 capture_output=True, text=True)
            self.assertEqual(out.returncode, 0, out.stderr + out.stdout)

    def test_sag_and_floor(self):
        resting = drape(.5, .5, cells=(6, 6), floor=.03)
        self.assertEqual(resting.contacts, 49)
        self.assertLess(resting.max_strain, 1e-10)
        self.assertEqual(resting.sampled_penetration, 0.)
        sheet = drape(.5, .5, cells=(6, 6), pins={(0, 0):.08, (6, 0):.08})
        self.assertLess(sheet.points[49+3][1], .08)
        self.assertGreater(sheet.max_strain, 0)

    def test_invalid_budget_colliders_and_pins(self):
        for options in ({"floor":lambda x,z:float("nan")}, {"dt":0}, {"bend":1.1},
                        {"thickness":0}, {"center":(0, float("inf"), 0)},
                        {"cells":(96,96), "steps":900}, {"pins":{(99,0):1}},
                        {"pins":{(0,0):-.1}}, {"gravity":float("inf")}):
            with self.subTest(options=options), self.assertRaises(ValueError):
                drape(.5, .5, **options)


if __name__ == "__main__":
    unittest.main()
