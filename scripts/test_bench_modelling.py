"""Synthetic scorer fixtures only. No benchmark results are written to the project."""
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

import bench_modelling as bench


def mock_run(task, workflow):
    return dict(task=task, workflow=workflow, reference_set="R", agent="A", reviewer="B",
                evidence="test", tokens=110, seconds=100, edit_tokens=30, edit_seconds=20,
                corrections=0, failed_attempts=1, docs_lookups=2, geometry_defects=3,
                human_only_defects=1, visual_score=3, blind_review=True, all_context_counted=True)


def trial(task, workflow):
    return dict(mock_run(task, workflow), edit_withheld=True, edit_survived=True,
                conditions="fixed rig", first_shape_seconds=30, tool_calls=31,
                manual_coordinates=12, external_scripts=0, false_positives=0,
                unseen_score=4, reference_score=3.5)


def score(rows, blind=True):
    with tempfile.TemporaryDirectory() as d:
        path = Path(d) / "records.jsonl"
        path.write_text("".join(json.dumps(r) + "\n" for r in rows))
        return bench.score(path, blind)


class Benchmarks(unittest.TestCase):
    def cards(self, *args):
        return json.loads(subprocess.check_output([sys.executable, bench.__file__, *args]))

    def test_blind_cards_do_not_disclose_other_stages(self):
        for arg, fields, count in [
            ("--briefs", {"task", "workflow", "brief"}, 45),
            ("--edits", {"task", "workflow", "edit"}, 45),
            ("--rubrics", {"task", "review"}, 15),
        ]:
            cards = self.cards("--blind", arg)
            self.assertEqual(len(cards), count)
            self.assertTrue(all(set(c) == fields for c in cards))
            self.assertEqual(len({c["task"] for c in cards}), 15)

    def test_old_suite_stays_compatible(self):
        cards = self.cards("--briefs")
        self.assertEqual(len(cards), 12)
        self.assertTrue(all({"brief", "edit", "review"} <= set(c) for c in cards))
        rows = [mock_run(c["task"], c["workflow"]) for c in cards]
        result = score(rows, blind=False)
        self.assertTrue(result["complete"])
        self.assertNotIn("paired", result)

    def test_comparison_only_uses_complete_matched_subjects(self):
        workflows = bench.WORKFLOWS
        rows = [trial("oak", w) for w in workflows]
        rows += [dict(trial("coast", w), seconds=200, edit_survived=False) for w in workflows]
        rows += [dict(trial("hand", workflows[0]), seconds=999)]
        report = score(rows)
        self.assertFalse(report["complete"])
        self.assertEqual(len(report["missing"]), 38)
        self.assertEqual(set(report["paired"]["tasks"]), {"oak", "coast"})
        for result in report["paired"]["workflows"].values():
            self.assertEqual(result["total_seconds"], 170)
            self.assertEqual(result["edit_survived"], 0.5)
            self.assertEqual(result["total_tokens"], 140)
        self.assertEqual(score(rows[:2])["paired"]["workflows"], {})

    def test_incomplete_blind_evidence_is_rejected(self):
        a,b = [trial("watch", w) for w in bench.WORKFLOWS[:2]]
        for changes in (dict(conditions="different"), dict(unseen_score=6),
                        dict(first_shape_seconds=101), dict(edit_survived=1),
                        dict(edit_withheld=False), dict(tool_calls=False),
                        dict(geometry_defects=-1), dict(false_positives=0.25)):
            with self.subTest(changes=changes):
                with self.assertRaises(ValueError):
                    score([a, dict(b, **changes)])


if __name__ == "__main__":
    unittest.main()
