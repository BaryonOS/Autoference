"""Independent, offline RQ-P1 comparator for bounded reference evidence."""

import hashlib
import itertools
import json
import math
import re
import struct


PROTOCOL = "reference-quality-v1"
SCHEMA = "reference-quality-plan-v1"
SCOPE_LABELS = {
    "weights_representation", "kv_precision", "sampling_protocol",
    "task", "language", "modality", "suite_version",
}
SCOPE_FIELDS = SCOPE_LABELS | {"class", "model_sha256", "context_capacity"}


def _exact(value, fields):
    return isinstance(value, dict) and value.keys() == fields


def _identifier(value):
    return isinstance(value, str) and re.fullmatch(r"[a-zA-Z0-9_./-]{1,96}", value) is not None


def _u64(value):
    return type(value) is int and 0 <= value < 2**64


def _scope_valid(scope):
    if not _exact(scope, SCOPE_FIELDS):
        return False
    model = scope["model_sha256"]
    capacity = scope["context_capacity"]
    return (
        scope["class"] in ("v6", "alternative")
        and isinstance(model, str) and re.fullmatch(r"[0-9a-f]{64}", model) is not None
        and _u64(capacity) and capacity > 0
        and all(_identifier(scope[key]) for key in SCOPE_LABELS)
        and (
            scope["class"] == "alternative"
            or (capacity >= 524_288 and scope["kv_precision"] in ("q8_0", "f16"))
        )
    )


def _tolerances(rule):
    bits = (rule["absolute_f64_bits"], rule["relative_f64_bits"])
    if not all(map(_u64, bits)):
        return None
    values = tuple(struct.unpack(">d", value.to_bytes(8, "big"))[0] for value in bits)
    return values if all(math.isfinite(value) and value >= 0 for value in values) else None


def _plan_cases(plan):
    fields = {"schema", "protocol", "plan_id", "scope", "tuning_case_ids", "held_out_cases", "repeat_seeds"}
    if (
        not _exact(plan, fields)
        or plan["schema"] != SCHEMA or plan["protocol"] != PROTOCOL
        or not _identifier(plan["plan_id"]) or not _scope_valid(plan["scope"])
    ):
        return None
    tuning, held, seeds = (plan[key] for key in ("tuning_case_ids", "held_out_cases", "repeat_seeds"))
    if not (
        isinstance(tuning, list) and len(tuning) <= 4096 and all(map(_identifier, tuning))
        and len(set(tuning)) == len(tuning)
        and isinstance(held, list) and 1 <= len(held) <= 64
        and isinstance(seeds, list) and 2 <= len(seeds) <= 8 and all(map(_u64, seeds))
    ):
        return None
    observed_ids = set(tuning)
    cases = {}
    for case in held:
        if not _exact(case, {"id", "rule"}) or not _identifier(case["id"]) or case["id"] in observed_ids:
            return None
        rule = case["rule"]
        if _exact(rule, {"kind", "expected_label"}) and rule["kind"] == "exact":
            if not _identifier(rule["expected_label"]):
                return None
        elif _exact(rule, {"kind", "unit", "dimensions", "absolute_f64_bits", "relative_f64_bits"}):
            dimensions = rule["dimensions"]
            if not (
                rule["kind"] == "numeric" and _identifier(rule["unit"])
                and _u64(dimensions) and 1 <= dimensions <= 512 and _tolerances(rule) is not None
            ):
                return None
        else:
            return None
        observed_ids.add(case["id"])
        cases[case["id"]] = rule
    return cases


def _numeric(output, dimensions):
    if not isinstance(output, list) or len(output) != dimensions:
        return None
    if any(type(value) not in (int, float) for value in output):
        return None
    try:
        values = tuple(map(float, output))
    except OverflowError:
        return None
    return values if all(map(math.isfinite, values)) else None


def _observations(plan, cases, fingerprint, batch):
    if (
        not _exact(batch, {"protocol", "plan_id", "plan_sha256", "scope", "observations"})
        or batch["protocol"] != plan["protocol"] or batch["plan_id"] != plan["plan_id"]
        or batch["plan_sha256"] != fingerprint or not _scope_valid(batch["scope"])
        or batch["scope"] != plan["scope"]
    ):
        return None
    seeds = plan["repeat_seeds"]
    rows = batch["observations"]
    if not isinstance(rows, list) or len(rows) != len(cases) * len(seeds):
        return None
    indexed = {}
    for row in rows:
        if not _exact(row, {"case_id", "repeat", "seed", "output"}):
            return None
        case_id, repeat, seed, output = (row[key] for key in ("case_id", "repeat", "seed", "output"))
        if not (
            _identifier(case_id) and case_id in cases and _u64(repeat) and repeat < len(seeds)
            and _u64(seed) and seed == seeds[repeat] and (case_id, repeat) not in indexed
        ):
            return None
        rule = cases[case_id]
        if rule["kind"] == "exact":
            if not _identifier(output):
                return None
        else:
            output = _numeric(output, rule["dimensions"])
            if output is None:
                return None
        indexed[case_id, repeat] = output
    return indexed


def _within(reference, candidate, tolerance):
    absolute, relative = tolerance
    for reference_value, candidate_value in zip(reference, candidate):
        allowed = relative * abs(reference_value)
        delta = abs(candidate_value - reference_value)
        if not (math.isfinite(allowed) and math.isfinite(delta) and delta <= max(absolute, allowed)):
            return False
    return True


def _stable(rule, series):
    if rule["kind"] == "exact":
        return all(label == rule["expected_label"] for label in series)
    tolerance = _tolerances(rule)
    return all(_within(a, b, tolerance) for a, b in itertools.product(series, repeat=2))


def evaluate(plan, reference, candidate):
    """Return a comparison verdict without conferring provenance or activation."""
    cases = _plan_cases(plan)
    if cases is None:
        return "InvalidPlan"
    encoded = json.dumps(plan, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
    fingerprint = hashlib.sha256(encoded.encode("ascii")).hexdigest()
    reference_rows = _observations(plan, cases, fingerprint, reference)
    candidate_rows = _observations(plan, cases, fingerprint, candidate)
    if reference_rows is None or candidate_rows is None:
        return "InvalidEvidence"

    repeats = range(len(plan["repeat_seeds"]))
    for case, rule in cases.items():
        if not _stable(rule, [reference_rows[case, repeat] for repeat in repeats]):
            return "ReferenceFailed"
    for case, rule in cases.items():
        samples = [candidate_rows[case, repeat] for repeat in repeats]
        if not _stable(rule, samples):
            return "CandidateFailed"
        if rule["kind"] == "numeric":
            tolerance = _tolerances(rule)
            if not all(
                _within(reference_rows[case, repeat], value, tolerance)
                for repeat, value in enumerate(samples)
            ):
                return "CandidateFailed"
    return "WithinDeclaredBounds"
