"""Disposable synthetic engine records; no physical evidence or real database."""
import copy
import tempfile
import unittest
from pathlib import Path
import autotune
import scheduling as sched
from catalog import baseline,key,norm,space
from database import Database,SCHEMA_VERSION
from gguf import memory_estimate
from hardware import G
from local_knowledge import LocalProfileStore
from test_v011 import H,T
from test_qwen4exp import fixture,VERSION,CTX
from test_research_campaigns import manifest
from test_validation_scheduling import trial,measurement


class LocalProfileTests(unittest.TestCase):
    def setUp(self):
        self.directory=tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.path=Path(self.directory.name)/"test.sqlite3"
        self.db=Database(self.path)
        self.addCleanup(self.close)
        model=fixture()
        est=memory_estimate(model,CTX,"q8_0",VERSION,H)
        self.space=space(H,T,model,est,100*G,None,CTX)
        self.config=norm(baseline(self.space,T),T)
        self.alternative=norm(dict(self.config,threads=1),T)
        self.store=LocalProfileStore(self.db)

    def close(self):
        if self.db:
            self.db.close()
            self.db=None

    def add_run(self,rid,rate,quality=True,synthetic=False,status="completed"):
        meta=manifest(rid)
        meta["references"]=[{"primary":True,"key":key(self.config)}]
        if synthetic: meta["synthetic"]=True
        self.db.new_run(rid,rid,meta)
        def final(config,gen,nquality):
            row=trial(0,config,phase="final",nquality=nquality)
            data=row["data"]
            data["screen"]=[measurement(512,gen),measurement(512,gen)]
            data["long"]=[measurement(2048,gen),measurement(8192,gen)]
            data["metrics"]=measurement(512,gen)
            data["spread"]={"gen":[gen,gen],"prefill":[160,160]}
            data["final_metrics"]=autotune.final_metrics(data)
            i=self.db.start(rid,rid,"final","fixture",key(config),config)
            self.db.finish(i,"ok",data)
            return i
        ref=final(self.config,10.,len(sched.QUALITY_NAMES))
        candidate=final(self.alternative,rate,len(sched.QUALITY_NAMES) if quality else 0)
        self.db.end_run(rid,status)
        return meta,candidate,ref

    def admit(self,rid,rate,**kw):
        meta,c,r=self.add_run(rid,rate,**kw)
        return self.store.admit(rid,c,r,"gen"),meta

    def test_incumbent_persists_and_poorer_does_not_replace(self):
        first,meta=self.admit("first",20.)
        self.assertTrue(first["promoted"])
        worse,_=self.admit("worse",19.)
        self.assertFalse(worse["promoted"])
        self.assertEqual(self.store.candidates(meta,self.space,T,"gen")[0]["profile"],first["profile"])
        before=self.db.rows()
        self.close()
        self.db=Database(self.path)
        self.store=LocalProfileStore(self.db)
        self.assertEqual(self.db.rows(),before)
        self.assertEqual(self.db.db.execute("PRAGMA user_version").fetchone()[0],SCHEMA_VERSION)
        self.assertEqual(self.store.candidates(meta,self.space,T,"gen")[0]["profile"],first["profile"])
        better,_=self.admit("better",30.)
        self.assertTrue(better["promoted"])
        self.store.quarantine(better["profile"])
        self.assertEqual(self.store.candidates(meta,self.space,T,"gen")[0]["profile"],first["profile"])
        self.store.quarantine(first["profile"])
        self.assertEqual(self.store.candidates(meta,self.space,T,"gen"),[])

    def test_incomplete_synthetic_and_interrupted_never_promoted(self):
        for rid,kwargs in (("bad",{"quality":False}),("synthetic",{"synthetic":True}),
                           ("stop",{"status":"interrupted"})):
            with self.assertRaises(ValueError):
                self.admit(rid,40.,**kwargs)
        self.assertEqual(self.db.db.execute("SELECT COUNT(*) FROM local_profiles").fetchone()[0],0)

    def test_tampered_upper_cannot_promote_a_worse_candidate(self):
        first,_=self.admit("first",20.)
        with self.db.db:
            self.db.db.execute("UPDATE local_profiles SET upper=1")
        with self.assertRaises(ValueError):
            self.admit("worse",19.)
        self.assertEqual(self.db.db.execute("SELECT profile FROM local_profile_incumbents").fetchone()[0],
                         first["profile"])
        for table in ("local_profiles","local_profile_history"):
            self.assertEqual(self.db.db.execute("SELECT COUNT(*) FROM "+table).fetchone()[0],1)

    def test_missing_pointer_does_not_restart_the_comparison(self):
        self.admit("first",20.)
        with self.db.db:
            self.db.db.execute("DELETE FROM local_profile_incumbents")
        with self.assertRaises(ValueError):
            self.admit("worse",15.)
        with self.db.db:
            self.db.db.execute("DELETE FROM local_profile_history")
        with self.assertRaises(ValueError):
            self.admit("still-worse",14.)

    def test_repeated_candidate_cannot_reuse_a_corrupt_index_row(self):
        self.admit("first",20.)
        _,c,r=self.add_run("other",19.)
        other=self.store.admit("other",c,r,"gen")
        self.assertFalse(other["promoted"])
        self.assertEqual(self.store.admit("other",c,r,"gen"),other)
        with self.db.db:
            self.db.db.execute("UPDATE local_profiles SET lower=0 WHERE profile=?",(other["profile"],))
        with self.assertRaises(ValueError):
            self.store.admit("other",c,r,"gen")
        self.assertEqual(self.db.db.execute("SELECT COUNT(*) FROM local_profile_history").fetchone()[0],1)

    def test_rolled_back_pointer_blocks_promotion_but_cannot_block_quarantine(self):
        first,meta=self.admit("first",20.)
        self.admit("better",30.)
        with self.db.db:
            self.db.db.execute("UPDATE local_profile_incumbents SET profile=?",(first["profile"],))
        self.assertEqual(self.store.candidates(meta,self.space,T,"gen"),[])
        with self.assertRaises(ValueError):
            self.admit("middle",25.)
        self.store.quarantine(first["profile"])
        self.assertEqual(self.db.db.execute("SELECT state FROM local_profiles WHERE profile=?",
                         (first["profile"],)).fetchone()[0],"quarantined")
        self.assertEqual(self.store.candidates(meta,self.space,T,"gen"),[])
        with self.assertRaises(ValueError):
            self.admit("still-blocked",40.)

    def test_wrong_context_is_not_a_candidate(self):
        first,meta=self.admit("first",20.)
        self.assertEqual(self.store.candidates(meta,self.space,T,"gen")[0]["profile"],first["profile"])
        with self.db.db:
            self.db.db.execute("UPDATE local_profile_incumbents SET context='unrelated'")
        self.assertEqual(self.store.candidates(meta,self.space,T,"gen"),[])

    def test_malformed_source_cannot_prevent_quarantine_or_be_restored(self):
        self.admit("oldest",20.)
        self.admit("damaged",30.)
        latest,meta=self.admit("latest",40.)
        with self.db.db:
            self.db.db.execute("UPDATE experiments SET data='null' WHERE run_id='damaged'")
            self.db.db.execute("UPDATE experiments SET config='[]' WHERE run_id='oldest'")
        self.store.quarantine(latest["profile"])
        self.assertEqual(self.store.candidates(meta,self.space,T,"gen"),[])
        self.assertEqual(self.db.db.execute("SELECT COUNT(*) FROM local_profile_incumbents").fetchone()[0],0)
        self.assertEqual(self.db.db.execute("SELECT state FROM local_profiles WHERE profile=?",
                         (latest["profile"],)).fetchone()[0],"quarantined")

    def test_stale_incumbent_requires_explicit_quarantine_before_replacement(self):
        first,meta=self.admit("first",20.)
        with self.db.db:
            self.db.db.execute("UPDATE experiments SET data='null' WHERE run_id='first'")
        self.assertEqual(self.store.candidates(meta,self.space,T,"gen"),[])
        _,c,r=self.add_run("challenger",40.)
        with self.assertRaises(ValueError):
            self.store.admit("challenger",c,r,"gen")
        self.store.quarantine(first["profile"])
        self.assertTrue(self.store.admit("challenger",c,r,"gen")["promoted"])

    def test_quarantine_skips_stale_history_and_allows_clean_restart(self):
        first,_=self.admit("first",20.)
        self.admit("second",30.)
        third,meta=self.admit("third",40.)
        with self.db.db:
            self.db.db.execute("UPDATE experiments SET status='unsafe' WHERE run_id='second'")
        self.store.quarantine(third["profile"])
        self.assertEqual([p["profile"] for p in self.store.candidates(meta,self.space,T,"gen")],
                         [first["profile"]])
        self.store.quarantine(first["profile"])
        self.assertTrue(self.admit("replacement",21.)[0]["promoted"])

    def test_incompatible_and_stale_sources_abstain(self):
        first,meta=self.admit("first",20.)
        changed=copy.deepcopy(meta); changed["context"]*=2
        self.assertEqual(self.store.candidates(changed,self.space,T,"gen"),[])
        self.assertEqual(self.store.candidates(meta,self.space,T,"prefill"),[])
        with self.db.db:
            self.db.db.execute("UPDATE experiments SET status='unsafe' WHERE run_id='first' AND category='fixture'")
        self.assertEqual(self.store.candidates(meta,self.space,T,"gen"),[])
        self.assertEqual(self.db.db.execute("SELECT profile FROM local_profile_incumbents").fetchone()[0],first["profile"])

    def test_no_history_import_or_nested_transaction(self):
        self.add_run("old",20.)
        self.assertEqual(self.db.db.execute("SELECT COUNT(*) FROM local_profiles").fetchone()[0],0)
        with self.assertRaises(RuntimeError):
            with self.store.transaction():
                with self.store.transaction():
                    pass


class ObservedRangeParityTests(unittest.TestCase):
    def test_shared_native_observed_range_vector(self):
        import json
        import math
        from local_knowledge import _bounds
        path = Path(__file__).resolve().parents[1] / "native/contracts/tests/fixtures/o05_1_observed_ranges.json"
        fixture = json.loads(path.read_text(encoding="utf-8"))
        data = fixture["row"]["data"]
        self.assertTrue(all(math.isclose(v, data["final_metrics"][k], rel_tol=1e-9)
                            for k, v in autotune.final_metrics(data).items()))
        for objective, expected in fixture["expected"].items():
            actual = _bounds(data, objective)
            self.assertTrue(all(math.isclose(a, b, rel_tol=1e-9) for a, b in zip(actual, expected)))
