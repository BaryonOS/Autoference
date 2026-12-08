"""C04.1 independent synthetic target-stratum fixtures, not empirical tests."""
import dataclasses
import json
import unittest

from collective.learning import baseline as b
from collective.learning import strata_fixture as s


class CollectiveTargetStrataTests(unittest.TestCase):
    def setUp(self):
        self.rows = b.generated()
        self.cpu = "cpu-proxy-work"
        self.decode = "inference-proxy-decode"
        self.prefill = "inference-proxy-prefill"

    def test_exact_target_partition_and_deterministic_snapshot(self):
        decode = tuple(dataclasses.replace(r, target=r.target * 3)
                       if r.target is not None else r for r in self.rows)
        original = s.study({self.cpu: self.rows, self.decode: decode})
        self.assertEqual(original, s.study({
            self.decode: tuple(reversed(decode)),
            self.cpu: tuple(reversed(self.rows)),
        }))
        payload = json.loads(original.canonical_text)["payload"]
        self.assertIs(payload["production_eligible"], False)
        scopes = payload["strata"]
        self.assertNotEqual(scopes[self.cpu]["target"], scopes[self.decode]["target"])
        self.assertNotEqual(scopes[self.cpu]["dataset_sha256"],
                            scopes[self.decode]["dataset_sha256"])
        x = next(r.x for r in self.rows if r.split == "train" and r.outcome == "ok")
        cpu = original.recommend(self.cpu, x)
        ai = original.recommend(self.decode, x)
        self.assertIsNotNone(cpu)
        self.assertIsNotNone(ai)
        self.assertAlmostEqual(ai["prediction"], cpu["prediction"] * 3)
        self.assertNotEqual(cpu["target"], ai["target"])
        self.assertIs(ai["production_eligible"], False)
        self.assertIsNone(original.recommend(self.prefill, x))

    def test_sparse_rare_stratum_retained_without_borrowing(self):
        sparse = tuple(r for r in self.rows if r.group == 0)
        only = s.study({self.decode: self.rows, self.cpu: sparse})
        scopes = json.loads(only.canonical_text)["payload"]["strata"]
        self.assertEqual(scopes[self.cpu]["status"], "abstain_sparse")
        self.assertEqual(scopes[self.cpu]["counts"]["train"]["rows"], len(sparse))
        self.assertEqual(scopes[self.cpu]["counts"]["train"]["successful_fixture_groups"], 1)
        self.assertIsNone(scopes[self.cpu]["snapshot"])
        self.assertIsNone(only.recommend(self.cpu, sparse[0].x))
        self.assertEqual(scopes[self.decode]["status"], "fitted")
        self.assertIsNone(only.recommend(self.decode, (10000,) * len(b.FEATURES)))
        self.assertIsNone(only.recommend("unknown-target", sparse[0].x))

    def test_negative_attempt_changes_dataset_not_successful_fit(self):
        original = s.study({self.cpu: self.rows})
        # Change only a known unsuccessful attempt's coded outcome.
        idx = next(i for i, r in enumerate(self.rows) if r.outcome == "rejected")
        changed = list(self.rows)
        changed[idx] = dataclasses.replace(changed[idx], outcome="failed")
        first = json.loads(original.canonical_text)["payload"]["strata"][self.cpu]
        second = json.loads(s.study({self.cpu: changed}).canonical_text)["payload"]["strata"][self.cpu]
        self.assertNotEqual(first["dataset_sha256"], second["dataset_sha256"])
        self.assertEqual(first["snapshot"]["payload"]["model"],
                         second["snapshot"]["payload"]["model"])
        split = changed[idx].split
        self.assertEqual(second["counts"][split]["outcomes"]["failed"],
                         first["counts"][split]["outcomes"]["failed"] + 1)
        self.assertEqual(first["counts"][split]["outcomes"]["ok"],
                         second["counts"][split]["outcomes"]["ok"])
        self.assertEqual(original, s.study({self.cpu: self.rows}))

    def test_malformed_sources_duplicate_cells_and_total_budget_refused(self):
        row = self.rows[0]
        for rows in (
            (dataclasses.replace(row, source="empirical"),),
            (dataclasses.replace(row, source="predecessor"),),
            (dataclasses.replace(row, outcome="failed", target=0),),
            (dataclasses.replace(row, x=(float("nan"),) * len(b.FEATURES)),),
            (row, row),
        ):
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                s.study({self.cpu: rows})
        with self.assertRaises(ValueError):
            s.study({"actual-empirical-target": self.rows})
        with self.assertRaises(ValueError):
            s.study({self.cpu: self.rows * 5})
        with self.assertRaises(ValueError):
            s.study({self.cpu: []})

    def test_report_copy_cannot_change_immutable_local_study(self):
        study = s.study({self.cpu: self.rows})
        document = json.loads(study.canonical_text)
        self.assertEqual(document["sha256"], b.digest(document["payload"]))
        document["payload"]["strata"][self.cpu]["target"] = "artificial_decode_rate_index"
        with self.assertRaises(dataclasses.FrozenInstanceError):
            study.canonical_text = b.canonical(document)
        self.assertEqual(study, s.study({self.cpu: self.rows}))
        with self.assertRaises(ValueError):
            s.FixtureStudy(study.canonical_text)
        x = next(r.x for r in self.rows if r.split == "train" and r.outcome == "ok")
        self.assertEqual(study.recommend(self.cpu, x)["target"],
                         "artificial_work_rate_index")


if __name__ == "__main__":
    unittest.main()
