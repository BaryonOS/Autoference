"""Trusted offline fixture executor and evaluator; no network or private input."""
import argparse
import hashlib
import json
import sys
from . import baseline as b

SCHEMA = "collective-hosted-fixture-v1"
LIMIT = 524288

def load_snapshot(path, expected):
    with open(path, "rb") as f:
        raw = f.read(LIMIT+1)
    if len(raw)>LIMIT or hashlib.sha256(raw).hexdigest()!=expected:
        raise ValueError("Snapshot integrity or size failure")
    data=json.loads(raw)
    if set(data)!={"schema","source","rows"} or data["schema"]!=SCHEMA or data["source"]!="generated_fixture":
        raise ValueError("Fixture-only snapshot required")
    rows=[]
    for r in data["rows"]:
        if set(r)!={"schema","source","group","split","x","outcome","target"} or r["schema"]!=SCHEMA:
            raise ValueError("Unexpected fixture fields")
        rows.append(b.Fixture(r["group"],r["split"],tuple(r["x"]),r["outcome"],r["target"],r["source"]))
    return b.validate(rows)

def train(rows):
    return b.calibrate(b.fit(rows),rows)

def evaluate(rows,model):
    # Reconstruct the expected candidate from the frozen snapshot, independently
    # of the trainer's reported metrics. No pickle, code, or dynamic loading.
    if train(rows)!=model:
        raise ValueError("Candidate does not reproduce from frozen fixture snapshot")
    report=b.evaluate(model,rows)
    target=[r for r in rows if r.split=="evaluation" and r.outcome=="ok"]
    # Fixed cohort and explicit abstention cost (training median fallback).
    # These are software fixture criteria, not a scientifically validated policy.
    errors=[]
    for r in target:
        p=b.recommend(model,r.x)
        errors.append(abs(r.target-(p["prediction"] if p else model["median_baseline"])))
    report["fallback_mae"]=sum(errors)/len(errors)
    return report

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("role",choices=("train","evaluate"))
    parser.add_argument("snapshot")
    parser.add_argument("sha256")
    parser.add_argument("--model")
    args=parser.parse_args()
    rows=load_snapshot(args.snapshot,args.sha256)
    if args.role=="train":
        print(b.canonical(train(rows)))
    else:
        if not args.model: raise ValueError("Candidate file required")
        with open(args.model,"rb") as f:
            raw=f.read(262145)
        if len(raw)>262144: raise ValueError("Candidate too large")
        model=json.loads(raw)
        print(b.canonical(evaluate(rows,model)))

if __name__=="__main__":
    main()
