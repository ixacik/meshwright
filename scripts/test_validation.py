"""Integration checks with the real proposal-only fit-shape CLI."""
import json
from pathlib import Path
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
from meshwright import MeshError
from meshwright.validation import validate


class Validation(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        root = Path(work.name)
        self.model = root / "subject.mesh"
        self.model.write_text("""asset Test:
    paint = material()
    height = 250mm
    tower = box(.1,height,.1).material(paint)
""")
        self.camera = dict(position=[0, .5, 2], target=[0, .5, 0],
                           projection="orthographic", width=128, span=2,
                           landmarks=[dict(name="tip", anchor="tower.top", pixel=[64, 64])])
        (root / "front.json").write_text(json.dumps(self.camera))
        self.match = root / "plan.json"
        self.plan = dict(target_px=.01, require_holdout=True,
                         controls=[dict(name="height", min=100, max=900)],
                         views=[dict(name="front", camera="front.json"),
                                dict(name="side", camera=dict(self.camera, position=[2,.5,0])),
                                dict(name="back", holdout=True,
                                     camera=dict(self.camera, position=[0,.5,-2]), weight=1e5)])

    def run_plan(self, **kw):
        self.match.write_text(json.dumps(self.plan))
        before = {p: p.read_bytes() for p in self.match.parent.iterdir()}
        try:
            return validate(self.model, self.match, **kw)
        finally:
            self.assertEqual(before, {p: p.read_bytes() for p in self.match.parent.iterdir()})

    def test_fixed_view_never_used_for_training(self):
        report = self.run_plan()
        self.assertTrue(report["ok"])
        self.assertEqual([v["rms_px"]["n"] for v in report["views"]], [1,1,2])
        self.assertEqual(report["controls"][0]["values"]["median"], 500)
        self.plan["views"][2]["camera"]["landmarks"] = [
            dict(name="tip", anchor="tower.top", pixel=[64,88])]
        report = self.run_plan()
        self.assertFalse(report["ok"])
        self.assertEqual(report["views"][2]["rms_px"]["maximum"], 24)
        self.assertEqual(report["controls"][0]["values"]["median"], 500)
        self.assertTrue(report["stable"])

    def test_detects_ambiguous_control(self):
        self.plan["views"][1]["camera"]["landmarks"] = [
            dict(name="tip", anchor="tower.top", pixel=[64,80])]
        report = self.run_plan()
        self.assertFalse(report["stable"])
        self.assertAlmostEqual(report["controls"][0]["spread_fraction"], .3125)
        self.assertTrue(self.run_plan(max_spread=.4)["stable"])

    def test_rejects_bad_inputs(self):
        self.plan["views"][1]["fit_camera"] = True
        with self.assertRaisesRegex(ValueError, "freeze"):
            self.run_plan()
        self.plan["views"][1].pop("fit_camera")
        self.plan["controls"][0]["name"] = "missing"
        with self.assertRaisesRegex(MeshError, "Fold front"):
            self.run_plan()
        self.plan["views"].pop(1)
        with self.assertRaisesRegex(ValueError, "training views"):
            self.run_plan()


if __name__ == "__main__":
    unittest.main()
