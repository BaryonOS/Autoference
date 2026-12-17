"""The committed H03 CPU reserve vectors equal a fresh run of Python
`hardware.topology()` over their synthetic sysfs trees; nothing recorded
comes from the host."""
import importlib.util
import json
from pathlib import Path
import unittest

ROOT = Path(__file__).resolve().parents[1]
SPEC = importlib.util.spec_from_file_location("cpu_reserve_vectors", ROOT / "tools/cpu_reserve_vectors.py")
GENERATOR = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(GENERATOR)


class CpuReserveVectorTests(unittest.TestCase):
    def test_committed_fixture_matches_python_reference(self):
        committed = json.loads(GENERATOR.FIXTURE.read_text(encoding="utf-8"))
        self.assertEqual(committed, json.loads(GENERATOR.render()))
        outcomes = [case["expected"] for case in committed["cases"]]
        # Both the refusal below three physical cores and the two-core reserve occur.
        self.assertIn(None, outcomes)
        self.assertTrue(any(o and len(o["reserved"]) == 4 for o in outcomes))


if __name__ == "__main__":
    unittest.main()
