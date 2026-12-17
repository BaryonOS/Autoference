"""Python side of the shared v6 screen-phase record vectors.

The native guarded fake runtime serves the same SSE bodies and must produce the
same deterministic record and summary fields. Synthetic bytes only: no model,
network, process or execution.
"""
import io
import json
from pathlib import Path
import unittest
from unittest import mock

import adapter
from adapter import Server
from catalog import metrics

VECTOR = (Path(__file__).resolve().parents[1] /
          "native/contracts/tests/fixtures/o03_1_v6_screen_records.json")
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

    def request(self, path, payload=None, stream=False, limit=120):
        assert path == "/completion" and stream
        return io.BytesIO(self.body.encode("utf-8"))


def python_vector(requests):
    records = []
    with mock.patch.object(adapter.ui, "enabled", return_value=False):
        for request in requests:
            served = _Served(request["body"])
            ids = list(range(request["prompt_tokens"]))
            record = Server.completion(served, ids, request["generated_tokens"])
            records.append({key: record[key] for key in RECORD_KEYS})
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


if __name__ == "__main__":
    unittest.main()
