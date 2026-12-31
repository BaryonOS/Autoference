"""Regression checks for the fixed acceptance rubric and generated progress."""
import copy
import datetime
import json
import unittest
from tools import progress


class ProgressTests(unittest.TestCase):
    def setUp(self):
        self.data = json.loads((progress.ROOT / "docs/progress.json").read_text(encoding="utf-8"))

    def test_checked_in_views_and_assessments(self):
        progress.assessments(self.data)
        for name, value in progress.views(self.data).items():
            self.assertEqual((progress.ROOT / name).read_text(encoding="utf-8"), value, name)

    def test_old_register_warns_and_fresh_register_does_not(self):
        day = datetime.date
        self.assertEqual("", progress.age_warning({"assessment_date": "2026-12-01"}, day(2026, 12, 15)))
        self.assertIn("15 days old", progress.age_warning({"assessment_date": "2026-12-01"}, day(2026, 12, 16)))

    def test_fixed_denominator(self):
        changed = copy.deepcopy(self.data)
        changed["tracks"][0]["points"] += 1
        with self.assertRaises(ValueError):
            progress.validate(changed)

    def test_cycle_and_missing_prerequisite(self):
        changed = copy.deepcopy(self.data)
        task = changed["tracks"][0]["gates"][0]["tasks"][0]
        task["depends_on"] = [task["id"]]
        with self.assertRaises(ValueError):
            progress.validate(changed)
        task["depends_on"] = ["X99.1"]
        with self.assertRaises(ValueError):
            progress.validate(changed)

    def test_no_partial_or_unsupported_acceptance(self):
        changed = copy.deepcopy(self.data)
        gate = changed["tracks"][0]["gates"][0]
        gate["tasks"][0]["status"] = "open"
        with self.assertRaises(ValueError):
            progress.validate(changed)
        gate["tasks"][0]["status"] = "done"
        gate["evidence"] = []
        with self.assertRaises(ValueError):
            progress.validate(changed)

    def test_done_task_requires_own_evidence(self):
        changed = copy.deepcopy(self.data)
        changed["tracks"][0]["gates"][0]["tasks"][0]["evidence"] = []
        with self.assertRaises(ValueError):
            progress.validate(changed)

    def test_started_task_requires_finished_prerequisites(self):
        changed = copy.deepcopy(self.data)
        tasks = [t for k in changed["tracks"] for g in k["gates"] for t in g["tasks"]]
        by_id = {t["id"]: t for t in tasks}
        waiting = next((t for t in tasks if t["status"] == "open" and any(by_id[d]["status"] != "done" for d in t["depends_on"])), None)
        if waiting is not None:
            waiting["status"] = "in_progress"
            with self.assertRaises(ValueError):
                progress.validate(changed)
