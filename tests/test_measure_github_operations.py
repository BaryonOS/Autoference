"""Fixture checks for the offline operations measurement comparison."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from tools.measure_github_operations import compare


def window(day, *, hours=10, metrics=None, **changes):
    return {
        "version": 1,
        "cohort": "repo-main-prs",
        "method": "continuous-observation-v1",
        "start": f"2026-12-{day:02d}T00:00:00Z",
        "end": f"2026-12-{day + 1:02d}T00:00:00Z",
        "pr_hours": hours,
        "evidence": f"run-{day}",
        "metrics": metrics or {},
        **changes,
    }


class ComparisonTests(unittest.TestCase):
    def test_comparison_normalizes_workload_before_checking_target(self):
        before = window(1, hours=10, metrics={"routine_ai_interventions": 20, "rest_requests": 240})
        after = window(2, hours=20, metrics={"routine_ai_interventions": 4, "rest_requests": 160})
        report = compare(before, after)
        self.assertEqual(report["routine_ai_reduction_target"]["status"], "met_in_sample")
        self.assertEqual(report["metrics"]["routine_ai_interventions"]["reduction_percent"], 90)
        self.assertEqual(report["metrics"]["rest_requests"]["after_per_pr_hour"], 8)
        self.assertEqual(report["metrics"]["rest_requests"]["reduction_percent"], 66.667)
        self.assertEqual(report["windows"]["after"]["evidence"], "run-2")

    def test_unavailable_values_do_not_count_as_zeros(self):
        report = compare(window(1, metrics={"routine_ai_interventions": 20, "ai_tokens": 0}),
                         window(2, metrics={"ai_tokens": 10, "rest_requests": 0}))
        self.assertEqual(report["routine_ai_reduction_target"]["status"], "unavailable")
        self.assertIsNone(report["metrics"]["routine_ai_interventions"]["reduction_percent"])
        self.assertEqual(report["metrics"]["ai_tokens"]["status"], "observed")
        self.assertIsNone(report["metrics"]["ai_tokens"]["reduction_percent"])
        self.assertEqual(report["metrics"]["rest_requests"]["after_per_pr_hour"], 0)
        self.assertIsNone(report["metrics"]["rest_requests"]["before_per_pr_hour"])

    def test_target_uses_unrounded_reduction(self):
        before = window(1, metrics={"routine_ai_interventions": 1_000_000})
        after = window(2, metrics={"routine_ai_interventions": 100_001})
        report = compare(before, after)
        self.assertEqual(report["metrics"]["routine_ai_interventions"]["reduction_percent"], 90)
        self.assertEqual(report["routine_ai_reduction_target"]["status"], "not_met_in_sample")

    def test_mismatched_cohorts_and_overlapping_windows_are_refused(self):
        for other in (window(1), window(2, cohort="changed"), window(2, method="different"),
                      window(2, end="2026-12-03T00:00:00+00:00"), window(2, hours=0)):
            with self.subTest(other=other), self.assertRaises(ValueError):
                compare(window(1), other)

    def test_cost_requires_comparable_currency_and_pr_samples_are_separate(self):
        before = window(1, currency="EUR", metrics={"ci_cost_minor": 50, "pr_elapsed_minutes": list(range(1, 21))})
        after = window(2, currency="USD", metrics={"ci_cost_minor": 20, "pr_elapsed_minutes": [5, 9]})
        metrics = compare(before, after)["metrics"]
        self.assertEqual(metrics["ci_cost_minor"]["status"], "unavailable")
        self.assertEqual(metrics["pr_elapsed_minutes"]["before"], {"count": 20, "median_minutes": 10.5, "p95_minutes": 19})
        self.assertEqual(metrics["pr_elapsed_minutes"]["after"]["p95_minutes"], 9)

    def test_reversed_nonoverlapping_windows_have_a_distinct_error(self):
        with self.assertRaisesRegex(ValueError, "baseline window must precede"):
            compare(window(2), window(1))

    def test_absent_cost_does_not_require_matching_currency(self):
        before = window(1, currency="EUR")
        after = window(2, currency="USD")
        cost = compare(before, after)["metrics"]["ci_cost_minor"]
        self.assertEqual(cost["status"], "unavailable")
        self.assertNotIn("reason", cost)
        after["metrics"]["ci_cost_minor"] = 20
        cost = compare(before, after)["metrics"]["ci_cost_minor"]
        self.assertEqual(cost["after_per_pr_hour"], 2)
        self.assertEqual(cost["currency"], "USD")

    def test_invalid_observations_are_refused(self):
        for metrics in ({"ai_tokens": True}, {"rest_requests": 1.5}, {"graphql_points": -1},
                        {"ci_minutes": float("inf")}, {"ci_cost_minor": 0},
                        {"pr_elapsed_minutes": [float("nan")]}, {"estimated_cost": 4}):
            with self.subTest(metrics=metrics), self.assertRaises(ValueError):
                compare(window(1), window(2, metrics=metrics))

    def test_cli_reports_explicit_zero_and_rejects_duplicate_fields(self):
        script = Path(__file__).resolve().parents[1] / "tools" / "measure_github_operations.py"
        with tempfile.TemporaryDirectory() as directory:
            baseline, followup = (Path(directory) / name for name in ("before.json", "after.json"))
            baseline.write_text(json.dumps(window(1, metrics={"routine_ai_interventions": 10})), encoding="utf-8")
            followup.write_text(json.dumps(window(2, metrics={"routine_ai_interventions": 0})), encoding="utf-8")
            argv = [sys.executable, str(script), str(baseline), str(followup)]
            result = subprocess.run(argv, capture_output=True, check=True, text=True)
            self.assertEqual(json.loads(result.stdout)["metrics"]["routine_ai_interventions"]["reduction_percent"], 100)
            followup.write_text('{"version":1,"version":2}', encoding="utf-8")
            result = subprocess.run(argv, capture_output=True, check=False, text=True)
            self.assertEqual(result.returncode, 2)
            self.assertEqual(result.stdout, "")
            self.assertIn("duplicate JSON field", result.stderr)
            followup.write_text('{"version":' + "9" * 5000 + "}", encoding="utf-8")
            result = subprocess.run(argv, capture_output=True, check=False, text=True)
            self.assertEqual(result.returncode, 2)
            self.assertIn("invalid measurement JSON", result.stderr)
            self.assertNotIn("999999999", result.stderr)


if __name__ == "__main__":
    unittest.main()
