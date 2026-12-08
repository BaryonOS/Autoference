"""Bounded, deterministic collective-learning simulation baseline.

This first slice deliberately accepts only generated fixtures. No actual
hardware or participant information, network I/O, production recommendation,
or scientific evidence admission is implemented here.
"""
import argparse
import hashlib
import json
import math
import statistics
from dataclasses import dataclass
from pathlib import Path

SCHEMA = "collective-fixture-kernel-v1"
FEATURES = ("cpu_cores", "memory_bandwidth_index", "accelerator_index",
            "threads", "offload_percent", "batch_index")
MAX_ROWS = 1024
K = 8


@dataclass(frozen=True)
class Fixture:
    group: int
    split: str
    x: tuple
    outcome: str
    target: float | None
    source: str = "generated_fixture"


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)


def digest(value):
    return hashlib.sha256(canonical(value).encode("utf-8")).hexdigest()


def validate(rows):
    if not isinstance(rows, (tuple, list)) or not 1 <= len(rows) <= MAX_ROWS:
        raise ValueError("Bounded fixture dataset required")
    groups, seen = {}, set()
    for row in rows:
        if type(row) is not Fixture or row.source != "generated_fixture":
            raise ValueError("No empirical ingestion is authorized")
        if type(row.group) is not int or not 0 <= row.group < 1000:
            raise ValueError("Fixture group must be generated")
        if row.split not in ("train", "calibration", "evaluation"):
            raise ValueError("Unknown split")
        if groups.setdefault(row.group, row.split) != row.split:
            raise ValueError("Group leakage across partitions")
        if (type(row.x) is not tuple or len(row.x) != len(FEATURES)
                or any(type(v) not in (int, float) or not math.isfinite(v)
                       or not 0 <= v <= 10000 for v in row.x)):
            raise ValueError("Invalid fixture features")
        cell = (row.group, tuple(float(v) for v in row.x))
        if cell in seen:
            raise ValueError("Duplicate fixture cell")
        seen.add(cell)
        if row.outcome == "ok":
            if (type(row.target) not in (int, float) or not math.isfinite(row.target)
                    or not 0 < row.target <= 10000):
                raise ValueError("Successful fixture requires a finite positive target")
        elif row.outcome in ("rejected", "failed", "interrupted"):
            if row.target is not None:
                raise ValueError("No fabricated performance on failed attempts")
        else:
            raise ValueError("Unknown outcome")
    return tuple(rows)


def generated():
    """Deterministic artificial interaction surface; not hardware measurements."""
    rows = []
    for group in range(12):
        split = "train" if group < 8 else "calibration" if group < 10 else "evaluation"
        cores = 4 + 2 * group
        memory = 30 + 7 * ((group * 3) % 11)
        accelerator = 15 + 8 * ((group * 5) % 13)
        for threads in (2, 4, 8):
            for offload in (0, 40, 80):
                for batch in (1, 2):
                    x = (cores, memory, accelerator, threads, offload, batch)
                    if threads > cores or (offload == 80 and accelerator < 40):
                        rows.append(Fixture(group, split, x, "rejected", None))
                        continue
                    gpu = offload / 100
                    score = (4 + 1.4 * min(threads, cores) + memory * .08
                             + gpu * accelerator * .22 + batch * .5
                             - gpu * threads * .13 + (group % 3) * .2)
                    rows.append(Fixture(group, split, x, "ok", score))
    return validate(rows)


def fit(rows):
    """Fit only successful training fixtures; preserve outcome accounting."""
    rows = validate(rows)
    train = tuple(r for r in rows if r.split == "train" and r.outcome == "ok")
    if len(train) < K or len({r.group for r in train}) < 2:
        raise ValueError("Insufficient independent fixture groups")
    scale = tuple((min(r.x[i] for r in train), max(r.x[i] for r in train))
                  for i in range(len(FEATURES)))
    return {
        "schema": SCHEMA, "source": "generated_fixture",
        "production_eligible": False, "features": list(FEATURES),
        "scale": [list(x) for x in scale], "k": K,
        "training": [{"x": list(r.x), "y": r.target} for r in train],
        "training_sha256": digest([{"group": r.group, "x": r.x, "y": r.target}
                                   for r in train]),
        "median_baseline": statistics.median(r.target for r in train),
    }


def predict_raw(model, x):
    if (len(x) != len(FEATURES) or any(type(v) not in (int, float)
            or not math.isfinite(v) or not 0 <= v <= 10000 for v in x)):
        raise ValueError("Invalid feature vector")
    scale = model["scale"]
    # Fixed training-only scales, no information from held-out targets.
    def distance(other):
        return math.sqrt(sum(((a-b)/max(1.0, hi-lo))**2
                             for a,b,(lo,hi) in zip(x,other,scale))/len(FEATURES))
    neighbors = sorted((distance(r["x"]), r["y"]) for r in model["training"])[:K]
    if not neighbors:
        raise ValueError("Empty model")
    # Shift log weights by the nearest distance to avoid underflow for
    # far out-of-distribution vectors before the abstention check.
    nearest = neighbors[0][0]
    weights = [math.exp(-(d-nearest) / .23) for d,_ in neighbors]
    return (sum(w*y for w,(_,y) in zip(weights,neighbors))/sum(weights),
            neighbors[0][0])


