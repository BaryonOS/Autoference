"""Prospective W04.1 reference-only cross-language digest checks."""
import json
from pathlib import Path
import unittest

from research_campaign import digest

FIXTURE = Path(__file__).resolve().parents[1] / "native/contracts/tests/fixtures/w04_1_scenario_identity.json"


class WorkloadScenarioReferenceTests(unittest.TestCase):
    def test_existing_digest_and_material_differences(self):
        fixture = json.loads(FIXTURE.read_text(encoding="utf-8"))
        self.assertEqual(fixture["kind"], "prospective-software-fixture-only")
        self.assertEqual(len(fixture["cases"]), 13)
        allowed = {"schema", "domain", "scenario_version", "seed", "replicate",
                   "environment", "phases", "metric"}
        keys = {}
        for case in fixture["cases"]:
            with self.subTest(case=case["name"]):
                identity = case["identity"]
                self.assertEqual(set(identity), allowed)
                self.assertEqual(identity["schema"], "w04.1-scenario-reference-fixture-v1")
                self.assertEqual(digest(identity), case["sha256"])
                self.assertNotIn(case["name"], keys)
                keys[case["name"]] = case["sha256"]
        self.assertEqual(keys["cpu_reference"], keys["equivalent_object_order"])
        self.assertEqual(len(set(keys.values())), len(keys) - 1)
        inference = next(c["identity"] for c in fixture["cases"]
                         if c["name"] == "inference_descriptor_only")
        self.assertEqual(inference["domain"], "ai-inference")
        self.assertNotIn("model", inference)
