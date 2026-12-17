"""Reproduce the widened housing regression in a private copy and exercise fit guards."""
import json
from pathlib import Path
import shutil
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
from meshwright.fit_sections import fit


class SectionFit(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.source = self.root / "study.mesh"
        self.plan = self.root / "reference.json"
        self.source.write_text('asset Study:\n    include "support.mesh"\n', encoding="utf-8")
        (self.root / "support.mesh").write_text(
            'coating = material()\n'
            'shell = loft([[0mm,100mm,7cm,5mm],[50mm,100mm,7cm,5mm],'
            '[100mm,100mm,7cm,5mm]]).material(coating)\n', encoding="utf-8")

    def run_fit(self, axis, stations, **kwargs):
        self.plan.write_text(json.dumps({"silhouettes": [
            dict(part="shell", axis=axis, tolerance_mm=.1, stations_mm=stations)
        ]}), encoding="utf-8")
        return fit(self.source, self.plan, self.root/"fit", **kwargs)

    def test_depth_conversion(self):
        r = self.run_fit("z", [[50, -30, 30]])
        self.assertEqual(r["state"], "verified_proposal")
        self.assertEqual(r["control"], "shell.station[1].depth")
        self.assertEqual(r["unit"], "cm")
        self.assertAlmostEqual(r["proposed"], 6.0, places=4)
        self.assertTrue(r["prepare_args"])
        self.assertLessEqual(r["after_error_mm"], .1)

    def test_step_limit_blocks_incomplete_fit(self):
        r = self.run_fit("x", [[50, -30, 30]], max_step_mm=5.)
        self.assertTrue(r["bounded"])
        self.assertAlmostEqual(r["proposed"], 95.)
        self.assertEqual(r["state"], "improved_but_blocked")
        self.assertFalse(r["ok"])
        self.assertIsNone(r["prepare_args"])
        obs = json.loads(Path(r["observation"]).read_text())
        self.assertNotIn("prepare_args", obs["proposal"])
        self.assertFalse(obs["proposal"]["sections_review"]["ok"])

    def test_missing_station(self):
        r = self.run_fit("x", [[150, -30, 30]])
        self.assertEqual(r["state"], "missing_section")
        self.assertFalse(r["ok"])

    def test_shift_is_not_width(self):
        r = self.run_fit("x", [[50, -25, 45]])
        self.assertEqual(r["state"], "needs_center_control")
        self.assertFalse(r["ok"])

    def test_widened_espresso_housing(self):
        examples = ROOT/"examples"
        for path in [examples/"LineaBar.mesh", examples/"LineaBar.review.json",
                     examples/"materials/factory.mesh", *(examples/"linea").glob("*.mesh")]:
            dest = self.root/path.relative_to(examples)
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, dest)
        module = self.root/"linea/mill.mesh"
        text = module.read_text()
        altered = text.replace("141mm,149mm", "141mm,209mm")
        self.assertNotEqual(altered, text)
        module.write_text(altered)
        self.plan.write_text(json.dumps({"silhouettes": [
            dict(part="grinder_case", axis="x", tolerance_mm=1.,
                 stations_mm=[[141, -74.5, 74.5], [258, -63.5, 63.5]])
        ]}))
        r = fit(self.root/"LineaBar.mesh", self.plan, self.root/"fit", protect=["tablecup_ear"])
        self.assertTrue(r["ok"], r)
        self.assertEqual(r["control"], "case.station[3].width")
        self.assertEqual(r["changed"], {"count": 1, "parts": ["grinder_case"]})
        self.assertAlmostEqual(r["before_error_mm"], 30., places=3)
        self.assertAlmostEqual(r["after_error_mm"], 0., places=3)
        self.assertAlmostEqual(r["proposed"], 149., places=3)
        self.assertEqual(module.read_text(), altered)
        self.assertFalse(r["committed"])


if __name__ == "__main__":
    unittest.main()
