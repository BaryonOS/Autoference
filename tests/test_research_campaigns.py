"""Local-only campaign migration, compatibility and reconstruction fixtures."""
import copy
import json
import random
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

from catalog import key
from database import Database, SCHEMA_VERSION
from optimizer import Surrogate
from research_campaign import (measurement_identity,legacy_measurement_identity,identity_consistent,
    valid_screen_observation,gpu_execution_identity,campaign_storage_signature)
from research_session import resume_rows


def manifest(signature,version='0.1.9',presentation='off'):
    return {'version':version,'signature':signature,'protocol':'native-sse-cold512-gen64-v6-evidence-log4-q8_0',
            'kv_cache':'q8_0','context':524288,'server_sha256':'a'*64,'server_version':'test engine',
            'model':{'sha256':'b'*64},'hardware':{'cpuinfo':'model name : Synthetic CPU\ncpu MHz : 1234\nflags : a b',
            'affinity':{'all':[0,1,2]},'cores':[[0],[1],[2]],'l3':[]},
            'platform_inventory':{'kernel':'fixture','os_release':'fixture','cmake_options':{}},
            'initial_telemetry':{'mem_total':64*1024**3,'gpus':[]},'safe_gpu':None,
            'runtime_evidence_logging':{'level':4},'presentation':{'mode':presentation,'refresh_seconds':None if presentation=='off' else .5}}


def sample(config=None):
    config={'gpu_layers':0} if config is None else config
    m={'gen':25.,'prefill':100.,'ttft':5.,'wall':8.}
    return {'config':config,'metrics':dict(m),'screen':[dict(m,prompt_tokens=512,
            total_prompt_tokens=512,cached_tokens=0,generated_tokens=64,stream_token_count=64,token_ids_sha256='c'*64)],
            'elapsed':12.,'evidence':dict.fromkeys(('context_verified','gpu_placement_verified',
            'kv_precision_log_evidence','kv_placement_verified'),True),
            'guard':{'state':'stopped','supervisor_valid':True,'cleanup_confirmed':True,'watchdog_returncode':0}}


class CampaignTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.path=Path(self.temp.name)/'research.sqlite3'

    def open(self):
        db=Database(self.path)
        self.addCleanup(db.close)
        return db

    def insert(self,db,rid,sig,status='ok',data=None):
        d=sample() if data is None else data
        i=db.start(rid,sig,'screen','random',key(d['config']),d['config'])
        if status!='running': db.finish(i,status,d)
        return i

    def test_measurement_identity_excludes_policy_and_volatile_clock(self):
        old=manifest('old','0.1.7')
        new=manifest('new',presentation='rich')
        new['hardware']['cpuinfo']='model name : Synthetic CPU\ncpu MHz : 4999\nflags : b a'
        new['research_identity']={'policy':'another','search_domain_signature':'unrelated'}
        self.assertEqual(measurement_identity(old),measurement_identity(new))
        for mutate in (lambda m:m.update(context=1048576),
                       lambda m:m['model'].update(sha256='d'*64),
                       lambda m:m.update(server_sha256='e'*64),
                       lambda m:m['platform_inventory'].update(kernel='different'),
                       lambda m:m['hardware'].update(affinity={'all':[0,1]}),
                       lambda m:m.update(kv_cache='f16',protocol=m['protocol'].replace('q8_0','f16'))):
            changed=copy.deepcopy(new); mutate(changed)
            self.assertNotEqual(measurement_identity(old),measurement_identity(changed))
        del new['initial_telemetry']
        self.assertIsNone(measurement_identity(new))

    def test_migrate_existing_database_without_rewriting_observations(self):
        # Build the actual pre-campaign schema; legacy data are fixture records only.
        with sqlite3.connect(self.path) as raw:
            raw.executescript('''CREATE TABLE runs(id TEXT PRIMARY KEY, signature TEXT, started REAL, ended REAL, status TEXT, metadata TEXT);
            CREATE TABLE experiments(id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT, signature TEXT, phase TEXT, category TEXT, config_key TEXT, config TEXT, started REAL, ended REAL, status TEXT, data TEXT);''')
            meta=manifest('legacy','0.1.7')
            raw.execute('INSERT INTO runs VALUES(?,?,?,?,?,?)',('old','legacy',1,2,'completed',json.dumps(meta)))
            d=sample(); values=('old','legacy','screen','random',key(d['config']),json.dumps(d['config']),1,2,'ok',json.dumps(d))
            raw.execute('INSERT INTO experiments(run_id,signature,phase,category,config_key,config,started,ended,status,data) VALUES(?,?,?,?,?,?,?,?,?,?)',values)
            raw.execute('INSERT INTO experiments(run_id,signature,phase,category,config_key,config,started,ended,status,data) VALUES(?,?,?,?,?,?,?,?,?,?)',(*values[:8],'unsafe',json.dumps({'reason':'synthetic veto'})))
            before=raw.execute('SELECT * FROM experiments ORDER BY id').fetchall()
        db=self.open(); db.integrity_check(); db.recover()
        self.assertEqual(db.db.execute('PRAGMA user_version').fetchone()[0],SCHEMA_VERSION)
        self.assertEqual([tuple(x) for x in db.db.execute('SELECT * FROM experiments ORDER BY id')],before)
        self.assertIsNone(db.campaign_for_run('old'))

    def test_recover_last_uncertain_native_receipt_without_erasing_samples(self):
        db=self.open()
        for rid in ('native','legacy','complete'):
            meta=manifest('full')
            if rid!='legacy':
                meta.update(session_id=rid,native_screen_version=1,campaign_source_kind='fresh')
            db.new_run(rid,'full',meta)
            self.insert(db,rid,'full')
            self.insert(db,rid,'full','pending_ok' if rid=='native' else 'ok')
        db.end_run('complete','completed')
        before=db.rows(rid='native')[1]['data']
        db.recover()
        db.recover()
        for rid in ('native','legacy','complete'):
            expected='abandoned' if rid=='native' else 'ok'
            self.assertEqual([x['status'] for x in db.rows(rid=rid)],['ok',expected])
        self.assertEqual(db.rows(rid='native')[1]['data'],before)

    def test_recover_after_legacy_parent_close(self):
        db=self.open()
        meta=manifest('full')
        meta.update(session_id='s1',native_screen_version=1,campaign_source_kind='fresh')
        db.new_run('s1','full',meta)
        self.insert(db,'s1','full','provisional')
        self.insert(db,'s1','full','pending_ok')
        db.end_run('s1','abandoned')
        original=db.rows(rid='s1')
        db.recover()
        for old,row in zip(original,db.rows(rid='s1'),strict=True):
            self.assertEqual(row['status'],'abandoned')
            self.assertEqual(row['data'],old['data'])
            self.assertEqual(row['recovery_reason'],'interrupted_session')

    def test_native_recovery_keeps_terminal_results_and_closes_missing_end_time(self):
        db=self.open()
        for rid in ('ok','negative','unfinished'):
            meta=manifest('full')
            meta.update(session_id=rid,native_screen_version=1,campaign_source_kind='fresh')
            db.new_run(rid,'full',meta)
            item=self.insert(db,rid,'full','negative' if rid=='negative' else 'ok')
            if rid=='unfinished':
                db.db.execute('UPDATE experiments SET ended=NULL WHERE id=?',(item,))
        db.recover()
        for rid in ('ok','negative','unfinished'):
            row=db.rows(rid=rid)[0]
            self.assertEqual(row['status'],'abandoned' if rid=='unfinished' else rid)
            self.assertIsNotNone(row['ended'])

    def test_recover_preserves_provisional_receipt_bytes(self):
        db=self.open()
        meta=manifest('full')
        meta.update(session_id='s1',native_screen_version=1,campaign_source_kind='fresh')
        db.new_run('s1','full',meta)
        self.insert(db,'s1','full','abandoned')
        item=self.insert(db,'s1','full','running')
        raw=json.dumps(dict(sample(),quality=[{'name':'logic','status':'fail'}]))
        db.db.execute("UPDATE experiments SET data=? WHERE id=?",(raw,item))
        db.db.commit()
        db.recover()
        row=db.db.execute("SELECT status,ended,data FROM experiments WHERE id=?",(item,)).fetchone()
        self.assertEqual(row['status'],'abandoned')
        self.assertIsNotNone(row['ended'])
        self.assertEqual(row['data'],raw)
        reopened=self.open()
        reopened.recover()
        old,recovered=reopened.rows(rid='s1')
        self.assertNotIn('recovery_reason',old)
        self.assertEqual(recovered['recovery_reason'],'interrupted_session')

    def test_campaign_transaction_and_interruption_recovery(self):
        db=Database(self.path)
        meta=manifest('full'); ident=measurement_identity(meta)['signature']
        db.new_run('s1','full',meta,'c1',ident)
        done=self.insert(db,'s1','full'); pending=self.insert(db,'s1','full','running')
        seq=db.checkpoint('s1','full',{'schema':'research-progress-v1','remaining_seconds':1200})
        self.assertEqual(seq,1)
        db.close()
        db=self.open(); db.integrity_check(); db.recover()
        self.assertEqual(db.campaign_for_run('s1'),'c1')
        self.assertEqual(db.runs('c1')[0]['status'],'abandoned')
        self.assertEqual(db.checkpoints('s1')[0]['data']['remaining_seconds'],1200)
        self.assertEqual({x['id']:x['status'] for x in db.rows(rid='s1')},{done:'ok',pending:'abandoned'})
        with self.assertRaises(RuntimeError): db.new_run('wrong','full',meta,'c1','different')
        self.assertEqual(len(db.runs()),1)
        with self.assertRaises(sqlite3.IntegrityError): db.new_run('s1','full',meta,'rollback',ident)
        self.assertIsNone(db.campaign('rollback'))
        db.new_run('s2','full',meta,'c1',ident,'resume_campaign')
        self.assertEqual(len(db.runs('c1')),2)

    def test_resume_legacy_observation_not_presentation_cost_or_qualification(self):
        db=self.open(); old=manifest('old','0.1.7'); new=manifest('new',presentation='rich')
        db.new_run('r1','old',old); observed=self.insert(db,'r1','old')
        rejected=self.insert(db,'r1','old','unsafe')
        bad=sample(); bad['screen'][0]['stream_token_count']=63
        self.insert(db,'r1','old',data=bad)
        bad=sample(); bad['metrics']['gen']=999
        self.insert(db,'r1','old',data=bad)
        db.end_run('r1','completed')
        rows,provenance=resume_rows(db,{'new':None},new,'r1')
        self.assertEqual([x['id'] for x in rows],[observed])
        self.assertFalse(rows[0]['resume_timing_eligible'])
        self.assertFalse(provenance[0]['timing_eligible'])
        self.assertNotIn('resume_timing_eligible',db.rows(rid='r1')[0])
        self.assertEqual(db.rows(status='unsafe')[0]['id'],rejected)
        self.assertFalse(rows[0]['data'].get('quality'))
        same=manifest('another')
        self.assertTrue(resume_rows(db,{},same,'r1')[0][0]['resume_timing_eligible'])
        with self.assertRaises(RuntimeError): resume_rows(db,{},new,'r1',configuration_allowed=lambda c:False)
        new['model']['sha256']='f'*64
        with self.assertRaises(RuntimeError): resume_rows(db,{},new,'r1')

    def test_explicit_campaign_scope_and_external_protocol_refusal(self):
        db=self.open(); new=manifest('new'); ident=measurement_identity(new)['signature']
        for rid,cid in [('s1','c1'),('s2','c2')]:
            db.new_run(rid,'new',new,cid,ident)
            self.insert(db,rid,'new'); db.end_run(rid,'completed')
        external=manifest('external','0.1.4')
        db.new_run('predecessor','external',external)
        self.insert(db,'predecessor','external'); db.end_run('predecessor','completed')
        rows,provenance=resume_rows(db,{'new':None},new,campaign_id='c1')
        self.assertEqual([x['run_id'] for x in rows],['s1'])
        self.assertEqual([x['run_id'] for x in provenance],['s1'])
        self.assertEqual(len(resume_rows(db,{'new':None},new)[0]),2)
        with self.assertRaises(RuntimeError): resume_rows(db,{'new':None},new,campaign_id='missing')
        with self.assertRaises(RuntimeError): resume_rows(db,{'external':None},new,'predecessor')

    def test_inherited_evidence_survives_successive_resume_with_exact_scope(self):
        db=self.open(); old=manifest('old','0.1.7')
        db.new_run('original','old',old)
        inherited=self.insert(db,'original','old')
        unrelated=self.insert(db,'original','old')
        db.end_run('original','completed')
        new=manifest('new'); ident=measurement_identity(new)['signature']
        new['resume_sources']=[{'run_id':'original','signature':'old','experiment_ids':[inherited]}]
        db.new_run('first','new',new,'campaign',ident,'compatible_warm_start')
        first=self.insert(db,'first','new'); db.end_run('first','completed')
        rows,provenance=resume_rows(db,{'new':None},new,campaign_id='campaign')
        self.assertEqual({x['id'] for x in rows},{inherited,first})
        self.assertNotIn(unrelated,{x['id'] for x in rows})
        resumed=dict(new,resume_sources=provenance)
        db.new_run('second','new',resumed,'campaign',ident,'resume_campaign')
        second=self.insert(db,'second','new'); db.end_run('second','completed')
        rows,provenance=resume_rows(db,{'new':None},new,campaign_id='campaign')
        self.assertEqual({x['id'] for x in rows},{inherited,first,second})
        self.assertEqual(len(rows),3)
        rows,_=resume_rows(db,{'new':None},new,'second')
        self.assertEqual({x['id'] for x in rows},{inherited,first,second})

    def test_abrupt_process_exit_preserves_committed_checkpoint(self):
        # os._exit intentionally skips Python/SQLite close in the child.
        code="""import os,sys
from database import Database
d=Database(sys.argv[1])
d.new_run('crash','full',{},'campaign','identity')
i=d.start('crash','full','screen','random','c',{})
d.finish(i,'ok',{'fixture':True})
d.start('crash','full','screen','random','other',{})
d.checkpoint('crash','full',{'sequence_fixture':1})
os._exit(0)
"""
        subprocess.run([sys.executable,'-c',code,str(self.path)],check=True,timeout=10)
        db=self.open(); db.integrity_check(); db.recover()
        self.assertEqual(db.run('crash')['status'],'abandoned')
        self.assertEqual([x['status'] for x in db.rows(rid='crash')],['ok','abandoned'])
        self.assertEqual(db.checkpoints('crash')[0]['data'],{'sequence_fixture':1})
        self.assertEqual(db.campaign_for_run('crash'),'campaign')

    def test_cpu_and_mtp_resume_across_gpu_admission_change(self):
        db=self.open(); old=manifest('old','0.1.7')
        card={'pci':'0000:01:00.0','vendor':'0x1002','device':'0x731f','driver':'amdgpu',
              'vram_total':8*1024**3,'engine_device':'Vulkan1','device_local_verified':True,
              'link_width':'16','link_speed':'16 GT/s'}
        old['initial_telemetry']['gpus']=[card]; old['safe_gpu']=card
        old['measurement_identity']=legacy_measurement_identity(old)
        new=copy.deepcopy(old); new.update(signature='new',version='0.1.9',safe_gpu=None)
        new.pop('measurement_identity')
        new['initial_telemetry']['gpus'][0]['link_speed']='2.5 GT/s'
        new['discovered_gpu']=dict(card,link_speed='2.5 GT/s')
        self.assertEqual(identity_consistent(old),measurement_identity(new))
        db.new_run('old','old',old,'legacy',old['measurement_identity']['signature'])
        cpu=self.insert(db,'old','old',data=sample({'gpu_layers':0,'kv_offload':False}))
        hybrid=sample({'gpu_layers':1,'kv_offload':True})
        hybrid['preflight']={'gpus':[card]}
        gpu=self.insert(db,'old','old',data=hybrid)
        mtp=sample({'gpu_layers':0,'kv_offload':False,'speculative':'draft-mtp'})
        mtp['evidence']['mtp_acceptance_verified']=True
        cpu_mtp=self.insert(db,'old','old',data=mtp)
        mtp['evidence']['mtp_acceptance_verified']=False
        self.insert(db,'old','old',data=mtp)
        gm=sample({'gpu_layers':1,'kv_offload':True,'speculative':'draft-mtp'})
        gm['preflight']={'gpus':[card]}
        gm['evidence']['mtp_acceptance_verified']=True
        gpu_mtp=self.insert(db,'old','old',data=gm)
        db.end_run('old','completed')
        rows,provenance=resume_rows(db,{},new,campaign_id='legacy')
        self.assertEqual({x['id'] for x in rows},{cpu,cpu_mtp})
        self.assertEqual(campaign_storage_signature(db,'legacy',new),old['measurement_identity']['signature'])
        # Same proven device and link: eligible evidence, even while admission is closed.
        new['discovered_gpu']=dict(card)
        rows,_=resume_rows(db,{},new,campaign_id='legacy')
        self.assertEqual({x['id'] for x in rows},{cpu,gpu,cpu_mtp,gpu_mtp})
        self.assertTrue(all(x['resume_timing_eligible'] for x in rows))
        # No proven runtime mapping: keep only CPU observations, never hybrid.
        new['discovered_gpu']=None
        rows,_=resume_rows(db,{},new,campaign_id='legacy')
        self.assertEqual({x['id'] for x in rows},{cpu,cpu_mtp})
        new['discovered_gpu']=dict(card,engine_device='Vulkan2')
        rows,_=resume_rows(db,{},new,campaign_id='legacy')
        self.assertEqual({x['id'] for x in rows},{cpu,cpu_mtp})
        # A stable hardware identity change cannot be bypassed.
        new['initial_telemetry']['gpus'][0]['device']='changed'
        with self.assertRaises(RuntimeError): resume_rows(db,{},new,campaign_id='legacy')

    def test_projection_is_separate_from_original_evidence(self):
        db=self.open(); m=manifest('same')
        db.new_run('old','same',m); i=self.insert(db,'old','same',data=sample({'gpu_layers':0,'kv_offload':False}))
        db.end_run('old','completed')
        before=db.rows(rid='old')
        def project(config):
            return dict(config,cpu_moe=False),{'schema':'inactive-gpu-fields-v1','changes':[{'parameter':'cpu_moe'}]}
        rows,provenance=resume_rows(db,{'same':None},m,'old',configuration_projection=project)
        self.assertTrue(valid_screen_observation(rows[0]))
        self.assertEqual(rows[0]['learning_config']['cpu_moe'],False)
        self.assertNotIn('cpu_moe',rows[0]['config'])
        self.assertEqual(provenance[0]['configuration_projections'][0]['experiment_id'],i)
        self.assertEqual(db.rows(rid='old'),before)

    def test_performance_without_timing_informs_surrogate(self):
        space={'batch':[32,64]}
        rows=[{'config':{'batch':32},'key':'a','metrics':{'gen':10,'prefill':20},'duration':10},
              {'config':{'batch':64},'key':'b','metrics':{'gen':30,'prefill':60},'duration':None}]
        model=Surrogate(space,rows)
        self.assertEqual(len(model.rows),2)
        self.assertGreater(model.predict({'batch':64})[0],model.predict({'batch':32})[0])
        self.assertAlmostEqual(model.predict({'batch':64})[2],10)


if __name__=='__main__':
    unittest.main()
