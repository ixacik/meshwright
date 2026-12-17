"""Calibrated reconstruction and review packet checks with Meshwright views."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "python"))
from meshwright.triangulate import triangulate
from meshwright.visual_review import prepare, reveal


class Inspection(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)

    def plan(self, offset=0, baseline=1):
        views = []
        # Point (.25, .125, 0), principal point (200, 200), focal 200px.
        for name, pos, point in [("front", 0, [225, 187.5]),
                                 ("side", baseline, [225-100*baseline, 187.5]),
                                 ("extra", -1, [325+offset, 187.5])]:
            camera = dict(width=400, position=[pos,0,2], target=[pos,0,0], fov=90,
                          landmarks=[dict(name="tip", pixel=point, world=[99,99,99])])
            (self.root / (name+".json")).write_text(json.dumps(camera))
            views.append(dict(name=name, holdout=name=="extra", camera=name+".json"))
        path = self.root / "plan.json"
        path.write_text(json.dumps(dict(views=views)))
        return path

    def test_holdout_has_no_influence(self):
        fit = triangulate(self.plan())
        self.assertTrue(fit["ok"])
        point = fit["landmarks"][0]
        for x, y in zip(point["world_m"], [.25,.125,0]):
            self.assertAlmostEqual(x, y)
        biased = triangulate(self.plan(offset=30))
        self.assertFalse(biased["ok"])
        self.assertEqual(point["world_m"], biased["landmarks"][0]["world_m"])
        self.assertAlmostEqual(30, biased["landmarks"][0]["observations"][-1]["error_px"])
        weak = triangulate(self.plan(baseline=.01))["landmarks"][0]
        self.assertGreater(weak["sigma_m"][2], 90 * point["sigma_m"][2])
        self.assertIn("parallax", triangulate(self.plan(baseline=0))["landmarks"][0]["error"])

    def test_orthographic(self):
        path = self.plan()
        for name, pos, pixel in [("front", [0,0,2], [225,187.5]),
                                 ("side", [2,0,0], [200,187.5])]:
            camera = dict(width=400, projection="orthographic", span=4, position=pos,
                          target=[0,0,0], landmarks=[dict(name="tip", pixel=pixel)])
            (self.root / (name+".json")).write_text(json.dumps(camera))
        fit = triangulate(path)
        self.assertTrue(fit["ok"])
        self.assertEqual(fit["landmarks"][0]["world_m"], [.25,.125,0])
        (self.root / "side.json").write_text(json.dumps(dict(camera, up=[1,0,0])))
        with self.assertRaises(ValueError):
            triangulate(path)

    def test_blind_round_trip(self):
        cli = ROOT/"target/release/meshwright"
        source = self.root/"private.mesh"
        source.write_text('asset Test:\n    p = material()\n    h = 30mm\n    private_part = box(h,h,h).material(p)\n')
        subprocess.run([cli, "observe", source, "--out", self.root/"survey", "--width", "128",
                        "--surface-pixels", "128", "--no-closeups"], check=True, stdout=subprocess.PIPE)
        report = self.root/"survey/lod0/observation.json"
        kit = self.root/"kit"
        images = Path(prepare(kit, [report])["images"])
        self.assertEqual(len(list(images.iterdir())), 4)
        form = images/"review.json"
        self.assertNotIn("private", form.read_text())
        self.assertEqual(len(reveal(kit, report)["unresolved"]), 3)
        rows = json.loads(form.read_text())
        for row in rows:
            row["status"] = "clear"
        form.write_text(json.dumps(rows))
        self.assertTrue(reveal(kit, report)["ok"])
        rows[0].update(status="flagged", issues=[dict(pixel=[64,64], description="Proportions")])
        form.write_text(json.dumps(rows))
        result = reveal(kit, report)
        self.assertFalse(result["ok"])
        request = result["findings"][0]["pick"]
        response = subprocess.run([cli, "agent", source], input='{"op":"reload"}\n'+json.dumps(request)+"\n",
                                  text=True, capture_output=True, check=True)
        picked = json.loads(response.stdout.splitlines()[-1])
        self.assertEqual(picked.get("id"), "private_part", picked)
        self.assertIn("handles", picked)
        mapped = reveal(kit, report, source=source)["findings"][0]
        self.assertEqual(mapped["location"]["id"], "private_part")
        self.assertEqual(mapped["controls"][0]["name"], "h")
        self.assertTrue(mapped["construction_path"])
        source.write_text(source.read_text().replace("30mm", "35mm"))
        with self.assertRaisesRegex(ValueError, "Source changed"):
            reveal(kit, report, source=source)
        rows[0]["issues"][0]["pixel"] = [128,64]
        form.write_text(json.dumps(rows))
        with self.assertRaises(ValueError):
            reveal(kit, report)
        report.write_text(json.dumps(dict(fingerprint="other")))
        with self.assertRaisesRegex(ValueError, "Revision changed"):
            reveal(kit, report)


if __name__ == "__main__":
    unittest.main()
