"""O03.1 repeated prefix-workload vectors from the Python v6 reference.

Synthetic SSE bodies only: no model, network, process or execution. Prompts
come from adapter.Server.bench_prompt with an owned fake tokenizer; payloads,
records and refusals from adapter.Server.completion; medians from
catalog.metrics; spreads are autotune's [min, max]. Identities are an
independent Python canonical-JSON digest of the protocol parameters.
Repeating the v6 prefix triple is an O03.1 extension: Python v6 runs it once.

Usage: python3 -B tools/o03_1_repetition_vectors.py [--write]
"""
import hashlib
import io
import json
import pathlib
import sys
import unittest.mock

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))
import adapter  # noqa: E402
import autotune  # noqa: E402
from catalog import metrics  # noqa: E402

FIXTURE = ROOT / "native/contracts/tests/fixtures/o03_1_repetition_vectors.json"
PROMPT = 2048
# autotune.py optional prefix: cold GEN, populate 8 (measure=False), warm GEN.
STEPS = (("cold", autotune.GEN, False, True), ("populate", 8, True, False),
         ("warm", autotune.GEN, True, True))
UNITS = {"gen": "generated_tokens_per_second", "prefill": "prompt_tokens_per_second",
         "ttft": "seconds", "wall": "seconds"}
# Deliberately unordered per-repetition slowdowns, so a median is not the first sample.
FACTORS = (1.0, 1.5, 1.25)


def digest(value):
    text = json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True)
    return hashlib.sha256(text.encode("utf-8")).hexdigest()


class _Guard:
    cfg = {}

    def assert_running(self):
        pass


class _Served:
    """Owned stand-in for the HTTP layer and tokenizer; replays one body."""
    speculative = False

    def __init__(self, body=None):
        self.body, self.guard, self.payload, self.text = body, _Guard(), None, None

    def tokens(self, text):
        self.text = text
        return list(range(PROMPT + 2))

    def request(self, path, payload=None, stream=False, limit=120):
        assert path == "/completion" and stream
        self.payload = payload
        return io.BytesIO(self.body.encode("utf-8"))


def completion(body, generated, warm, measure):
    served = _Served(body)
    with unittest.mock.patch.object(adapter.ui, "enabled", return_value=False):
        record = adapter.Server.completion(served, list(range(PROMPT)), generated,
                                           warm=warm, measure=measure)
    return record, served.payload


def body(prompt_n, cache_n, predicted_n, prompt_ms, predicted_ms):
    timings = {"prompt_n": prompt_n, "predicted_n": predicted_n}
    if cache_n is not None:
        timings["cache_n"] = cache_n
    timings.update(prompt_ms=prompt_ms, predicted_ms=predicted_ms)
    chunk = {"stop": False, "content": "fixture", "tokens": list(range(predicted_n))}
    final = {"stop": True, "truncated": False, "timings": timings}
    dumps = lambda v: json.dumps(v, separators=(",", ":"))  # noqa: E731
    return f"data: {dumps(chunk)}\n\ndata: {dumps(final)}\n\ndata: [DONE]\n\n"


def step_body(phase, factor):
    if phase == "cold":
        return body(PROMPT, 0, autotune.GEN, 512.0 * factor, 64.0 * factor)
    if phase == "populate":
        return body(PROMPT, 0, 8, 500.0 * factor, 8.0 * factor)
    return body(8, PROMPT - 8, autotune.GEN, 2.0 * factor, 60.0 * factor)


def protocol(repetitions, kv_cache, payload):
    return {
        "schema": "o03.1-repeated-prefix-v1",
        "base_protocol": f"{autotune.PROTOCOL}-{kv_cache}",
        "context_capacity": 524288, "kv_cache": kv_cache,
        "sampling_seed": payload["seed"], "top_k": payload["top_k"],
        "prompt": "v6-bench-prompt-identical-ids",
        "requests": [[PROMPT, n, phase] for phase, n, _, _ in STEPS],
        "order": "cold-populate-warm-per-repetition", "repetitions": repetitions,
    }


