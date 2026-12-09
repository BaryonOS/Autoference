"""Synthetic runtime allocation evidence parity; no runtime is launched."""
import json
import pathlib
import tempfile
import unittest

from adapter import qwen4exp_allocation_evidence


class AllocationEvidenceVectors(unittest.TestCase):
    def test_shared_vectors_match_python_reference(self):
        path = (pathlib.Path(__file__).resolve().parents[1] /
                "native/core/tests/fixtures/h03-allocation-evidence-vectors.json")
        vectors = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(len(vectors), 8)
        m = 1024 * 1024
        e = {"padded_context": 524288, "target_k_bytes": 10*m,
             "target_v_bytes": 10*m, "kv_type": "q8_0",
             "target_dense_layer_ids": [0, 1], "indexer_bytes": 5*m,
             "indexer_type": "q8_0"}
        allocation = {"gpu_kv_bytes_bound": 0, "gpu_indexer_bytes_bound": 0,
                      "recurrent_state_bytes": 0, "draft_rollback_bytes": 0,
                      "gpu_recurrent_bytes_bound": 0, "gpu_rollback_bytes_bound": 0,
                      "ple_lazy_mapping_required": False, "scratch_bytes": 3*m,
                      "gpu_scratch_bytes": 0}
        def mib(x):
            return f"{x//100}.{x%100:02d}"
        for i, v in enumerate(vectors):
            with self.subTest(case=i), tempfile.TemporaryDirectory() as d:
                backend = "Vulkan0" if v["unknown_backend"] else "CPU"
                lines = [
                    f"llama_kv_cache: {backend} KV buffer size = {mib(v['regular_host'])} MiB",
                    "llama_kv_cache: size = 20.00 MiB (524288 cells, 2 layers, 1/1 seqs), "
                    f"K (q8_0): {mib(1000+v['regular_k_delta'])} MiB, V (q8_0): 10.00 MiB",
                ]
                if v["marker"]:
                    lines.append("creating indexer KV cache, size = 524288 cells")
                lines += [
                    "llama_kv_cache: CPU KV buffer size = 5.00 MiB",
                    "llama_kv_cache: size = 5.00 MiB (524288 cells, 2 layers, 1/1 seqs), "
                    f"K (q8_0): 5.00 MiB, V (q8_0): {mib(v['indexer_v'])} MiB",
                ]
                lines.extend(f"sched_reserve: CPU compute buffer size = {mib(x)} MiB"
                             for x in v["compute"])
                log = pathlib.Path(d) / "fixture.log"
                log.write_text("\n".join(lines)+"\n", encoding="utf-8")
                if v["ok"]:
                    result = qwen4exp_allocation_evidence(log, {}, e, allocation)
                    self.assertTrue(result["verified"])
                    self.assertEqual(result["compute_allocations"][0]["host_bytes"],
                                     2*m)
                else:
                    with self.assertRaises(RuntimeError):
                        qwen4exp_allocation_evidence(log, {}, e, allocation)


if __name__ == "__main__":
    unittest.main()
