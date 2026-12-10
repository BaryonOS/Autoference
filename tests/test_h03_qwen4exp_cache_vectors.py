"""Cross-language synthetic Qwen4Exp persistent-cache vectors.

The unchanged Python reference and portable Rust fixture each check the
same arithmetic; these are not observed allocations or model identity.
"""
import json
import pathlib
import unittest

from gguf import memory_estimate
from test_qwen4exp import fixture, H, VERSION


class Qwen4ExpCacheVectors(unittest.TestCase):
    def test_persistent_cache_vectors_match_python_reference(self):
        path = (pathlib.Path(__file__).resolve().parents[1] /
                "native/core/tests/fixtures/h03-qwen4exp-cache-vectors.json")
        vectors = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(len(vectors), 4)
        for vector in vectors:
            with self.subTest(context=vector["context"], precision=vector["precision"],
                              draft_support=vector["draft_support"]):
                result = memory_estimate(fixture(), vector["context"], vector["precision"],
                                         VERSION, H if vector["draft_support"] else "")
                actual = {
                    "padded_context": result["padded_context"],
                    "target_key": result["target_k_bytes"],
                    "target_value": result["target_v_bytes"],
                    "target_indexer": result["indexer_bytes"],
                    "draft_key": result["draft_k_bytes"],
                    "draft_value": result["draft_v_bytes"],
                    "draft_indexer": result["draft_indexer_bytes"],
                    "recurrent_total": result["recurrent_allow"],
                    "recurrent_regular": result["recurrent_layer_bytes"][0],
                    "recurrent_ple": result["recurrent_layer_bytes"][1],
                    "rollback_regular": result["rollback_per_pending_layer_bytes"][0],
                    "rollback_ple": result["rollback_per_pending_layer_bytes"][1],
                    "bookkeeping": result["cache_bookkeeping_bytes"],
                    "ple_heads": result["ple_lookup_heads"],
                }
                expected = {key: vector[key] for key in actual}
                self.assertEqual(actual, expected)
                self.assertEqual(result["indexer_value_bytes"], 0)
                self.assertEqual(result["draft_cache_bookkeeping_bytes"], vector["bookkeeping"])


if __name__ == "__main__":
    unittest.main()
