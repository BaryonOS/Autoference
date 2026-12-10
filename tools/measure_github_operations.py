#!/usr/bin/env python3
"""Compare two observed Autoference operations windows without network access.

Each input is a JSON object with version (1), cohort, method, start, end,
pr_hours, evidence and metrics. Start/end are UTC timestamps of the form
YYYY-MM-DDTHH:MM:SSZ. Cohort and method must identify the same measured
population and counting procedure across both files. Evidence is a source
reference for the aggregates, not raw logs. Each metrics field is optional;
use null for unavailable observations and explicit zero for measured zero.
For ci_cost_minor provide a three-letter currency at window level. For
pr_elapsed_minutes use a list of observed completed PR lead times. The
comparator cannot independently establish provenance or causation.
"""

import argparse
import datetime
import json
import re
import statistics
from fractions import Fraction


COUNTERS = (
    "routine_ai_interventions",
    "ai_tokens",
    "rest_requests",
    "graphql_requests",
    "graphql_points",
    "ci_cost_minor",
)
METRICS = (*COUNTERS, "ci_minutes", "pr_elapsed_minutes")
MAX_BYTES = 1024 * 1024
MAX_VALUE = 10**15
METADATA = {"version", "cohort", "method", "start", "end", "pr_hours", "evidence", "metrics"}
REFERENCE = re.compile(r"[A-Za-z0-9][A-Za-z0-9._:/#-]{0,199}")
UTC_TIMESTAMP = re.compile(r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z")


def number(value, field, *, integer=False):
    types = (int,) if integer else (int, float)
    if type(value) not in types or not 0 <= value <= MAX_VALUE:
        raise ValueError(f"{field} must be a nonnegative measured number")
    return value


def utc_timestamp(value):
    if not isinstance(value, str) or not UTC_TIMESTAMP.fullmatch(value):
        raise ValueError("use UTC start and end timestamps with a Z suffix")
    try:
        return datetime.datetime.fromisoformat(value[:-1] + "+00:00")
    except ValueError:
        raise ValueError("invalid UTC start or end timestamp") from None


def validate(window):
    if not isinstance(window, dict) or not METADATA <= window.keys() <= METADATA | {"currency"}:
        raise ValueError("invalid window fields")
    if type(window["version"]) is not int or window["version"] != 1:
        raise ValueError("unsupported measurement version")
    for field in ("cohort", "method", "evidence"):
        if not isinstance(window[field], str) or not REFERENCE.fullmatch(window[field]):
            raise ValueError(f"{field} must be a compact identifier or source reference")
    start, end = utc_timestamp(window["start"]), utc_timestamp(window["end"])
    if start >= end:
        raise ValueError("window must end after it starts")
    if number(window["pr_hours"], "pr_hours") < 0.001:
        raise ValueError("window must contain at least 0.001 measured PR-hours")

    metrics = window["metrics"]
    if not isinstance(metrics, dict) or not metrics.keys() <= set(METRICS):
        raise ValueError("invalid metric fields")
    for key in (*COUNTERS, "ci_minutes"):
        if metrics.get(key) is not None:
            number(metrics[key], key, integer=key in COUNTERS)
    elapsed = metrics.get("pr_elapsed_minutes")
    if elapsed is not None:
        if not isinstance(elapsed, list):
            raise ValueError("pr_elapsed_minutes must be a list of observations")
        for value in elapsed:
            number(value, "pr_elapsed_minutes")
    currency = window.get("currency")
    if currency is not None and (not isinstance(currency, str) or not re.fullmatch(r"[A-Z]{3}", currency)):
        raise ValueError("currency must be a three-letter uppercase code")
    if metrics.get("ci_cost_minor") is not None and currency is None:
        raise ValueError("observed CI cost requires a currency")
    return start, end


def fraction(value):
    return Fraction(str(value))


def normalize(value, hours):
    return None if value is None else fraction(value) / fraction(hours)


def reduction(before, after):
    return (before - after) / before if before and after is not None else None


def measured_rate(before, after):
    delta = reduction(before, after)
    return {
        "status": "observed" if before is not None and after is not None else "unavailable",
        "before_per_pr_hour": float(before) if before is not None else None,
        "after_per_pr_hour": float(after) if after is not None else None,
        "reduction_percent": round(float(delta * 100), 3) if delta is not None else None,
    }


def elapsed_distribution(values):
    if not values:
        return None
    samples = sorted(values)
    rank = (95 * len(samples) + 99) // 100
    return {"count": len(samples), "median_minutes": statistics.median(samples), "p95_minutes": samples[rank - 1]}


def compare(before, after):
    before_start, before_end = validate(before)
    after_start, after_end = validate(after)
    if after_end <= before_start:
        raise ValueError("the baseline window must precede the follow-up window")
    if before_end > after_start:
        raise ValueError("baseline and follow-up windows must not overlap")
    if (before["cohort"], before["method"]) != (after["cohort"], after["method"]):
        raise ValueError("cohort and counting method must match")

    reports = {}
    intervention_delta = None
    for field in (*COUNTERS, "ci_minutes"):
        baseline = normalize(before["metrics"].get(field), before["pr_hours"])
        followup = normalize(after["metrics"].get(field), after["pr_hours"])
        if (field == "ci_cost_minor" and baseline is not None and followup is not None
                and before["currency"] != after["currency"]):
            reports[field] = {"status": "unavailable", "reason": "currencies do not match"}
            continue
        reports[field] = measured_rate(baseline, followup)
        if field == "ci_cost_minor":
            if baseline is not None:
                reports[field]["currency"] = before["currency"]
            elif followup is not None:
                reports[field]["currency"] = after["currency"]
        if field == "routine_ai_interventions":
            intervention_delta = reduction(baseline, followup)
    baseline = elapsed_distribution(before["metrics"].get("pr_elapsed_minutes"))
    followup = elapsed_distribution(after["metrics"].get("pr_elapsed_minutes"))
    reports["pr_elapsed_minutes"] = {
        "status": "observed" if baseline is not None and followup is not None else "unavailable",
        "before": baseline,
        "after": followup,
    }
    return {
        "version": 1,
        "cohort": before["cohort"],
        "method": before["method"],
        "windows": {
            name: {key: window[key] for key in ("start", "end", "evidence", "pr_hours")}
            for name, window in (("before", before), ("after", after))
        },
        "metrics": reports,
        "routine_ai_reduction_target": {
            "percent": 90,
            "status": ("unavailable" if intervention_delta is None
                       else "met_in_sample" if intervention_delta >= Fraction(9, 10)
                       else "not_met_in_sample"),
        },
    }


class DuplicateFieldError(ValueError):
    """Keep the duplicate field diagnostic distinct from JSON parser failures."""


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise DuplicateFieldError("duplicate JSON field")
        result[key] = value
    return result


def read_window(path):
    with open(path, "rb") as source:
        raw = source.read(MAX_BYTES + 1)
    if len(raw) > MAX_BYTES:
        raise ValueError("measurement input exceeds the size limit")
    try:
        return json.loads(raw, object_pairs_hook=unique_object, parse_int=bounded_integer)
    except DuplicateFieldError:
        raise
    except (ValueError, RecursionError):
        raise ValueError("invalid measurement JSON") from None


def bounded_integer(value):
    if len(value.lstrip("-")) > len(str(MAX_VALUE)):
        raise ValueError("measurement integer exceeds the supported size")
    return int(value)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("baseline", help="baseline measurement JSON")
    parser.add_argument("followup", help="follow-up measurement JSON")
    options = parser.parse_args()
    try:
        report = compare(read_window(options.baseline), read_window(options.followup))
    except OSError:
        parser.error("could not read a measurement file")
    except ValueError as error:
        parser.error(str(error))
    print(json.dumps(report, indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
