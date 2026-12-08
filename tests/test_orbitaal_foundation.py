import json
import pathlib
import sqlite3
import tempfile
import unittest

from orbitaal_tui.core import Event, Projection, Preferences, TOKENS, MAX_EVENTS, budget_fraction, safe_text, safe_lines, status_label
from orbitaal_tui.records import Records, PAGE_SIZE

class OrbitaalFoundationTests(unittest.TestCase):
    def test_tokens(self):
        self.assertEqual(TOKENS["upstream"]["revision"], "ds-1.1")
        self.assertEqual(Preferences().palette()["blade"], "#E6EBF5")
        self.assertEqual(Preferences().palette()["device"], "#42D27F")
        self.assertEqual(Preferences(theme="contrast").palette()["focus"], "#FFE34D")
        self.assertEqual(Preferences(neutral=True).palette()["panel"], "#111111")
        self.assertEqual(Preferences().duration("boot"), 0)
        self.assertEqual(Preferences(motion="full").duration("boot"), 1400)
        self.assertIn("Executed", status_label("ok"))
        self.assertNotIn("Qualified", status_label("ok"))

    def test_progress(self):
        for a,b in [(None,4),(1,0),(2,1),(-1,4),(True,1),(float("nan"),4),(1,float("inf"))]:
            self.assertIsNone(budget_fraction(a,b))
        self.assertEqual(budget_fraction(2,4), .5)

    def test_controls(self):
        self.assertNotIn("\x1b", safe_text("\x1b[31m"))
        self.assertNotIn("\u202e", safe_text("abc\u202e"))
        self.assertEqual(safe_lines("a\nb"), "a\nb")

    def test_projection(self):
        p = Projection()
        for i in range(MAX_EVENTS + 50):
            self.assertTrue(p.apply(Event("demo",i,"event",{"message":"simulated"},True)))
        self.assertEqual(len(p.recent), MAX_EVENTS)
        self.assertFalse(p.apply(Event("demo",0,"event",{},True)))
        with self.assertRaises(ValueError):
            p.apply(Event("other",999,"event",{},True))
        with self.assertRaises(ValueError):
            p.apply(Event("demo",999,"event",{},False))
        with self.assertRaises(ValueError):
            Event("demo",0,"event",{"text":"x"*40000},True)
        with self.assertRaises(ValueError):
            Event("demo",0,"event",{"bad":float("nan")},True)
        raw=json.dumps(dict(schema=1,session="demo",sequence=999,kind="event",payload={},synthetic=True)).encode()
        self.assertTrue(p.apply(Event.from_line(raw)))
        self.assertGreater(p.gaps,0)

    def test_readonly_paged_database(self):
        with tempfile.TemporaryDirectory() as d:
            path=pathlib.Path(d)/"experiments.sqlite3"
            conn=sqlite3.connect(path)
            conn.executescript("""
            CREATE TABLE runs(id TEXT PRIMARY KEY, signature TEXT, started REAL, ended REAL, status TEXT, metadata TEXT);
            CREATE TABLE experiments(id INTEGER PRIMARY KEY, run_id TEXT, signature TEXT, phase TEXT, category TEXT, config_key TEXT, config TEXT, started REAL, ended REAL, status TEXT, data TEXT);
            INSERT INTO runs VALUES('demo','sig',1,2,'interrupted','{}');
            """)
            for i in range(PAGE_SIZE+2):
                conn.execute("INSERT INTO experiments VALUES(?,?,?,?,?,?,?,?,?,?,?)",(i+1,"demo","sig","final","verify","key","{}",1,2,"unsafe" if i==0 else "ok","{}"))
            conn.commit(); conn.close()
            before=path.read_bytes()
            r=Records(path)
            rows,more=r.experiments()
            self.assertEqual(len(rows),PAGE_SIZE); self.assertTrue(more)
            self.assertEqual(len(r.experiments(offset=PAGE_SIZE)[0]),2)
            self.assertEqual(r.experiments("unsafe")[0][0]["status"],"unsafe")
            self.assertEqual(r.runs()[0][0]["status"],"interrupted")
            self.assertEqual(r.detail("experiments",1)["status"],"unsafe")
            with r.connect() as c:
                with self.assertRaises(sqlite3.OperationalError):
                    c.execute("DELETE FROM experiments")
            self.assertEqual(path.read_bytes(),before)
            with self.assertRaises(FileNotFoundError):
                Records(path.with_name("missing")).runs()
