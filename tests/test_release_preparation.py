"""Verify isolated RC preparation against a real legacy SQLite fixture."""
import json
from pathlib import Path
import sqlite3
import tempfile
import unittest
from contextlib import closing
from tools.prepare_rc_acceptance import prepare,readonly,table_fingerprints

RID='20260101-120000-abcdef12'

class PreparationTests(unittest.TestCase):
    def test_backup_migration_and_original_raw_files_are_preserved(self):
        with tempfile.TemporaryDirectory() as d:
            root=Path(d); source=root/'original'; source.mkdir()
            path=source/'experiments.sqlite3'
            with closing(sqlite3.connect(path)) as db:
                db.executescript('''CREATE TABLE runs(id TEXT PRIMARY KEY,signature TEXT,started REAL,ended REAL,status TEXT,metadata TEXT);
                CREATE TABLE experiments(id INTEGER PRIMARY KEY AUTOINCREMENT,run_id TEXT,signature TEXT,phase TEXT,category TEXT,config_key TEXT,config TEXT,started REAL,ended REAL,status TEXT,data TEXT);''')
                db.execute('INSERT INTO runs VALUES(?,?,?,?,?,?)',(RID,'legacy',1,2,'completed','{"fixture":true}'))
                db.execute('INSERT INTO experiments VALUES(?,?,?,?,?,?,?,?,?,?,?)',
                    (1,RID,'legacy','screen','random','c','{}',1,2,'unsafe','{"reason":"fixture"}'))
                db.commit()
                before=table_fingerprints(db)
            raw=source/RID; raw.mkdir()
            (raw/'manifest.json').write_text('{}')
            (raw/'raw.txt').write_text('immutable fixture')
            destination=root/'acceptance'
            result=prepare(source,destination,[RID])
            self.assertTrue(result['original_records_unchanged'])
            self.assertEqual(result['historical_tables'],before)
            for dbpath,version in [(path,0),(destination/'original-backup.sqlite3',0),
                                   (destination/'migration-test.sqlite3',1),(destination/'results'/'experiments.sqlite3',0)]:
                with closing(readonly(dbpath)) as db:
                    self.assertEqual(db.execute('PRAGMA user_version').fetchone()[0],version)
                    actual=table_fingerprints(db)
                    self.assertTrue(all(actual[k]==v for k,v in before.items()))
            self.assertEqual((destination/'results'/RID/'raw.txt').read_text(),'immutable fixture')
            self.assertEqual((raw/'raw.txt').read_text(),'immutable fixture')
            with self.assertRaises(FileExistsError): prepare(source,destination,[RID])
            with self.assertRaises(ValueError): prepare(source,source/'nested',[RID])

if __name__=='__main__': unittest.main()
