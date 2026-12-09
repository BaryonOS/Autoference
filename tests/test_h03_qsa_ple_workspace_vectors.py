"""Shared synthetic QSA workspace and PLE page-span parity fixtures."""
import json
import pathlib
import unittest

from catalog import qwen4exp_graph_workspace, ple_active_page_span


class QsaPleWorkspaceVectors(unittest.TestCase):
    def test_shared_vectors_match_python_reference(self):
        path = (pathlib.Path(__file__).resolve().parents[1] /
                "native/core/tests/fixtures/h03-qsa-ple-workspace-vectors.json")
        vectors = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(len(vectors), 5)
        fields = (
            "pool_count_padded", "new_pool_count", "selection_width",
            "pool_input_bytes", "raw_and_pooled_gather_bytes",
            "pool_reduction_norm_rotation_bytes", "projection_and_query_bytes",
            "score_output_and_copy_bytes", "indexer_cpu_key_conversion_bytes",
            "unfused_full_mask_bytes", "selection_intermediate_bytes", "total_bytes",
        )
        for v in vectors:
            with self.subTest(layers=v["layers"], cells=v["cells"], ratio=v["ratio"]):
                geometry = {
                    "target_qsa_layer_ids": list(range(v["layers"])),
                    "draft_qsa_layer_ids": list(range(v["layers"])),
                    "indexer_pool_ratio": v["ratio"],
                    "padded_context": v["cells"], "indexer_head_size": v["dim"],
                    "indexer_query_heads": v["heads"], "indexer_top_k": v["top"],
                }
                for draft in (False, True):
                    actual = qwen4exp_graph_workspace(geometry, v["ubatch"], draft=draft)
                    self.assertEqual([actual.get(k, 0) for k in fields], v["expected"])
                    self.assertFalse(actual.get("per_head_score_matrix_allocated", False))
                self.assertEqual(ple_active_page_span(*v["ple"]), v["ple_expected"])


if __name__ == "__main__":
    unittest.main()
