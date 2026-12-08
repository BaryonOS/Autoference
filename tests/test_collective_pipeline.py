"""Persistent end-to-end software fixtures. Never physical evidence."""
import dataclasses
import sqlite3
import tempfile
import unittest
from pathlib import Path
from collective.learning import baseline as b
from collective.learning.pipeline import FixtureStore,cell_key,context_key,payload,decode,demo


class PipelineTests(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(":memory:")
        self.addCleanup(self.db.close)
        self.store = FixtureStore(self.db)
        self.row = b.generated()[0]

    def ingest(self,row,now=100):
        token = self.store.claim(row,now=now)
        self.assertIsNotNone(token)
        return self.store.submit(payload(row),token,now=now+1)

    def test_expiry_duplicate_and_idempotent_submission(self):
        token = self.store.claim(self.row,now=100,ttl=2)
        self.assertIsNone(self.store.claim(self.row,now=101))
        new = self.store.claim(self.row,now=102)
        with self.assertRaises(ValueError):
            self.store.submit(payload(self.row),token,now=103)
        receipt = self.store.submit(payload(self.row),new,now=103)
        self.assertEqual(self.store.submit(payload(self.row),new,now=999),receipt)
        with self.assertRaises(ValueError):
            self.store.submit(payload(dataclasses.replace(self.row,target=self.row.target+1)),new,now=103)
        self.assertIsNone(self.store.claim(self.row,now=999))
        self.assertEqual(len(self.store.rows()),1)

    def test_minimization_and_scientific_identity(self):
        data = payload(self.row)
        for key in ("device_id","hostname","path","ip","prompt"):
            with self.assertRaises(ValueError):
                decode(dict(data,**{key:"disallowed"}))
        with self.assertRaises(ValueError):
            decode(dict(data,source="empirical"))
        self.assertEqual(cell_key(self.row),cell_key(dataclasses.replace(self.row,group=999,split="evaluation",
                                                                       x=tuple(map(float,self.row.x)))))
        self.assertNotEqual(cell_key(self.row),cell_key(dataclasses.replace(self.row,x=(*self.row.x[:-1],3))))

    def test_negative_results_and_review_not_zero(self):
        rejected = dataclasses.replace(self.row,outcome="rejected",target=None)
        receipt = self.ingest(rejected)
        self.assertEqual(self.store.rows()[0].outcome,"rejected")
        self.assertIsNone(self.store.rows()[0].target)
        self.assertIsNone(self.store.claim(rejected,now=10000))
        with self.assertRaises(ValueError):
            self.store.qualify_fixture_profile(receipt,lower=1,upper=2)

    def test_incumbent_preserved_and_quarantine_rolls_back(self):
        row = self.row
        first = self.ingest(row)
        p,yes = self.store.qualify_fixture_profile(first,lower=row.target-.1,upper=row.target+.1)
        self.assertTrue(yes)
        worse = dataclasses.replace(row,x=(*row.x[:-1],3),target=row.target-1)
        receipt = self.ingest(worse)
        _,yes = self.store.qualify_fixture_profile(receipt,lower=worse.target-.1,upper=worse.target+.1)
        self.assertFalse(yes)
        self.assertEqual(self.store.incumbent(row)[0],p)
        better = dataclasses.replace(row,x=(*row.x[:-1],4),target=row.target+2)
        self.assertEqual(context_key(better),context_key(row))
        receipt = self.ingest(better)
        new,yes = self.store.qualify_fixture_profile(receipt,lower=better.target-.1,upper=better.target+.1)
        self.assertTrue(yes)
        self.assertEqual(self.store.incumbent(row)[0],new)
        self.store.quarantine(new)
        self.assertEqual(self.store.incumbent(row)[0],p)
        self.store.quarantine(p)
        self.assertIsNone(self.store.incumbent(row))

    def test_transaction_rollback_and_restart(self):
        with self.assertRaises(RuntimeError):
            with self.store.transaction():
                self.db.execute("INSERT INTO collective_fixture_cells VALUES('x','{}','leased','x',1,NULL)")
                raise RuntimeError("simulated failure")
        self.assertEqual(self.db.execute("SELECT COUNT(*) FROM collective_fixture_cells").fetchone()[0],0)
        with tempfile.TemporaryDirectory() as d:
            path=Path(d)/"demo.fixture.sqlite3"
            first=demo(path)
            second=demo(path)
            self.assertTrue(first["trained"])
            self.assertEqual(first["observations"],216)
            self.assertFalse(second["trained"])
            self.assertEqual(second["inserted"],0)
            self.assertEqual(first["artifact"],second["artifact"])

    def test_new_data_retrains_without_overwriting(self):
        for row in b.generated():
            self.ingest(row)
        first,trained=self.store.train_if_changed()
        self.assertTrue(trained)
        new=b.Fixture(20,"train",(32,99,100,8,50,3),"ok",60)
        self.ingest(new)
        second,trained=self.store.train_if_changed()
        self.assertTrue(trained)
        self.assertNotEqual(first["sha256"],second["sha256"])
        self.assertEqual(self.db.execute("SELECT COUNT(*) FROM collective_fixture_models").fetchone()[0],2)
