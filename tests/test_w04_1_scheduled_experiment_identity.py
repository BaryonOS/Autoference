"""W04.1 prospective model-less scheduled comparison vector; no empirical data."""
import json
from pathlib import Path
import unittest

from research_campaign import digest


class ScheduledExperimentIdentityTests(unittest.TestCase):
    def test_exact_schedule_and_identity_chain(self):
        path = (Path(__file__).resolve().parents[1] / "native/core/tests/fixtures"
                / "w04_1_scheduled_experiment_identity.json")
        v = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(v["kind"], "software-fixture")
        for key in ("baseline", "schedule", "context", "cell", "attempt"):
            self.assertEqual(digest(v[key]), v[key + "_sha256"])
            self.assertEqual(digest(dict(reversed(list(v[key].items())))),
                             v[key + "_sha256"])
        self.assertEqual(v["baseline"]["seed"], str(2**64 - 1))
        self.assertFalse(v["baseline"]["inference_extension_required"])
        self.assertNotIn("device_id", v["baseline"])
        self.assertEqual(v["schedule"]["baseline_scenario_sha256"], v["baseline_sha256"])
        for entry in v["schedule"]["entries"]:
            scenario = dict(v["baseline"], seed=entry["seed"], replicate=entry["replicate"])
            self.assertEqual(digest(scenario), entry["scenario_sha256"])
        self.assertEqual(v["context"]["input_schedule_sha256"], v["schedule_sha256"])
        self.assertEqual(v["cell"]["context_sha256"], v["context_sha256"])
        self.assertEqual(v["attempt"]["cell_sha256"], v["cell_sha256"])
        self.assertEqual(v["attempt"]["scenario_content_sha256"],
                         v["schedule"]["entries"][2]["scenario_sha256"])
        reordered = dict(v["schedule"], entries=list(reversed(v["schedule"]["entries"])))
        self.assertNotEqual(digest(reordered), v["schedule_sha256"])
