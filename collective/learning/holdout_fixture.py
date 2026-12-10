"""Independent offline evaluation fixture; no empirical or production authority.

Use the existing synthetic kernel, target strata and calibration unchanged.
Fixture context/group identities are not independent devices or hardware families.
"""
from dataclasses import dataclass
import json
import statistics

from . import baseline as b
from . import strata_fixture as strata

SCHEMA = "collective-fixture-frozen-holdout-v1"
REPORT_SCHEMA = "collective-fixture-frozen-holdout-report-v2"


def _validated(rows):
    rows = b.validate(rows)
    # Distinct fixture group numbers alone cannot hide an exact artificial
    # context copied across partitions. These are only the existing proxy axes.
    partitions = {}
    for row in rows:
        context = tuple(float(v) for v in row.x[:3])
        if partitions.setdefault(context, row.split) != row.split:
            raise ValueError("Artificial context leakage across partitions")
    return rows


def _cohort_text(scope, rows):
    if type(scope) is not str or scope not in strata.SCOPES:
        raise ValueError("Unknown artificial target scope")
    evaluation = sorted((r for r in rows if r.split == "evaluation"),
                        key=lambda r: (r.group, r.x))
    if len({r.group for r in evaluation if r.outcome == "ok"}) < 2:
        raise ValueError("Insufficient held-out fixture groups")
    domain, target = strata.SCOPES[scope]
    payload = {
        "schema": SCHEMA, "source": "generated_fixture",
        "production_eligible": False, "scope": scope, "domain": domain,
        "target": target,
        # Freeze unsuccessful attempts and exact membership as well as targets.
        "evaluation": [{"group": r.group, "split": r.split, "x": r.x,
                        "outcome": r.outcome, "target": r.target}
                       for r in evaluation],
    }
    return b.canonical({"sha256": b.digest(payload), "payload": payload})


@dataclass(frozen=True, init=False)
class FrozenFixtureCohort:
    """Locally frozen evaluation membership and reference training median."""

    canonical_text: str
    reference_median: float
    reference_training_sha256: str

    def __init__(self, scope, rows):
        rows = _validated(rows)
        object.__setattr__(self, "canonical_text", _cohort_text(scope, rows))
        reference = b.fit(rows)
        object.__setattr__(self, "reference_median", reference["median_baseline"])
        object.__setattr__(self, "reference_training_sha256", reference["training_sha256"])

    def evaluate(self, scope, model, rows):
        rows = _validated(rows)
        if _cohort_text(scope, rows) != self.canonical_text:
            raise ValueError("Frozen evaluation cohort mismatch")

        # Existing evaluator re-verifies training and calibration from the
        # exact candidate's source rows. Do not trust caller model claims.
        report = b.evaluate(model, rows)
        losses = {}
        accepted = 0
        fallback = self.reference_median
        for row in rows:
            if row.split != "evaluation" or row.outcome != "ok":
                continue
            prediction = b.recommend(model, row.x)
            candidate = fallback if prediction is None else prediction["prediction"]
            accepted += prediction is not None
            losses.setdefault(row.group, []).append((
                abs(row.target - fallback), abs(row.target - candidate),
            ))

        pairs = [pair for group in losses.values() for pair in group]
        group_losses = [
            (statistics.fmean(a for a, _ in group),
             statistics.fmean(c for _, c in group))
            for group in losses.values()
        ]
        median_mae = statistics.fmean(a for a, _ in pairs)
        kernel_mae = statistics.fmean(c for _, c in pairs)
        median_macro = statistics.fmean(a for a, _ in group_losses)
        kernel_macro = statistics.fmean(c for _, c in group_losses)
        harmed = sum(c > a for a, c in group_losses)
        # A conservative fixture-only comparison; do not promote an all-
        # abstaining or poorer candidate, or disguise harmed groups by pooling.
        not_worse = (accepted > 0 and kernel_mae <= median_mae
                     and kernel_macro <= median_macro and harmed == 0)
        return {
            "schema": REPORT_SCHEMA, "source": "generated_fixture",
            "production_eligible": False, "scope": scope,
            "cohort_sha256": json.loads(self.canonical_text)["sha256"],
            "model_sha256": b.digest(model),
            "reference_training_sha256": self.reference_training_sha256,
            "reference_median": fallback,
            "evaluation": report,
            "median_mae_all": median_mae,
            "kernel_with_median_fallback_mae_all": kernel_mae,
            "median_group_macro_mae": median_macro,
            "kernel_with_median_fallback_group_macro_mae": kernel_macro,
            "harmed_fixture_groups": harmed,
            "fixture_candidate_not_worse": not_worse,
        }
