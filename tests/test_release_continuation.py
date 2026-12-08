"""Continuation checks use synthetic SQLite data, never invoke inference."""
import json
import sqlite3
import tempfile
import unittest
from pathlib import Path
from contextlib import closing
from tools.prepare_rc_acceptance import prepare,readonly
from tools.continue_rc_acceptance import verify_prepared
from test_release_preparation import RID

class ContinuationTests(unittest.TestCase):
    def test_prepared_copy_reused_and_historical_mutation_detected(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d); source=root/'source'; source.mkdir()
            with closing(sqlite3.connect(source/'experiments.sqlite3')) as db:
                db.executescript('''CREATE TABLE runs(id TEXT PRIMARY KEY,signature TEXT,started REAL,ended REAL,status TEXT,metadata TEXT);
                CREATE TABLE experiments(id INTEGER PRIMARY KEY AUTOINCREMENT,run_id TEXT,signature TEXT,phase TEXT,category TEXT,config_key TEXT,config TEXT,started REAL,ended REAL,status TEXT,data TEXT);''')
                db.execute('INSERT INTO runs VALUES(?,?,?,?,?,?)',(RID,'legacy',1,2,'completed','{}'))
                db.execute('INSERT INTO experiments VALUES(?,?,?,?,?,?,?,?,?,?,?)',
                    (1,RID,'legacy','screen','random','c','{}',1,2,'unsafe','{}'))
                db.commit()
            raw=source/RID; raw.mkdir(); (raw/'manifest.json').write_text('{}')
            accept=root/'acceptance'; prepare(source,accept,[RID])
            (accept/'memory-calibration-v017.jsonl').write_text('{}\n')
            out,_=verify_prepared(accept,source)
            with closing(sqlite3.connect(out/'experiments.sqlite3')) as db:
                db.execute('INSERT INTO runs VALUES(?,?,?,?,?,?)',('new','sig',3,4,'completed','{}')); db.commit()
            verify_prepared(accept,source)
            with closing(sqlite3.connect(out/'experiments.sqlite3')) as db:
                db.execute("UPDATE experiments SET status='ok' WHERE id=1"); db.commit()
            with self.assertRaises(RuntimeError): verify_prepared(accept,source)

if __name__=='__main__': unittest.main()
