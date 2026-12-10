"""C04.2 independent frozen cohort and fallback comparison software tests."""
import dataclasses
import json
import statistics
import unittest

from collective.learning import baseline as b
from collective.learning.holdout_fixture import FrozenFixtureCohort


class FrozenHoldoutTests(unittest.TestCase):
    def setUp(self):
        self.rows = b.generated()
        self.scope = "cpu-proxy-work"
        self.model = b.calibrate(b.fit(self.rows), self.rows)
        self.cohort = FrozenFixtureCohort(self.scope, self.rows)

    def test_fallback_metrics_include_all_successful_evaluation_rows(self):
        result = self.cohort.evaluate(self.scope, self.model, self.rows)
        target = [r for r in self.rows if r.split == "evaluation" and r.outcome == "ok"]
        expected = []
        groups = {}
        for row in target:
            prediction = b.recommend(self.model, row.x)
            point = (prediction["prediction"] if prediction is not None
                     else self.model["median_baseline"])
            loss = abs(row.target - point)
            expected.append(loss)
            groups.setdefault(row.group, []).append(loss)
        self.assertAlmostEqual(result["kernel_with_median_fallback_mae_all"],
                               statistics.fmean(expected))
        self.assertAlmostEqual(result["kernel_with_median_fallback_group_macro_mae"],
                               statistics.fmean(statistics.fmean(v) for v in groups.values()))
        self.assertEqual(result["evaluation"]["evaluated"], len(target))
        self.assertEqual(result["evaluation"]["evaluated"],
                         result["evaluation"]["accepted"] + result["evaluation"]["abstained"])
        self.assertAlmostEqual(result["median_mae_all"],
                               result["evaluation"]["median_mae_all"])
        self.assertIs(result["production_eligible"], False)
        data = json.loads(self.cohort.canonical_text)
        self.assertEqual(data["sha256"], b.digest(data["payload"]))
        self.assertEqual(result["cohort_sha256"], data["sha256"])
        self.assertEqual(result["model_sha256"], b.digest(self.model))
        self.assertEqual(len(data["payload"]["evaluation"]),
                         sum(r.split == "evaluation" for r in self.rows))

    def test_frozen_cohort_rejects_mutation_and_wrong_target(self):
        evaluation = [i for i, r in enumerate(self.rows) if r.split == "evaluation"]
        positive = next(i for i in evaluation if self.rows[i].outcome == "ok")
        negative = next(i for i in evaluation if self.rows[i].outcome != "ok")
        for idx, changes in (
            (positive, {"target": self.rows[positive].target + 1}),
            (positive, {"group": 99}),
            (negative, {"outcome": "failed" if self.rows[negative].outcome != "failed" else "interrupted"}),
        ):
            changed = list(self.rows)
            changed[idx] = dataclasses.replace(changed[idx], **changes)
            with self.subTest(changes=changes), self.assertRaisesRegex(ValueError, "cohort mismatch"):
                self.cohort.evaluate(self.scope, self.model, changed)
        with self.assertRaisesRegex(ValueError, "cohort mismatch"):
            self.cohort.evaluate("inference-proxy-decode", self.model, self.rows)
        reordered = tuple(r for r in self.rows if r.split != "evaluation") + tuple(
            reversed([self.rows[i] for i in evaluation]))
        self.assertEqual(self.cohort, FrozenFixtureCohort(self.scope, reordered))
        self.cohort.evaluate(self.scope, self.model, reordered)

    def test_training_evolution_does_not_change_frozen_evaluation(self):
        new = self.rows + (b.Fixture(20, "train", (32, 99, 100, 8, 50, 3), "ok", 60),)
        model = b.calibrate(b.fit(new), new)
        new_cohort = FrozenFixtureCohort(self.scope, new)
        self.assertEqual(self.cohort.canonical_text, new_cohort.canonical_text)
        result = self.cohort.evaluate(self.scope, model, new)
        self.assertNotEqual(model["training_sha256"], self.model["training_sha256"])
        self.assertEqual(result["reference_training_sha256"], self.model["training_sha256"])
        with self.assertRaisesRegex(ValueError, "Training snapshot mismatch"):
            self.cohort.evaluate(self.scope, self.model, new)

    def test_candidate_cannot_move_reference_or_abstention_fallback(self):
        shifted = tuple(dataclasses.replace(row, target=64)
                        if row.split == "train" and row.outcome == "ok" else row
                        for row in self.rows)
        candidate = b.calibrate(b.fit(shifted), shifted)
        result = self.cohort.evaluate(self.scope, candidate, shifted)
        original = self.cohort.evaluate(self.scope, self.model, self.rows)
        self.assertIs(result["fixture_candidate_not_worse"], False)
        self.assertGreater(result["harmed_fixture_groups"], 0)
        self.assertEqual(result["reference_median"], self.model["median_baseline"])
        self.assertEqual(result["median_mae_all"], original["median_mae_all"])
        self.assertGreater(result["evaluation"]["median_mae_all"], result["median_mae_all"])

        losses = []
        for row in shifted:
            if row.split != "evaluation" or row.outcome != "ok":
                continue
            prediction = b.recommend(candidate, row.x)
            point = self.model["median_baseline"] if prediction is None else prediction["prediction"]
            losses.append(abs(row.target - point))
        self.assertGreater(result["evaluation"]["accepted"], 0)
        self.assertGreater(result["evaluation"]["abstained"], 0)
        self.assertAlmostEqual(result["kernel_with_median_fallback_mae_all"],
                               statistics.fmean(losses))

    def test_exact_context_leak_cannot_hide_behind_distinct_group(self):
        training = next(r for r in self.rows if r.split == "train")
        leaked = self.rows + (dataclasses.replace(training, group=99, split="evaluation"),)
        b.validate(leaked)  # Existing group-only validator is insufficient here.
        with self.assertRaisesRegex(ValueError, "context leakage"):
            FrozenFixtureCohort(self.scope, leaked)

    def test_all_abstentions_use_fallback_but_do_not_pass_comparison(self):
        far = tuple(dataclasses.replace(r, x=(9000 + r.group, 9000, 9000) + r.x[3:])
                    if r.split == "evaluation" else r for r in self.rows)
        cohort = FrozenFixtureCohort(self.scope, far)
        result = cohort.evaluate(self.scope, self.model, far)
        self.assertEqual(result["evaluation"]["accepted"], 0)
        self.assertEqual(result["median_mae_all"],
                         result["kernel_with_median_fallback_mae_all"])
        self.assertIs(result["fixture_candidate_not_worse"], False)

    def test_poorer_prediction_cannot_pass_even_with_same_training(self):
        # Fabricate a new evaluation cohort in which the existing median
        # comparator is exact. This is a counterexample, not empirical data.
        worse = tuple(dataclasses.replace(r, target=self.model["median_baseline"])
                      if r.split == "evaluation" and r.outcome == "ok" else r
                      for r in self.rows)
        cohort = FrozenFixtureCohort(self.scope, worse)
        result = cohort.evaluate(self.scope, self.model, worse)
        self.assertEqual(result["median_mae_all"], 0)
        self.assertGreater(result["kernel_with_median_fallback_mae_all"], 0)
        self.assertGreater(result["harmed_fixture_groups"], 0)
        self.assertIs(result["fixture_candidate_not_worse"], False)


if __name__ == "__main__":
    unittest.main()
