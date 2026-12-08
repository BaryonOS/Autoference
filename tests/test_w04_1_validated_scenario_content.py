"""W04.1 validated-scenario content reference: software fixture only."""
import json
from pathlib import Path
import unittest

from research_campaign import digest


class ValidatedScenarioContentTests(unittest.TestCase):
    def test_shared_vector(self):
        path = (Path(__file__).resolve().parents[1] / "native/core/tests/fixtures"
                / "w04_1_validated_scenario_content.json")
        vector = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(vector["kind"], "software-fixture")
        content = vector["content"]
        self.assertEqual(content["seed"], str(2**64 - 1))
        self.assertEqual(digest(content), vector["sha256"])
        self.assertEqual(digest(dict(reversed(list(content.items())))), vector["sha256"])
        self.assertFalse(content["inference_extension_required"])
        self.assertNotIn("model", content)
        self.assertNotIn("device_id", content)