def identity(repetitions, kv_cache, payload):
    p = protocol(repetitions, kv_cache, payload)
    pid = digest(p)
    return {
        "repetitions": repetitions, "kv_cache": kv_cache, "protocol": p, "protocol_id": pid,
        "phase_ids": {phase: digest({"protocol": pid, "phase": phase}) for phase, *_ in STEPS},
        "metric_ids": {phase: {m: digest({"protocol": pid, "phase": phase, "metric": m, "unit": u})
                               for m, u in UNITS.items()} for phase in ("cold", "warm")},
    }


def refused_cases():
    """Bodies the Python reference refuses, injected at repetition 1."""
    cold = step_body("cold", 1.0)
    warm = step_body("warm", 1.0)
    return [
        ("cold_cached", "cold", cold.replace('"prompt_n":2048', '"prompt_n":2040', 1)
         .replace('"cache_n":0', '"cache_n":8', 1)),
        ("warm_not_cached", "warm", warm.replace('"prompt_n":8', '"prompt_n":2048', 1)
         .replace('"cache_n":2040', '"cache_n":0', 1)),
        ("occupancy", "cold", cold.replace('"prompt_n":2048', '"prompt_n":2047', 1)),
        ("missing_prompt_count", "cold", cold.replace('"prompt_n":2048,', '', 1)),
        ("negative_timing", "cold", cold.replace('"prompt_ms":512.0', '"prompt_ms":-1.0', 1)),
    ]


def vectors():
    capture = _Served()
    assert adapter.Server.bench_prompt(capture, PROMPT) == list(range(PROMPT))
    steps, records = [], {"cold": [], "warm": []}
    for repetition, factor in enumerate(FACTORS):
        for phase, generated, warm, measure in STEPS:
            text = step_body(phase, factor)
            record, payload = completion(text, generated, warm, measure)
            steps.append({"repetition": repetition, "phase": phase, "body": text,
                          "payload": {k: payload[k] for k in ("cache_prompt", "n_predict", "seed", "top_k")}})
            if measure:
                records[phase].append(record)
    results = {}
    for phase, rows in records.items():
        # Clock-derived ttft/wall cannot match across processes; fixed here.
        summary = metrics([dict(r, ttft=1.0, wall=1.0) for r in rows])
        results[phase] = {k: {"median": summary[k], "spread": [min(r[k] for r in rows),
                                                               max(r[k] for r in rows)]}
                          for k in ("gen", "prefill")}
    refused = []
    for case, phase, text in refused_cases():
        _, generated, warm, measure = next(s for s in STEPS if s[0] == phase)
        try:
            completion(text, generated, warm, measure)
        except RuntimeError:
            refused.append({"case": case, "repetition": 1, "phase": phase, "body": text})
        else:
            raise AssertionError(f"Python v6 accepted refused case {case}")
    payload = steps[0]["payload"]
    # Divergence: Python defaults a missing cold cache count to 0; native refuses it.
    divergent = step_body("cold", 1.0).replace('"cache_n":0,', '', 1)
    completion(divergent, autotune.GEN, False, True)
    return {
        "note": "Synthetic O03.1 repeated-prefix vectors from the Python v6 adapter; not measurements.",
        "prompt": {"prompt_tokens": PROMPT,
                   "text_sha256": hashlib.sha256(capture.text.encode("utf-8")).hexdigest()},
        "identities": [identity(3, "q8_0", payload), identity(2, "f16", payload)],
        "steps": steps, "results": results, "refused": refused,
        "divergent_cold_without_cache_count": divergent,
    }


def render():
    return json.dumps(vectors(), indent=1, sort_keys=True) + "\n"


if __name__ == "__main__":
    if sys.argv[1:] == ["--write"]:
        FIXTURE.write_text(render(), encoding="utf-8")
    elif sys.argv[1:]:
        sys.exit(__doc__)
    else:
        sys.stdout.write(render())
