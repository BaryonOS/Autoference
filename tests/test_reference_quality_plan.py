"""Independent Python golden vectors for the native RQ-P1 plan digest."""

import hashlib
import json
from pathlib import Path
import struct
import unittest


FIXTURE = (
    Path(__file__).resolve().parents[1]
    / "native/contracts/tests/fixtures/reference_quality_plan_v1.json"
)


def plan_sha256(plan):
    canonical = json.dumps(plan, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
    return hashlib.sha256(canonical.encode("ascii")).hexdigest()


class ReferenceQualityPlanTests(unittest.TestCase):
    def test_exact_fingerprint_binds_seed_order_and_binary64_tolerance(self):
        fixture = json.loads(FIXTURE.read_text(encoding="utf-8"))
        plan = fixture["plan"]
        self.assertEqual(plan["repeat_seeds"], [2**64 - 1, 2**53 + 1])
        rule = plan["held_out_cases"][1]["rule"]
        for field, tolerance in (("absolute_f64_bits", 1e-6), ("relative_f64_bits", 1e-4)):
            self.assertEqual(rule[field], struct.unpack(">Q", struct.pack(">d", tolerance))[0])

        self.assertEqual(plan_sha256(plan), fixture["sha256"])
        plan["repeat_seeds"].reverse()
        self.assertEqual(plan_sha256(plan), fixture["reordered_seeds_sha256"])
        plan["repeat_seeds"].reverse()

        rule["relative_f64_bits"] += 1
        self.assertEqual(plan_sha256(plan), fixture["adjacent_tolerance_sha256"])


if __name__ == "__main__":
    unittest.main()
