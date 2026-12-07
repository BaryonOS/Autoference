#!/usr/bin/env python3
"""Prepare isolated local release acceptance data without starting inference."""
import argparse
from contextlib import closing
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import sqlite3
import sys
import time

sys.path.insert(0,str(Path(__file__).resolve().parents[1]))
from database import Database, SCHEMA_VERSION

ORDERS={'runs':'id','experiments':'id','research_checkpoints':'run_id,sequence',
        'research_campaigns':'id','campaign_sessions':'run_id'}

def readonly(path):
    if not path.is_file():
        raise FileNotFoundError(path)
    conn=sqlite3.connect(path.resolve().as_uri()+'?mode=ro',uri=True,timeout=10)
    conn.execute('PRAGMA query_only=ON')
    return conn

def table_fingerprints(conn):
    """Hash the exact stored values, not parsed/re-serialized metadata."""
    tables={r[0] for r in conn.execute("SELECT name FROM sqlite_master WHERE type='table'")}
    result={}
    for name,order in ORDERS.items():
        if name not in tables: continue
        digest=hashlib.sha256(); count=0
        for row in conn.execute(f'SELECT * FROM {name} ORDER BY {order}'):
            digest.update(json.dumps(tuple(row),ensure_ascii=True,separators=(',',':')).encode())
            digest.update(b'\n'); count+=1
        result[name]={'rows':count,'sha256':digest.hexdigest()}
    return result

def check(conn):
    if [r[0] for r in conn.execute('PRAGMA quick_check(1)')]!=['ok']:
        raise RuntimeError('SQLite integrity check failed')

def prepare(source,destination,copy_runs):
    """Caller must hold the same single-user lock as autotune.main."""
    source=Path(source).expanduser().resolve()
    destination=Path(destination).expanduser().resolve()
    if destination==source or source in destination.parents:
        raise ValueError('Acceptance output must be outside original results')
    if destination.exists():
        raise FileExistsError('Choose a new acceptance directory; no existing data will be overwritten')
    if not copy_runs or any(not re.fullmatch(r'\d{8}-\d{6}-[0-9a-f]{8}',r) for r in copy_runs):
        raise ValueError('Specify actual historical run IDs')
    if len(set(copy_runs))!=len(copy_runs):
        raise ValueError('Duplicate historical run ID')
    original=source/'experiments.sqlite3'
    os.umask(0o077)
    destination.mkdir(mode=0o700,parents=True,exist_ok=False)
    backup=destination/'original-backup.sqlite3'
    migration=destination/'migration-test.sqlite3'
    output=destination/'results'; output.mkdir(mode=0o700)
    # Use SQLite's backup API rather than copying a potentially WAL-backed DB.
    with closing(readonly(original)) as src:
        check(src); original_version=src.execute('PRAGMA user_version').fetchone()[0]
        before=table_fingerprints(src)
        for rid in copy_runs:
            if not src.execute('SELECT 1 FROM runs WHERE id=?',(rid,)).fetchone():
                raise RuntimeError('Historical run missing from original database: '+rid)
        with closing(sqlite3.connect(backup)) as dst:
            deadline=time.monotonic()+120
            def progress(status,remaining,total):
                if time.monotonic()>=deadline:
                    raise RuntimeError('SQLite backup deadline exceeded')
            src.backup(dst,pages=256,progress=progress)
            dst.execute('PRAGMA journal_mode=DELETE')
            check(dst)
            if table_fingerprints(dst)!=before:
                raise RuntimeError('Backup does not match original records')
    shutil.copyfile(backup,migration)
    # Run only the actual schema migration, not abandonment recovery.
    db=Database(migration)
    try:
        db.integrity_check()
        migrated_version=db.db.execute('PRAGMA user_version').fetchone()[0]
        migrated=table_fingerprints(db.db)
        if migrated_version!=SCHEMA_VERSION or any(migrated.get(k)!=v for k,v in before.items()):
            raise RuntimeError('Migration altered historical records')
    finally:
        db.close()
    # The physical acceptance database starts from the original backup and
    # will exercise the actual migration again under a fresh authorization.
    shutil.copyfile(backup,output/'experiments.sqlite3')
    for rid in copy_runs:
        raw=source/rid
        if not raw.is_dir() or raw.is_symlink() or not (raw/'manifest.json').is_file():
            raise RuntimeError('Missing original raw run directory: '+rid)
        if any(p.is_symlink() or not (p.is_file() or p.is_dir()) for p in raw.rglob('*')):
            raise RuntimeError('Non-regular entry in historical run directory: '+rid)
        shutil.copytree(raw,output/rid)
    with closing(readonly(original)) as src:
        if src.execute('PRAGMA user_version').fetchone()[0]!=original_version or table_fingerprints(src)!=before:
            raise RuntimeError('Original database changed during acceptance preparation')
    result={'status':'prepared','original_schema':original_version,'migration_schema':migrated_version,
            'historical_tables':before,'copied_raw_run_ids':copy_runs,
            'original_records_unchanged':True,'physical_inference_started':False,
            'backup':str(backup),'migration_test':str(migration),'acceptance_output':str(output)}
    (destination/'preparation.json').write_text(json.dumps(result,indent=2)+'\n')
    return result

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--source',required=True,type=Path)
    parser.add_argument('--destination',required=True,type=Path)
    parser.add_argument('--copy-run',action='append',required=True)
    a=parser.parse_args()
    lockdir=Path.home()/'.cache'/'universal-inference-autotuner'
    lockdir.mkdir(mode=0o700,parents=True,exist_ok=True)
    with (lockdir/'run.lock').open('a+') as lock:
        try: fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
        except BlockingIOError: parser.error('Another local Autoference session owns the lock; no backup started')
        try: result=prepare(a.source,a.destination,a.copy_run)
        except (OSError,ValueError,RuntimeError,sqlite3.Error) as exc:
            parser.exit(2,'Acceptance preparation failed; do not use partial output: '+str(exc)+'\n')
    print(json.dumps(result,indent=2))

if __name__=='__main__': main()
