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