def calibrate(model, rows):
    rows = validate(rows)
    cal = [r for r in rows if r.split == "calibration" and r.outcome == "ok"]
    if len(cal) < K or len({r.group for r in cal}) < 2:
        raise ValueError("Insufficient disjoint calibration fixtures")
    if fit(rows)["training_sha256"] != model["training_sha256"]:
        raise ValueError("Training snapshot mismatch")
    residual, distances = [], []
    for row in cal:
        y,d = predict_raw(model,row.x)
        residual.append(abs(y-row.target))
        distances.append(d)
    # A descriptive empirical calibration radius, not a coverage guarantee.
    residual.sort()
    radius = residual[min(len(residual)-1, math.ceil(.9*len(residual))-1)]
    return dict(model, calibration={
        "n": len(cal), "groups": len({r.group for r in cal}),
        "absolute_error_radius": radius, "max_nearest_distance": max(distances),
        "method": "held-out-fixture-empirical-90-percentile",
    })


def recommend(model, x):
    if model.get("schema") != SCHEMA or model.get("production_eligible") is not False:
        raise ValueError("Not a fixture model")
    if "calibration" not in model:
        return None
    y,d = predict_raw(model,x)
    bounds = model["calibration"]
    if d > bounds["max_nearest_distance"]:
        return None
    radius = bounds["absolute_error_radius"]
    return {"prediction": y, "lower": max(0,y-radius), "upper": y+radius,
            "distance": d, "source": "generated_fixture",
            "production_eligible": False}


def evaluate(model, rows):
    rows = validate(rows)
    if fit(rows)["training_sha256"] != model["training_sha256"]:
        raise ValueError("Training snapshot mismatch")
    # Ensure evaluation uses the same fixed disjoint partition for calibration.
    if calibrate(fit(rows),rows) != model:
        raise ValueError("Calibration snapshot mismatch")
    target = [r for r in rows if r.split == "evaluation" and r.outcome == "ok"]
    if not target or len({r.group for r in target}) < 2:
        raise ValueError("Insufficient held-out evaluation fixtures")
    predictions = [(r,recommend(model,r.x)) for r in target]
    accepted = [(r,p) for r,p in predictions if p is not None]
    def mean(values):
        return statistics.fmean(values) if values else None
    return {
        "source": "generated_fixture",
        "production_eligible": False,
        "outcomes": {split: {status: sum(r.split==split and r.outcome==status for r in rows)
                              for status in ("ok","rejected","failed","interrupted")}
                     for split in ("train","calibration","evaluation")},
        "evaluation_groups": len({r.group for r in target}),
        "evaluated": len(target), "accepted": len(accepted),
        "abstained": len(target)-len(accepted),
        "median_mae_all": mean([abs(r.target-model["median_baseline"]) for r in target]),
        "median_mae_accepted": mean([abs(r.target-model["median_baseline"]) for r,_ in accepted]),
        "kernel_mae_accepted": mean([abs(r.target-p["prediction"]) for r,p in accepted]),
        "empirical_interval_coverage_accepted": mean([float(p["lower"]<=r.target<=p["upper"])
                                                     for r,p in accepted]),
    }


def snapshot(rows):
    rows = validate(rows)
    model = calibrate(fit(rows),rows)
    payload = {"model": model, "evaluation": evaluate(model,rows)}
    return {"sha256": digest(payload), "payload": payload}


def verify_snapshot(value):
    if (not isinstance(value,dict) or set(value)!={"sha256","payload"}
            or digest(value["payload"]) != value["sha256"]
            or value["payload"]["model"].get("schema")!=SCHEMA
            or value["payload"]["model"].get("production_eligible") is not False
            or value["payload"]["evaluation"].get("production_eligible") is not False
            or value["payload"]["model"].get("source")!="generated_fixture"
            or value["payload"]["evaluation"].get("source")!="generated_fixture"):
        raise ValueError("Invalid fixture snapshot")
    # Content integrity only; not authentication or an approved model loader.
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, help="New local fixture snapshot file")
    args = parser.parse_args()
    result = snapshot(generated())
    if args.output:
        # Never overwrite an earlier checkpoint.
        with args.output.open("x", encoding="utf-8") as file:
            file.write(canonical(result)+"\n")
    print(json.dumps({"sha256":result["sha256"],
                      "evaluation":result["payload"]["evaluation"]},sort_keys=True))


if __name__ == "__main__":
    main()
