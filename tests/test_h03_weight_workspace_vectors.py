"""Cross-language synthetic generic weight/workspace bounds, not measurements."""
import json
import pathlib
import unittest

from catalog import estimate_candidate


class WeightWorkspaceVectors(unittest.TestCase):
    def test_reference_cpu_peaks_include_weights_cache_and_workspace(self):
        path = (pathlib.Path(__file__).resolve().parents[1] /
                "native/core/tests/fixtures/h03-cpu-reference-vectors.json")
        vectors = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual({row["precision"] for row in vectors}, {"q8_0", "f16"})
        for row in vectors:
            with self.subTest(precision=row["precision"], batch=row["batch"]):
                config = {"batch": row["batch"], "ubatch": row["ubatch"], "gpu_layers": 0,
                          "flash": "on" if row["precision"] == "q8_0" else "off",
                          "kv_cache": row["precision"], "load_mode": "mmap",
                          "speculative": "none", "repack": False}
                geometry = {"max_heads": row["heads"], "kv_type": row["precision"],
                            "kv_bytes": row["kv_bytes"], "recurrent_allow": 0}
                actual, error = estimate_candidate(config, {"bytes": row["file_bytes"]},
                                                   geometry, 524288, 1 << 60, None, details=True)
                self.assertIsNone(error)
                self.assertEqual(actual["host_bytes"], row["expected_host_bytes"])
                self.assertEqual(actual["vram_bytes"], 0)
                for delta in (0, -1):
                    cap = row["minimum_cap_bytes"] + delta
                    bounded, blocked = estimate_candidate(config, {"bytes": row["file_bytes"]},
                                                          geometry, 524288, cap, None, details=True)
                    self.assertEqual(bounded["host_budget_bytes"], row["expected_host_bytes"] + delta)
                    self.assertEqual(blocked is None, delta == 0)

    def test_shared_vectors_match_python_reference(self):
        path = (pathlib.Path(__file__).resolve().parents[1] /
                "native/core/tests/fixtures/h03-weight-workspace-vectors.json")
        vectors = json.loads(path.read_text(encoding="utf-8"))
        self.assertEqual(len(vectors), 5)
        for v in vectors:
            with self.subTest(gpu_layers=v["gpu_layers"], cpu_moe=v["cpu_moe"]):
                model = {
                    "arch": "qwen35moe",
                    "bytes": v["file_bytes"],
                    "layers": len(v["layers"]),
                    "layer_bytes": {i: row[0] for i, row in enumerate(v["layers"])
                                    if row[0] is not None},
                    "expert_bytes": {i: row[1] for i, row in enumerate(v["layers"])
                                     if row[1] is not None},
                }
                for name in ("max_layer_bytes", "output_bytes_bound"):
                    if v[name] is not None:
                        model[name] = v[name]
                config = {
                    "batch": v["batch"], "ubatch": v["ubatch"],
                    "flash": "on" if v["flash_on"] else "off",
                    "gpu_layers": v["gpu_layers"], "cpu_moe": v["cpu_moe"],
                    "n_cpu_moe": v["n_cpu_moe"], "kv_offload": False,
                    "kv_cache": "f16", "speculative": "none",
                }
                geometry = {
                    "kv_bytes": 0, "kv_type": "f16", "max_heads": v["max_heads"],
                    "recurrent_allow": 0,
                }
                # Deliberately artificial envelope, no physical acquisition.
                gpu = {"vram_total": 1 << 60, "vram_used": 0}
                actual, error = estimate_candidate(config, model, geometry,
                    v["context"], 1 << 60, gpu, details=True)
                self.assertIsNone(error)
                exp = v["expected"]
                self.assertEqual(actual["gpu_weight_bytes_bound"], exp["total_bytes"])
                self.assertEqual(actual["gpu_global_bytes_bound"], exp["global_bytes"])
                self.assertEqual(actual["gpu_weight_bytes_bound"] -
                                 actual["gpu_global_bytes_bound"], exp["repeating_bytes"])
                self.assertEqual(actual["scratch_bytes"], exp["host_scratch_bytes"])
                # If CPU-only, evaluate the same hypothetical microbatch on
                # one GPU layer solely to isolate the scratch formula.
                if not config["gpu_layers"]:
                    config["gpu_layers"] = 1
                    actual, error = estimate_candidate(config, model, geometry,
                        v["context"], 1 << 60, gpu, details=True)
                    self.assertIsNone(error)
                # With no KV, recurrent, MoE cache or draft allocations, the
                # reference's remaining device bytes are generic scratch.
                self.assertEqual(actual["vram_bytes"] -
                                 int(actual["gpu_weight_bytes_bound"] * 1.3),
                                 exp["gpu_scratch_bytes_if_offloaded"])


if __name__ == "__main__":
    unittest.main()
