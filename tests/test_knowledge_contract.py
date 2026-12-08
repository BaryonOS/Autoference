"""Synthetic fixtures only: local identity and explicit read-only index."""
import copy
import time
import unittest

from catalog import CPU_NEUTRAL_GPU_FIELDS, baseline, norm, space, key
from database import Database
from gguf import memory_estimate
from hardware import G
from knowledge_contract import local_exploration_key, completed_exploration_index
from test_v011 import H, T
from test_qwen4exp import fixture, VERSION, CTX
from test_research_campaigns import manifest, sample


class LocalKnowledgeTests(unittest.TestCase):
    def setUp(self):
        model = fixture()
        estimate = memory_estimate(model, CTX, "q8_0", VERSION, H)
        self.space = space(H, T, model, estimate, 100 * G, None, CTX)
        self.config = norm(baseline(self.space, T), T)
        self.meta = manifest("fixture")
        self.legacy = {k: v for k, v in self.config.items() if k not in CPU_NEUTRAL_GPU_FIELDS}

    def cell(self, meta, config, objective="gen"):
        return local_exploration_key(meta, config, self.space, T, objective)

    def test_equivalent_inactive_parameters_and_resource_admission(self):
        changed = copy.deepcopy(self.meta)
        changed["safe_gpu"] = {"untrusted": "transient"}
        self.assertEqual(self.cell(self.meta, self.config), self.cell(changed, self.legacy))

    def test_material_identity_or_objective_changes(self):
        changed = copy.deepcopy(self.meta)
        changed["context"] *= 2
        self.assertNotEqual(self.cell(self.meta, self.config), self.cell(changed, self.config))
        self.assertNotEqual(self.cell(self.meta, self.config), self.cell(self.meta, self.config, "prefill"))

    def test_refuse_unknown_parameters_or_identity(self):
        with self.assertRaises(RuntimeError):
            self.cell(self.meta, dict(self.legacy, cpu_moe=True))
        with self.assertRaises(ValueError):
            self.cell({}, self.config)

    def test_index_is_explicit_and_preserves_original_rows(self):
        # Ephemeral in-memory software fixture; never a scientific corpus.
        db = Database(":memory:")
        self.addCleanup(db.close)
        db.new_run("fixture", "fixture", self.meta)
        def add(config, status="ok", synthetic=False):
            data = sample(config)
            if synthetic:
                data["synthetic"] = True
            i = db.start("fixture", "fixture", "screen", "random", key(config), config)
            db.finish(i, status, data)
            return i
        first = add(self.config)
        second = add(self.legacy)
        add(self.config, "unsafe")
        add(self.config, "interrupted")
        add(self.config, synthetic=True)
        db.end_run("fixture", "completed")
        before = db.rows()
        with self.assertRaises(ValueError):
            completed_exploration_index(db, self.meta, self.space, T, "gen")
        result = completed_exploration_index(
            db, self.meta, self.space, T, "gen", run_id="fixture",
            deadline=time.monotonic() + 10,
        )
        self.assertEqual(result, {self.cell(self.meta, self.config): (first, second)})
        self.assertEqual(db.rows(), before)
