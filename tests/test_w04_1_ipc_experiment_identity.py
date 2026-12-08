"""W04.1 prospective IPC comparison identity fixture, not empirical evidence."""
import json
from pathlib import Path
import unittest

from research_campaign import digest


class IpcExperimentIdentityTests(unittest.TestCase):
    def test_shared_declared_identity_chain(self):
        path = (Path(__file__).resolve().parents[1] / "native/core/tests/fixtures"
                / "w04_1_ipc_experiment_identity.json")
        v = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(v["kind"], "software-fixture")
        for key in ("scenario", "context", "cell", "attempt"):
            self.assertEqual(digest(v[key]), v[key + "_sha256"])
            self.assertEqual(digest(dict(reversed(list(v[key].items())))),
                             v[key + "_sha256"])
        self.assertEqual(v["scenario"]["seed"], str(2**64 - 1))
        self.assertEqual(v["context"]["scenario_sha256"], v["scenario_sha256"])
        self.assertEqual(v["cell"]["context_sha256"], v["context_sha256"])
        self.assertEqual(v["attempt"]["cell_sha256"], v["cell_sha256"])
        self.assertEqual(v["attempt"]["scenario_content_sha256"], v["scenario_sha256"])
        other = dict(v["attempt"], ordinal=2)
        self.assertNotEqual(digest(other), v["attempt_sha256"])
        self.assertFalse(v["scenario"]["inference_extension_required"])
        self.assertNotIn("device_id", v["scenario"])
