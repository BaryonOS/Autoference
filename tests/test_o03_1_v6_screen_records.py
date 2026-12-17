"""Python side of the shared v6 screen, verify and prefix-cache record vectors.

The native guarded fake runtime serves the same SSE bodies and must produce the
same deterministic record and summary fields. Synthetic bytes only: no model,
network, process or execution.
"""
import io
import json
from pathlib import Path
import unittest
import unittest.mock

import adapter
from catalog import metrics

FIXTURES = Path(__file__).resolve().parents[1] / "native/contracts/tests/fixtures"
VECTOR = FIXTURES / "o03_1_v6_screen_records.json"
# Fields both implementations derive from the served bytes alone; ttft and
# wall come from each process's own monotonic clock.
RECORD_KEYS = ("gen", "prefill", "prompt_tokens", "cached_tokens", "total_prompt_tokens",
               "generated_tokens", "stream_token_count", "token_ids_sha256", "draft_n",
               "draft_n_accepted", "acceptance_rate", "timings")
SUMMARY_KEYS = ("gen", "prefill")


class _Guard:
    cfg = {}

    def assert_running(self):
        pass


class _Served:
    """Owned stand-in for the HTTP layer: replays exactly one stored body."""
    speculative = False

    def __init__(self, body):
        self.body = body
        self.guard = _Guard()
        self.payload = None

    def request(self, path, payload=None, stream=False, limit=120):
        assert path == "/completion" and stream
        self.payload = payload
        return io.BytesIO(self.body.encode("utf-8"))


def python_record(request, body=None):
    """One adapter completion as autotune calls it; returns (record, payload)."""
    served = _Served(request["body"] if body is None else body)
    ids = list(range(request["prompt_tokens"]))
    with unittest.mock.patch.object(adapter.ui, "enabled", return_value=False):
        record = adapter.Server.completion(served, ids, request["generated_tokens"],
                                           warm=request.get("warm", False),
                                           measure=request.get("measure", True))
    return {key: record[key] for key in RECORD_KEYS}, served.payload


def python_vector(requests):
    records = [python_record(request)[0] for request in requests]
    # autotune.py excludes the warm-up and summarizes only the screen requests.
    screen = records[1:]
    summary = metrics([dict(r, ttft=1.0, wall=1.0) for r in screen])
    return {
        "records": records,
        "metrics": {key: summary[key] for key in SUMMARY_KEYS},
        "spread": {key: [min(r[key] for r in screen), max(r[key] for r in screen)]
                   for key in SUMMARY_KEYS},
    }


class V6ScreenRecordVectorTests(unittest.TestCase):
    def test_python_adapter_reproduces_the_shared_screen_vectors(self):
        vector = json.loads(VECTOR.read_text(encoding="utf-8"))
        self.assertEqual([(r["prompt_tokens"], r["generated_tokens"]) for r in vector["requests"]],
                         [(64, 8), (512, 64)])
        expected = {key: vector[key] for key in ("records", "metrics", "spread")}
        self.assertEqual(python_vector(vector["requests"]), expected)

    def test_python_adapter_reproduces_the_verify_repetition_vectors(self):
        vector = json.loads((FIXTURES / "o03_1_v6_verify_records.json").read_text(encoding="utf-8"))
        self.assertEqual([(r["prompt_tokens"], r["generated_tokens"]) for r in vector["requests"]],
                         [(64, 8), (512, 64), (512, 64)])
        expected = {key: vector[key] for key in ("records", "metrics", "spread")}
        self.assertEqual(python_vector(vector["requests"]), expected)
        # Two different repetitions: a two-sample median is their mean.
        self.assertNotEqual(vector["records"][1]["gen"], vector["records"][2]["gen"])

    def test_python_adapter_reproduces_the_prefix_cache_vectors(self):
        vector = json.loads((FIXTURES / "o03_1_v6_prefix_records.json").read_text(encoding="utf-8"))
        requests = vector["requests"]
        self.assertEqual([(r["prompt_tokens"], r["generated_tokens"], r["warm"], r["measure"])
                          for r in requests],
                         [(2048, 64, False, True), (2048, 8, True, False), (2048, 64, True, True)])
        results = [python_record(request) for request in requests]
        self.assertEqual([payload["cache_prompt"] for _, payload in results], [False, True, True])
        # autotune keeps only the cold and warm records; populate is discarded.
        self.assertEqual({"cold": results[0][0], "warm": results[2][0]}, vector["records"])
        warm = vector["records"]["warm"]
        self.assertEqual(warm["prefill"], warm["prompt_tokens"] * 1000 / warm["timings"]["prompt_ms"])
        self.assertNotEqual(warm["prefill"],
                            warm["total_prompt_tokens"] * 1000 / warm["timings"]["prompt_ms"])
        for refused in vector["refused"]:
            with self.subTest(refused["case"]), self.assertRaises(RuntimeError):
                python_record(requests[2], refused["body"])
        # Divergence: Python defaults a missing populate cache count to 0.
        python_record(requests[1], vector["populate_without_cache_count"])


if __name__ == "__main__":
    unittest.main()
