"""H03.2 static parity vectors checked against the unchanged Python reference.

These are synthetic geometry inputs, not model files or measured allocations.
The same JSON is checked by portable Rust tests, independently of this test.
"""
import json
import pathlib
import unittest

from gguf import memory_estimate


class GenericKvVectors(unittest.TestCase):
    def test_selected_llama_scalar_reference_bytes(self):
        meta = {"llama.attention.head_count": 4, "llama.embedding_length": 128,
                "llama.context_length": 524288, "llama.block_count": 1}
        info = {"arch": "llama", "layers": 1, "meta": meta}
        self.assertEqual(memory_estimate(info, 524288)["kv_bytes"], 142_606_336)
        meta["llama.attention.head_count_kv"] = 1
        self.assertEqual(memory_estimate(info, 524288)["kv_bytes"], 35_651_584)
        self.assertEqual(memory_estimate(info, 524288, "f16")["kv_bytes"], 67_108_864)
        meta["llama.attention.key_length"] = 33
        self.assertEqual(memory_estimate(info, 524288)["kv_bytes"], 53_477_376)

    def test_shared_vectors_match_python_reference(self):
        path = (pathlib.Path(__file__).resolve().parents[1] /
                "native/core/tests/fixtures/h03-generic-kv-vectors.json")
        vectors = json.loads(path.read_text(encoding="utf-8"))
        self.assertGreater(len(vectors), 0)
        for vector in vectors:
            with self.subTest(architecture=vector["architecture"], precision=vector["precision"]):
                arch = vector["architecture"]
                layers = vector["layers"]
                n = len(layers)
                # Recurrent geometry is explicit; never infer it from an
                # architecture name, missing dimensions or a runtime flag.
                heads = [layer[0] if layer else 1 for layer in layers]
                kv_heads = [layer[0] if layer else 0 for layer in layers]
                keys = [layer[1] if layer else 0 for layer in layers]
                values = [layer[2] if layer else 0 for layer in layers]
                info = {
                    "arch": arch,
                    "layers": n,
                    "meta": {
                        f"{arch}.attention.head_count": heads,
                        f"{arch}.attention.head_count_kv": kv_heads,
                        f"{arch}.attention.key_length": keys,
                        f"{arch}.attention.value_length": values,
                        f"{arch}.attention.recurrent_layers": [layer is None for layer in layers],
                    },
                }
                result = memory_estimate(info, vector["context"], vector["precision"])
                actual = {
                    "layer_bytes": [result["kv_layer_bytes"][i] for i in range(n)],
                    "f16_layer_bytes": [result["f16_kv_layer_bytes"][i] for i in range(n)],
                    "regular_kv_bytes": result["kv_bytes"],
                    "dense_layers": result["dense_layers"],
                    "recurrent_layers": result["recurrent_layers"],
                    "recurrent_allowance_heuristic_bytes": result["recurrent_allow"],
                }
                self.assertEqual(actual, vector["expected"])
                self.assertFalse(result["mtp_tail_only"])
                self.assertIsNone(result["reviewed_runtime_revision"])


if __name__ == "__main__":
    unittest.main()
