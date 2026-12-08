#!/usr/bin/env python3
"""Continue a prepared acceptance directory; no installation or backup repetition.

The only inference commands are the existing guarded CLI with one explicit
local authorization of the two named sessions. Never publish raw credentials.
"""
import argparse
from collections import Counter
from contextlib import closing
import json
import os
from pathlib import Path
import subprocess
import sys
import time
import uuid

ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT))
from tools.prepare_rc_acceptance import readonly,table_fingerprints,check,ORDERS
from autotune import guided_plan_blocker
from research_campaign import valid_screen_observation
from catalog import key

def read_json(path):
    return json.loads(path.read_text())

def verify_prepared(root,source):
    root=root.resolve(); source=source.resolve()
    out=(root/'results').resolve()
    if root==source or source in root.parents or out!=root/'results':
        raise RuntimeError('Acceptance output must remain separate from the original')
    prep=read_json(root/'preparation.json')
    if prep.get('status')!='prepared' or prep.get('original_records_unchanged') is not True:
        raise RuntimeError('No verified preparation record')
    if (root/'original-backup.sqlite3').resolve()==(source/'experiments.sqlite3').resolve():
        raise RuntimeError('Backup points to original database')
    if (out/'experiments.sqlite3').resolve()!=out/'experiments.sqlite3':
        raise RuntimeError('Acceptance database must not be a symlink')
    if (out/'experiments.sqlite3').samefile(source/'experiments.sqlite3'):
        raise RuntimeError('Acceptance database aliases the original')
    with closing(readonly(source/'experiments.sqlite3')) as original, closing(readonly(root/'original-backup.sqlite3')) as backup, closing(readonly(out/'experiments.sqlite3')) as live:
        for db in (original,backup,live): check(db)
        if table_fingerprints(original)!=prep['historical_tables'] or table_fingerprints(backup)!=prep['historical_tables']:
            raise RuntimeError('Original or original backup differs from preparation')
        # Compare the exact historical rows, not just counts, even after new
        # campaign/experiment records have been appended to the separate DB.
        for table,order in ORDERS.items():
            if table not in prep['historical_tables']: continue
            fields=order.split(',')
            where=' AND '.join(k+'=?' for k in fields)
            cursor=backup.execute(f'SELECT * FROM {table} ORDER BY {order}')
            columns=[d[0] for d in cursor.description]
            idx=[columns.index(k) for k in fields]
            for row in cursor:
                got=live.execute(f'SELECT * FROM {table} WHERE {where}',tuple(row[i] for i in idx)).fetchone()
                if got!=row: raise RuntimeError('Historical acceptance record changed: '+table)
    if not (root/'memory-calibration-v017.jsonl').is_file():
        raise RuntimeError('Previously completed calibration output is missing')
    return out,prep

def unit_check():
    p=subprocess.run(['systemctl','--user','list-units','inference-autotuner-*.service',
         '--state=active,activating,deactivating','--no-legend','--plain','--no-pager'],
         capture_output=True,text=True,check=True,timeout=10)
    if p.stdout.strip(): raise RuntimeError('An owned inference unit remains active')

def run_ids(out):
    with closing(readonly(out/'experiments.sqlite3')) as db:
        return {r[0] for r in db.execute('SELECT id FROM runs')}

def run_cli(args,log):
    # Preserve stdout/stderr locally; do not capture/publish command secrets.
    with log.open('x') as f:
        p=subprocess.Popen([sys.executable,str(ROOT/'autotune.py'),*args],
                           stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,bufsize=1)
        try:
            for line in p.stdout:
                print(line,end='',flush=True); f.write(line); f.flush()
            return p.wait()
        except KeyboardInterrupt:
            # SIGINT is also delivered by the controlling terminal; do not
            # launch a second session or forcibly kill unrelated processes.
            try: p.wait(timeout=55)
            except subprocess.TimeoutExpired: raise RuntimeError('Interrupted; verify owned watchdog cleanup before another session')
            raise

