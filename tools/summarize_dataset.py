#!/usr/bin/env python3
"""Descriptive summaries of curated JSONL; no mixing of unlike workloads or claims of significance."""
import argparse
import collections
import json
import math
import statistics
from pathlib import Path


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(',', ':'), allow_nan=False)


def summarize(records, include_synthetic=False):
    groups = collections.defaultdict(list)
    statuses = collections.Counter()
    excluded = collections.Counter()
    ids = set()
    for r in records:
        if r['schema_version'] != '1.0':
            raise ValueError('Unsupported schema version')
        if r['experiment_id'] in ids:
            raise ValueError('Duplicate experiment identifier')
        ids.add(r['experiment_id'])
        if r['synthetic'] and not include_synthetic:
            excluded['synthetic'] += 1
            continue
        statuses[r['status']] += 1
        if r['status'] != 'ok':
            excluded['not_ok'] += 1
            continue
        w, m = r['workload'], r['measurements']
        values = [m['generation_tok_s'], m['prefill_tok_s'], m['wall_seconds']]
        if any(type(x) not in (int, float) or not math.isfinite(x) or x <= 0 for x in values):
            excluded['invalid_measurements'] += 1
            continue
        if not r['synthetic'] and (not r['engine']['binary_sha256'] or not r['model']['sha256'] or w['actual_prompt_tokens'] is None):
            excluded['missing_identity_or_occupancy'] += 1
            continue
        identity = canonical({k: r[k] for k in ('synthetic','protocol_id','software','engine','hardware','platform','model','config','environment','context_capacity','kv_cache')})
        workload = canonical({k: w[k] for k in ('id','prompt_sha256','actual_prompt_tokens','generated_tokens','cache_state','warmup','sampling')})
        groups[(identity, workload)].append(values)
    result = []
    for (identity, workload), rows in sorted(groups.items()):
        result.append({'identity': json.loads(identity), 'workload': json.loads(workload), 'n': len(rows),
                       **{name: {'median': statistics.median(col), 'min': min(col), 'max': max(col)}
                          for name, col in zip(('generation_tok_s','prefill_tok_s','wall_seconds'), zip(*rows))}})
    return {'statuses': dict(statuses), 'excluded': dict(excluded), 'groups': result,
            'scope': 'Descriptive only; no independent quality, safety, or statistical significance claim.'}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('jsonl', type=Path)
    p.add_argument('--include-synthetic', action='store_true')
    args = p.parse_args()
    with args.jsonl.open(encoding='utf-8') as f:
        result = summarize((json.loads(line) for line in f if line.strip()), args.include_synthetic)
    print(json.dumps(result, indent=2, allow_nan=False))


if __name__ == '__main__':
    main()
