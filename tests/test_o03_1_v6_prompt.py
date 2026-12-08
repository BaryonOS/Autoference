"""Synthetic v6 prompt parity fixtures; never a model or hardware benchmark."""
import hashlib
import json
from pathlib import Path
import unittest

from adapter import Server


class V6PromptFixtureTests(unittest.TestCase):
    def test_existing_python_adapter_matches_shared_prompt_vectors(self):
        path = (Path(__file__).resolve().parents[1] /
                "native/contracts/tests/fixtures/o03_1_v6_prompt_text.json")
        vectors = json.loads(path.read_text(encoding="utf-8"))

        class Capture:
            def __init__(self, n):
                self.n = n
                self.text = None

            def tokens(self, text):
                self.text = text
                return list(range(self.n + 2))

        for vector in vectors:
            n = vector["prompt_tokens"]
            with self.subTest(n=n):
                capture = Capture(n)
                # Reuse the actual Python generator with an owned fake
                # tokenizer. No model, network, process or execution.
                ids = Server.bench_prompt(capture, n)
                self.assertEqual(ids, list(range(n)))
                raw = capture.text.encode("utf-8")
                self.assertEqual(len(raw), vector["utf8_bytes"])
                self.assertEqual(len(capture.text.splitlines()) - 1, vector["records"])
                self.assertEqual(hashlib.sha256(raw).hexdigest(), vector["text_sha256"])


if __name__ == "__main__":
    unittest.main()
