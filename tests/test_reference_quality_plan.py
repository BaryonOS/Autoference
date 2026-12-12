"""Independent Python golden vectors for the native RQ-P1 plan digest."""

import copy
import hashlib
import itertools
import json
from pathlib import Path
import struct
import unittest

from reference_quality import evaluate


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


    def test_quality_verdicts_match_native_vectors(self):
        manifest = json.loads(FIXTURE.read_text(encoding="utf-8"))
        vectors_path = FIXTURE.with_name("reference_quality_verdicts_v1.json")
        vectors = json.loads(vectors_path.read_text(encoding="utf-8"))
        for vector, renamed_ids in itertools.product(vectors, (False, True)):
            with self.subTest(vector=vector["name"], renamed_ids=renamed_ids):
                plan = copy.deepcopy(manifest["plan"])
                if renamed_ids:
                    for index, case in enumerate(plan["held_out_cases"]):
                        case["id"] = f"renamed-held-{index}"
                batch = {
                    "protocol": plan["protocol"],
                    "plan_id": plan["plan_id"],
                    "plan_sha256": plan_sha256(plan) if renamed_ids else manifest["sha256"],
                    "scope": plan["scope"],
                    "observations": [
                        {"case_id": case["id"], "repeat": repeat, "seed": seed, "output": output}
                        for repeat, seed in enumerate(plan["repeat_seeds"])
                        for case, output in zip(
                            plan["held_out_cases"], ("correct", [0.0, 1.0]), strict=True,
                        )
                    ],
                }
                reference, candidate = copy.deepcopy(batch), copy.deepcopy(batch)
                for side, arm in (("reference", reference), ("candidate", candidate)):
                    for index, value in vector.get(f"{side}_outputs", []):
                        arm["observations"][index]["output"] = value
                candidate["scope"].update(vector.get("candidate_scope", {}))
                if "first_candidate_seed" in vector:
                    candidate["observations"][0]["seed"] = vector["first_candidate_seed"]
                if vector.get("relative_bits_delta"):
                    rule = plan["held_out_cases"][1]["rule"]
                    rule["relative_f64_bits"] += vector["relative_bits_delta"]
                    changed = plan_sha256(plan)
                    self.assertNotEqual(changed, reference["plan_sha256"])
                    if vector.get("rebind_changed_plan"):
                        reference["plan_sha256"] = candidate["plan_sha256"] = changed
                if vector.get("overlap_split"):
                    plan["tuning_case_ids"].append(plan["held_out_cases"][0]["id"])
                rows = candidate["observations"]
                if vector.get("remove_last_candidate_row"):
                    rows.pop()
                if vector.get("duplicate_first_candidate_row"):
                    rows[-1] = rows[0]
                if vector.get("reverse_candidate_rows"):
                    rows.reverse()
                self.assertEqual(evaluate(plan, reference, candidate), vector["verdict"])


if __name__ == "__main__":
    unittest.main()
