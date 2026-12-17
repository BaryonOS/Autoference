"""The committed O03.1 repeated-prefix vectors equal a fresh run of their
Python v6 generator. Synthetic bytes only: no model, network or process."""
import importlib.util
import json
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location(
    "o03_1_repetition_vectors", ROOT / "tools/o03_1_repetition_vectors.py")
GENERATOR = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(GENERATOR)


class RepetitionVectorTests(unittest.TestCase):
    def test_committed_fixture_matches_python_reference(self):
        committed = json.loads(GENERATOR.FIXTURE.read_text(encoding="utf-8"))
        self.assertEqual(committed, json.loads(GENERATOR.render()))
        # Each changed protocol parameter changes every identity.
        a, b = committed["identities"]
        self.assertNotEqual(a["protocol_id"], b["protocol_id"])
        self.assertNotEqual(a["metric_ids"]["cold"]["gen"], b["metric_ids"]["cold"]["gen"])
        self.assertEqual(len(committed["steps"]), 9)


if __name__ == "__main__":
    unittest.main()
