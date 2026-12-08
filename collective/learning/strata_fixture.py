"""Offline target-stratum learning fixture; never a participant-data adapter.

Reuse the closed synthetic kernel baseline. Names and values here are
artificial target indices, not measured hardware, runtime or model metrics.
"""
import json

from . import baseline as baseline

SCHEMA = "collective-fixture-target-strata-v1"
SCOPES = {
    "cpu-proxy-work": ("cpu-compute", "artificial_work_rate_index"),
    "inference-proxy-decode": ("ai-inference", "artificial_decode_rate_index"),
    "inference-proxy-prefill": ("ai-inference", "artificial_prefill_rate_index"),
}
SPLITS = ("train", "calibration", "evaluation")
OUTCOMES = ("ok", "rejected", "failed", "interrupted")


def _counts(rows):
    return {
        split: {
            "rows": sum(r.split == split for r in rows),
            "successful_fixture_groups": len({
                r.group for r in rows if r.split == split and r.outcome == "ok"
            }),
            "outcomes": {
                outcome: sum(r.split == split and r.outcome == outcome for r in rows)
                for outcome in OUTCOMES
            },
        }
        for split in SPLITS
    }


def _sufficient(counts):
    return all(
        counts[split]["successful_fixture_groups"] >= 2
        and counts[split]["outcomes"]["ok"] >= minimum
        for split, minimum in (("train", baseline.K), ("calibration", baseline.K),
                               ("evaluation", 1))
    )


def study(strata):
    """Build bounded, deterministic snapshots only for exact artificial targets.

    A sparse stratum retains its evidence counts but has no fitted model.
    Never borrow another target's observations, even when feature values match.
    The existing fixture groups are artificial partitions, not device counts.
    """
    if type(strata) is not dict or not strata or len(strata) > len(SCOPES):
        raise ValueError("Bounded target strata required")
    if any(type(scope) is not str or scope not in SCOPES for scope in strata):
        raise ValueError("Unknown artificial target scope")
    # Apply the total bound before per-stratum fitting or copying.
    if any(type(rows) not in (tuple, list) for rows in strata.values()):
        raise ValueError("Bounded fixture rows required")
    if sum(map(len, strata.values())) > baseline.MAX_ROWS:
        raise ValueError("Total fixture row budget exceeded")

    result = {}
    for scope, rows in sorted(strata.items()):
        # Reject malformed data, don't silently classify it as sparse.
        validated = tuple(sorted(baseline.validate(rows),
                                 key=lambda r: (r.group, r.x)))
        counts = _counts(validated)
        domain, target = SCOPES[scope]
        # Include every attempt, including negatives, in the content digest.
        dataset = baseline.digest({
            "schema": SCHEMA, "scope": scope, "domain": domain, "target": target,
            "rows": [{"group": r.group, "split": r.split, "x": r.x,
                      "outcome": r.outcome, "target": r.target}
                     for r in validated],
        })
        sufficient = _sufficient(counts)
        result[scope] = {
            "domain": domain, "target": target, "dataset_sha256": dataset,
            "counts": counts, "status": "fitted" if sufficient else "abstain_sparse",
            "snapshot": baseline.snapshot(validated) if sufficient else None,
        }
    payload = {"schema": SCHEMA, "source": "generated_fixture",
               "production_eligible": False, "strata": result}
    # Immutable canonical text; a digest is integrity only, not authentication.
    return baseline.canonical({"sha256": baseline.digest(payload), "payload": payload})


def recommend_fixture(study_text, scope, x):
    """Use a locally built fixture study only. No fallback across target scopes."""
    if type(study_text) is not str or len(study_text) > 2_000_000:
        raise ValueError("Bounded local fixture study required")
    document = json.loads(study_text)
    payload = document["payload"]
    if (set(document) != {"sha256", "payload"}
            or document["sha256"] != baseline.digest(payload)
            or baseline.canonical(document) != study_text
            or payload.get("schema") != SCHEMA
            or payload.get("source") != "generated_fixture"
            or payload.get("production_eligible") is not False):
        raise ValueError("Not a canonical fixture study")
    if type(scope) is not str or scope not in SCOPES:
        return None
    stratum = payload["strata"].get(scope)
    if stratum is None:
        return None
    if (stratum["domain"], stratum["target"]) != SCOPES[scope]:
        raise ValueError("Target scope mismatch")
    if stratum["status"] == "abstain_sparse" and stratum["snapshot"] is None:
        return None
    if stratum["status"] != "fitted":
        raise ValueError("Unknown fixture status")
    snapshot = baseline.verify_snapshot(stratum["snapshot"])
    prediction = baseline.recommend(snapshot["payload"]["model"], x)
    if prediction is None:
        return None
    return {**prediction, "scope": scope, "domain": stratum["domain"],
            "target": stratum["target"]}