def validate_session(out,before,source_id,campaign=None):
    with closing(readonly(out/'experiments.sqlite3')) as db:
        db.row_factory=__import__('sqlite3').Row
        added={r[0] for r in db.execute('SELECT id FROM runs')}-before
        if len(added)!=1: raise RuntimeError('Expected exactly one newly recorded acceptance session')
        rid=added.pop()
        run=db.execute('SELECT r.*,c.campaign_id FROM runs r JOIN campaign_sessions c ON c.run_id=r.id WHERE r.id=?',(rid,)).fetchone()
        if not run or run['status']!='completed': raise RuntimeError('Acceptance session did not complete normally')
        cid=run['campaign_id']; meta=json.loads(run['metadata'])
        if campaign and cid!=campaign: raise RuntimeError('Campaign identity changed')
        sources=meta.get('resume_sources',[])
        if not any(s.get('run_id')==source_id and s.get('experiment_ids') for s in sources):
            raise RuntimeError('Required compatible source observations were not reused')
        counts=Counter(); valid=0; references=0
        for record in db.execute('SELECT * FROM experiments WHERE run_id=?',(rid,)):
            row=dict(record); row['config']=json.loads(row['config']); row['data']=json.loads(row['data']); row['key']=row['config_key']
            counts[row['status']]+=1; data=row['data']; guard=data.get('guard')
            if row['status'] in ('unsafe','running','abandoned'): raise RuntimeError('Unsafe or unclosed experiment')
            if data.get('physical_execution_started') or guard:
                if not guard or guard.get('cleanup_confirmed') is not True or guard.get('supervisor_valid') is not True:
                    raise RuntimeError('Unconfirmed watchdog cleanup')
            if valid_screen_observation(row):
                valid+=1
                if row['phase']=='reference': references+=1
        checkpoints=db.execute('SELECT COUNT(*) FROM research_checkpoints WHERE run_id=?',(rid,)).fetchone()[0]
        if not references or not checkpoints: raise RuntimeError('No verified fresh reference or durable checkpoint')
    manifest=read_json(out/rid/'manifest.json')
    sel=read_json(out/rid/'selection.json')
    if manifest.get('status')!='completed' or sel.get('status')!='completed':
        raise RuntimeError('Final reports do not establish normal completion')
    elapsed=sel.get('elapsed_seconds'); budget=manifest.get('effective_budget_seconds')
    if type(elapsed) not in (int,float) or type(budget) not in (int,float):
        raise RuntimeError('Missing session budget accounting')
    transitions=out/rid/'capability-transitions.jsonl'
    return {'session_id':rid,'campaign_id':cid,'status':'completed',
        'authorized_seconds':budget,'reported_elapsed_seconds':elapsed,
        'status_counts':dict(counts),'valid_screen_observations':valid,'fresh_reference_observations':references,
        'checkpoints':checkpoints,'cleanup_confirmed':True,
        'resume_sources':[{'run_id':s['run_id'],'observations':len(s['experiment_ids']),
             'configuration_projections':len(s.get('configuration_projections',[]))} for s in sources],
        'resume_diagnostics':manifest.get('resume_diagnostics',{}),
        'gpu_admission_initial':manifest.get('gpu_admission_initial'),
        'gpu_admission_final':manifest.get('gpu_admission_current'),
        'gpu_transitions':[json.loads(line) for line in transitions.read_text().splitlines()] if transitions.is_file() else [],
        'qualification':[{'id':q['id'],'qualified':q['qualified'],'status':q['status'],'counts':q['counts']} for q in sel.get('qualification_diagnostics',[])],
        'research_progress':sel.get('research_progress',{}),'research_coverage':sel.get('research_coverage',{}),
        'exploration_end_reason':sel.get('exploration_end_reason')}

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--acceptance',required=True,type=Path)
    parser.add_argument('--source',required=True,type=Path)
    parser.add_argument('--historical-run',required=True)
    parser.add_argument('--retry-run',required=True)
    parser.add_argument('--inspect-only',action='store_true')
    a=parser.parse_args()
    if os.geteuid()==0: parser.error('Run as your regular user')
    root=a.acceptance.expanduser().resolve(); source=a.source.expanduser().resolve()
    stamp=time.strftime('%Y%m%d-%H%M%S')+'-'+uuid.uuid4().hex[:8]
    try:
        unit_check()
        out,prep=verify_prepared(root,source)
        if not {a.historical_run,a.retry_run}<=set(prep['copied_raw_run_ids']):
            raise RuntimeError('Requested raw historical runs are not in the preparation record')
        historical=read_json(out/a.historical_run/'manifest.json')
        server=Path(historical['server']); model=Path(historical['model']['path'])
        ref=root/'retry-reference.json'
        reference=read_json(ref)
        with closing(readonly(out/'experiments.sqlite3')) as db:
            prior=db.execute("SELECT config,config_key,data FROM experiments WHERE run_id=? AND id=1 AND status='unsafe' AND phase='reference'",(a.retry_run,)).fetchone()
        if not prior or json.loads(prior[0])!=reference or prior[1]!=key(reference) or json.loads(prior[2]).get('config')!=reference:
            raise RuntimeError('Original reference or instrumentation record differs; do not rewrite it')
        if not os.access(server,os.X_OK) or not model.is_file():
            raise RuntimeError('Original model or runtime is unavailable')
        if historical.get('context')!=524288 or historical.get('kv_cache')!='q8_0':
            raise RuntimeError('Original protocol does not match the reviewed acceptance procedure')
        common=['--server',str(server),'--model',str(model),'--context','524288','--kv-cache','q8_0',
                '--reference-config',str(ref),'--primary-reference','user_1','--no-dashboard']
        plan=root/('plan-recheck-'+stamp)
        rc=run_cli(['plan-only','--output',str(plan),*common],root/('plan-recheck-'+stamp+'.log'))
        if rc: raise RuntimeError('Static preflight failed')
        files=list(plan.glob('*/manifest.json'))
        if len(files)!=1: raise RuntimeError('Expected one new static plan')
        blocker=guided_plan_blocker(read_json(files[0]))
        if blocker: raise RuntimeError('Static preflight blocked: '+blocker)
        print('Existing backup, original reference and migration preparation preserved; static preflight passed.')
        if a.inspect_only: return 0
        print('Authorize 40 minutes historical resume + 20 minutes campaign resume, only after first-session checks.')
        if input('Type JA to authorize both physical sessions: ').strip()!='JA':
            print('Cancelled without inference.'); return 0
        live=[*common,'--output',str(out),'--retry-instrumentation',a.retry_run+':1']
        before=run_ids(out); unit_check()
        rc=run_cli(['resume','--resume-run',a.historical_run,'--minutes','40',*live],root/('session-1-'+stamp+'.log'))
        unit_check()
        if rc: raise RuntimeError('First session blocked or interrupted; second session not started')
        first=validate_session(out,before,a.historical_run)
        (root/('acceptance-first-'+stamp+'.json')).write_text(json.dumps(first,indent=2)+'\n')
        verify_prepared(root,source)
        before=run_ids(out)
        rc=run_cli(['resume','--resume-campaign',first['campaign_id'],'--minutes','20',*live],root/('session-2-'+stamp+'.log'))
        unit_check()
        if rc: raise RuntimeError('Second session blocked or interrupted')
        second=validate_session(out,before,first['session_id'],first['campaign_id'])
        verify_prepared(root,source)
        result={'automated_checks':'passed','scientific_acceptance':'pending inspection',
                'original_records_unchanged':True,'first_session':first,'resume_session':second}
        dest=root/('acceptance-summary-'+stamp+'.json')
        dest.write_text(json.dumps(result,indent=2)+'\n')
        print('Acceptance outputs: '+str(dest))
        print('Existing memory calibration: '+str(root/'memory-calibration-v017.jsonl'))
        return 0
    except (OSError,ValueError,RuntimeError,subprocess.SubprocessError,__import__('sqlite3').Error) as exc:
        print('STOP: '+str(exc),file=sys.stderr)
        print('Evidence preserved in '+str(root),file=sys.stderr)
        return 2
    except KeyboardInterrupt:
        print('Cancelled; inspect watchdog cleanup before running again.',file=sys.stderr)
        return 130

if __name__=='__main__': sys.exit(main())
