"""Software-only collective predictor tests; no physical research evidence."""
import copy
import dataclasses
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch
from collective.learning import baseline as b


class CollectiveLearningTests(unittest.TestCase):
    def setUp(self):
        self.rows=b.generated()

    def test_reproducible_snapshot_and_abstention(self):
        first=b.snapshot(self.rows)
        self.assertEqual(first,b.snapshot(b.generated()))
        self.assertEqual(b.verify_snapshot(first),first)
        model=first["payload"]["model"]
        self.assertIsNone(b.recommend(model,(10000,)*len(b.FEATURES)))
        report=first["payload"]["evaluation"]
        self.assertFalse(report["production_eligible"])
        self.assertGreater(report["accepted"],0)
        self.assertEqual(report["evaluated"],report["accepted"]+report["abstained"])
        self.assertIsNotNone(report["kernel_mae_accepted"])

    def test_holdout_targets_do_not_change_fit_or_calibration(self):
        changed=tuple(dataclasses.replace(r,target=r.target+1)
                      if r.split=="evaluation" and r.target is not None else r
                      for r in self.rows)
        self.assertEqual(b.fit(self.rows),b.fit(changed))
        self.assertEqual(b.calibrate(b.fit(self.rows),self.rows),
                         b.calibrate(b.fit(changed),changed))

    def test_learning_new_training_results_changes_model_not_prior_snapshot(self):
        old=b.snapshot(self.rows)
        fresh=b.Fixture(20,"train",(32,99,100,8,50,3),"ok",60)
        new=b.snapshot(self.rows+(fresh,))
        self.assertNotEqual(old["sha256"],new["sha256"])
        self.assertNotEqual(old["payload"]["model"]["training_sha256"],
                            new["payload"]["model"]["training_sha256"])
        self.assertEqual(old,b.snapshot(self.rows))

    def test_leakage_duplicate_and_empirical_rejected(self):
        row=self.rows[0]
        for extra in (row,dataclasses.replace(row,split="evaluation",
                                              x=(99,)+row.x[1:]),
                      dataclasses.replace(row,group=99,source="empirical")):
            with self.assertRaises(ValueError):
                b.fit(self.rows+(extra,))

    def test_failure_is_not_zero_performance_and_digest_detects_changes(self):
        with self.assertRaises(ValueError):
            b.validate([b.Fixture(20,"train",(1,)*len(b.FEATURES),"failed",0)])
        data=b.snapshot(self.rows)
        altered=copy.deepcopy(data)
        altered["payload"]["evaluation"]["accepted"]+=1
        with self.assertRaises(ValueError):
            b.verify_snapshot(altered)

    def test_checkpoint_not_overwritten(self):
        with tempfile.TemporaryDirectory() as d:
            output=Path(d)/"fixture.json"
            with patch("sys.argv",["fixture","--output",str(output)]):
                b.main()
                original=output.read_bytes()
                with self.assertRaises(FileExistsError):
                    b.main()
            self.assertEqual(original,output.read_bytes())


class CollectiveEmpiricalPreviewVectorTests(unittest.TestCase):
    def test_independent_integer_json_canonical_vectors(self):
        import hashlib
        import json
        path = (Path(__file__).resolve().parents[1] /
                "collective/cloudflare/empirical/vectors.json")
        data = json.loads(path.read_text(encoding="utf-8"))
        self.assertIs(data["synthetic_contract_vectors_only"], True)
        for vector in data["vectors"]:
            row = vector["record"]
            schema = row["schema"]
            inputs = {
                "context": {"schema": schema, "kind": "context", "context": row["context"]},
                "cell": {"schema": schema, "kind": "cell", "context": row["context"],
                         "parameters": row["parameters"]},
                "record": {"schema": schema, "kind": "record", "record": row},
            }
            actual = {
                key: hashlib.sha256(json.dumps(value, sort_keys=True,
                    ensure_ascii=True, separators=(",", ":"), allow_nan=False).encode("utf-8")).hexdigest()
                for key, value in inputs.items()
            }
            self.assertEqual(actual, vector["expected"])

    def test_independent_offline_comparison_plan_vector(self):
        import hashlib
        import json
        root = Path(__file__).resolve().parents[1]
        folder = root / "collective/cloudflare/empirical"
        fixture = json.loads((folder / "comparison-plan-vector.json").read_text(encoding="utf-8"))
        row = json.loads((folder / "vectors.json").read_text(encoding="utf-8"))["vectors"][0]["record"]
        w = json.loads((root / "native/core/tests/fixtures/w04_1_scheduled_experiment_identity.json")
                       .read_text(encoding="utf-8"))
        self.assertIs(fixture["synthetic_contract_vector_only"], True)
        plan = fixture["plan"]
        expected = {
            "schema": "collective-offline-comparison-plan-fixture-v1",
            "domain": row["context"]["domain"],
            "protocol_sha256": row["context"]["workload"]["protocol_sha256"],
            "objective": row["context"]["workload"]["objective"],
            "entries": [{key: entry[key] for key in ("purpose", "ordinal", "scenario_sha256")}
                        for entry in w["schedule"]["entries"]],
        }
        self.assertEqual(plan, expected)
        encoded = json.dumps(expected, sort_keys=True, ensure_ascii=True,
                             separators=(",", ":"), allow_nan=False).encode("utf-8")
        self.assertEqual(hashlib.sha256(encoded).hexdigest(), fixture["plan_sha256"])
        self.assertNotIn(fixture["plan_sha256"], (w["context_sha256"], w["schedule_sha256"]))
