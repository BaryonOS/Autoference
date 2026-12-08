"""Synthetic regression coverage for the pre-benchmark audit corrections."""
import argparse
import json
import pathlib
import random
import sys
import tempfile
import time
import unittest
from types import SimpleNamespace
from unittest import mock

import autotune
from adapter import GuardClient, guard_measurement_valid
from catalog import (baseline, estimate_candidate, global_gpu_bound, key, norm,
                     numeric_bounds, numeric_contains, refine_numeric, space, vram_budget)
from gguf import model_info, memory_estimate
from hardware import G, M
from optimizer import ModelSearch
from test_autotuner import fixture_gguf
from test_v011 import H, T, MODEL, EST, GPU

P=pathlib.Path
REV='c0bdc415ba4e845d6d26dc952148a2be50bd4201'

def setup_space():
    s=space(H,T,MODEL,EST,50*G,GPU,524288)
    return s,norm(baseline(s,T),T)

class AuditTests(unittest.TestCase):
    def test_external_history_is_opt_in(self):
        with mock.patch.object(sys,'argv',['autotune.py','adaptive']):
            self.assertIsNone(autotune.parse().legacy_root)
        with mock.patch.object(sys,'argv',['autotune.py','adaptive','--legacy-root','/fixture/old']):
            self.assertEqual(autotune.parse().legacy_root,P('/fixture/old'))
        s,b=setup_space()
        with mock.patch.object(autotune,'import_hypotheses',return_value=([],[])) as importer:
            self.assertEqual(autotune.load_legacy_hypotheses(None,0,s,b,T),([],[]))
            importer.assert_not_called()
            autotune.load_legacy_hypotheses(P('/fixture/old'),0,s,b,T)
            importer.assert_called_once()
        self.assertNotEqual(autotune.PROTOCOL,'native-sse-cold512-gen64-v2-strict-token-count')

    def test_vram_physical_reserves_and_global_tensors(self):
        self.assertEqual(vram_budget(GPU),8*G-128*M-2*G)
        self.assertGreater(vram_budget(GPU),int(8*G*.55))
        self.assertEqual(vram_budget({'vram_total':24*G,'vram_used':2*G}),22*G-__import__('math').ceil(.15*24*G))
        self.assertEqual(vram_budget({'vram_total':8*G,'vram_used':7*G}),0)
        self.assertEqual(vram_budget({'vram_total':8*G}),0)
        m=dict(MODEL,output_bytes_bound=4*G,global_tensor_bytes={'token_embd.weight':G,'output.weight':2*G,'unknown.weight':G})
        e=dict(EST,reviewed_runtime_revision=REV)
        self.assertEqual(global_gpu_bound(m,e,{}),3*G)
        self.assertEqual(global_gpu_bound(m,EST,{}),4*G)
        self.assertEqual(global_gpu_bound(m,e,{'speculative':'draft-mtp'}),4*G)
        tied=dict(m,global_tensor_bytes={'token_embd.weight':G,'unknown.weight':3*G})
        self.assertEqual(global_gpu_bound(tied,e,{}),4*G)
        s,b=setup_space()
        c=dict(b,gpu_layers=3,cpu_moe=True,kv_offload=False)
        alloc,reason=estimate_candidate(c,MODEL,EST,524288,50*G,GPU)
        self.assertIsNone(reason)
        self.assertLessEqual(alloc['vram_bytes'],alloc['vram_budget_bytes'])
        self.assertIn('VRAM estimate',estimate_candidate(dict(c,cpu_moe=False),MODEL,EST,524288,50*G,GPU)[1])
        self.assertIn('RAM peak',estimate_candidate(c,MODEL,EST,524288,5*G,GPU)[1])
        both=estimate_candidate(dict(c,cpu_moe=False),MODEL,EST,524288,5*G,GPU)[1]
        self.assertIn('VRAM estimate',both); self.assertIn('RAM peak estimate',both)

    def test_reviewed_mtp_and_unknown_build_reserves(self):
        with tempfile.TemporaryDirectory() as d:
            p=P(d)/'fixture.gguf'; fixture_gguf(p)
            m=model_info(p,time.monotonic()+5)
            m['meta']['qwen35moe.nextn_predict_layers']=1
            m['nextn_tensors']=['blk.3.nextn.eh_proj.weight']
            known=memory_estimate(m,524288,'q8_0','version ('+REV[:12]+')')
            unknown=memory_estimate(m,524288,'q8_0','version (1234567)')
            self.assertTrue(known['mtp_tail_only'])
            self.assertFalse(unknown['mtp_tail_only'])
            self.assertIsNone(memory_estimate(m,524288,'q8_0',REV[:7]+'deadbeef')['reviewed_runtime_revision'])
        s,b=setup_space(); c=norm(dict(b,speculative='draft-mtp',draft_max=3,draft_ubatch=64),T)
        f16={i:G for i in range(4)}
        unknown=dict(EST,f16_kv_layer_bytes=f16,recurrent_allow=0)
        known=dict(unknown,reviewed_runtime_revision=REV,mtp_tail_only=True)
        a,r=estimate_candidate(c,MODEL,unknown,524288,50*G,None)
        self.assertIsNone(r); self.assertEqual(a['draft_kv_bytes_bound'],4*G)
        b,r=estimate_candidate(c,MODEL,known,524288,50*G,None)
        self.assertIsNone(r); self.assertEqual(b['draft_kv_bytes_bound'],G)
        self.assertEqual(b['draft_weight_bytes_bound'],0)
        self.assertLess(b['host_bytes'],a['host_bytes'])
        self.assertGreater(b['draft_work_bytes'],0)

    def test_dynamic_numeric_refinement_and_stable_optuna_domains(self):
        s,b=setup_space(); before={k:set(v) for k,v in s.items()}; bounds=dict(numeric_bounds(s))
        self.assertTrue(numeric_contains(s,'gpu_layers',3))
        self.assertTrue(numeric_contains(s,'batch',1024))
        self.assertTrue(numeric_contains(s,'draft_max',6))
        self.assertFalse(numeric_contains(s,'batch',33))
        self.assertFalse(numeric_contains(s,'gpu_layers',True))
        self.assertFalse(numeric_contains(s,'gpu_layers',MODEL['layers']+2))
        obs=[{'config':dict(b,batch=256),'metrics':{'gen':10,'prefill':10}}]
        refine_numeric(s,obs,random.Random(42))
        for k in bounds:
            self.assertTrue(before[k].issubset(s[k]))
        self.assertIn(288,s['batch']); self.assertGreater(max(s['batch']),512)
        self.assertGreater(max(s['draft_max']),5)
        self.assertGreater(max(s['moe_cache']),256)
        self.assertEqual(bounds,numeric_bounds(s))
        m=ModelSearch(s,7)
        if m.optuna:
            self.assertEqual(len(m.proposals([],b,4)),4,m.error)
            refine_numeric(s,obs,random.Random(43))
            self.assertEqual(len(m.proposals([],b,4)),4,m.error)
            self.assertEqual(m.backend,'optuna_multivariate_tpe')

    def test_named_references_and_bounded_allocation_plan(self):
        s,b=setup_space()
        a=SimpleNamespace(context=524288,reference_config=[])
        refs=autotune.reference_profiles(a,s,T,MODEL,EST,50*G,GPU)
        self.assertEqual([x['id'] for x in refs],['cpu_only','hybrid_gpu'])
        self.assertTrue(refs[0]['primary'])
        self.assertGreater(refs[1]['config']['gpu_layers'],0)
        self.assertIsNone(refs[1]['blocker'])
        with tempfile.TemporaryDirectory() as d:
            p=P(d)/'profile.json'; p.write_text(json.dumps(dict(b,batch=1024)))
            refs2=autotune.reference_profiles(SimpleNamespace(context=524288,reference_config=[p,p]),s,T,MODEL,EST,50*G,GPU)
            self.assertEqual([x['id'] for x in refs2],['user_1','user_2','cpu_only','hybrid_gpu'])
            self.assertEqual(refs2[0]['key'],refs2[1]['key'])
            self.assertEqual(refs2[0]['config']['batch'],1024)
        args=(s,T,refs,MODEL,EST,524288,50*G,GPU,7)
        plan=autotune.plan_allocations(*args,time.monotonic()+10,limit=500)
        other=autotune.plan_allocations(*args,time.monotonic()+10,limit=500)
        self.assertEqual(plan,other)
        self.assertEqual(plan['evaluated'],plan['blocked']+plan['admissible'])
        self.assertGreater(plan['blocked'],0)
        self.assertGreater(plan['admissible'],0)
        self.assertEqual(sum(plan['blocked_by_reason'].values()),plan['blocked'])
        self.assertEqual(len({key(r['config']) for r in plan['candidates']}),plan['evaluated'])
        self.assertTrue(all(r['reason'] for r in plan['candidates'] if not r['admissible']))
        self.assertTrue(any('bytes' in r['reason'] for r in plan['candidates'] if r['reason']))

    def test_guard_invalid_terminal_records_and_heartbeat(self):
        with tempfile.TemporaryDirectory() as d:
            root=P(d)
            for i,(state,rc,valid) in enumerate([('stopped',0,True),('timeout',0,False),('error',0,False),('stopped',1,False),('running',0,False),('exited',0,False)]):
                guard=GuardClient(root/str(i),['/bin/true'],[0],G,time.monotonic()+60,time.time()+60)
                guard.proc=mock.Mock(); guard.proc.poll.return_value=rc
                with mock.patch.object(guard,'state',return_value={'state':state,'unit':guard.cfg['unit'],'updated':time.time(),'cleanup_confirmed':True}),mock.patch('adapter.stop_unit',return_value=True):
                    result=guard.close()
                self.assertEqual(guard_measurement_valid(result),valid)
            guard=GuardClient(root/'heartbeat',['/bin/true'],[0],G,time.monotonic()+60,time.time()+60)
            guard.proc=mock.Mock(); guard.proc.poll.return_value=None; guard.ready=True
            with mock.patch.object(guard,'state',return_value={}):
                with self.assertRaises(RuntimeError): guard.assert_running()
            self.assertIsNotNone(guard.fault)
            guard.proc.poll.return_value=0
            with mock.patch.object(guard,'state',return_value={'state':'stopped','unit':guard.cfg['unit'],'updated':time.time(),'cleanup_confirmed':True}),mock.patch('adapter.stop_unit',return_value=True):
                result=guard.close()
            self.assertFalse(result['supervisor_valid'])
            self.assertFalse(guard_measurement_valid(result))

    def test_normal_watchdog_timeout_is_not_a_valid_measurement(self):
        with tempfile.TemporaryDirectory() as d:
            guard=GuardClient(P(d)/'timeout',['/bin/true'],[0],G,time.monotonic()+60,time.time()+60)
            guard.proc=mock.Mock(); guard.proc.poll.return_value=0; guard.proc.returncode=0; guard.ready=True
            with mock.patch.object(guard,'state',return_value={'state':'timeout','unit':guard.cfg['unit'],'updated':time.time(),'cleanup_confirmed':True}),mock.patch('adapter.stop_unit') as cleanup:
                with self.assertRaises(RuntimeError): guard.assert_running()
                self.assertIsNone(guard.fault)
                result=guard.close()
                cleanup.assert_not_called()
            self.assertTrue(result['supervisor_valid'])
            self.assertEqual(result['state'],'timeout')
            self.assertFalse(guard_measurement_valid(result))

    def test_reference_report_separates_validated_and_unmeasured(self):
        s,b=setup_space()
        profiles=autotune.reference_profiles(SimpleNamespace(context=524288,reference_config=[]),s,T,MODEL,EST,50*G,GPU)
        hybrid=profiles[1]['config']
        profiles.append({'id':'unmeasured','kind':'user_approved','primary':False,'config':dict(b,batch=1024),'key':key(dict(b,batch=1024)),'blocker':'budget'})
        def record(i,c,phase,rate):
            def row(n): return {'gen':rate,'prefill':rate*2,'ttft':.1,'wall':1.,'total_prompt_tokens':n,
                'prompt_tokens':n,'cached_tokens':0,'generated_tokens':64,'stream_token_count':64,'token_ids_sha256':'c'*64}
            data={'config':c,'metrics':row(512),'screen':[row(512),row(512)],'long':[row(2048),row(8192)],
                  'final_metrics':row(8192),'quality':[{'name':name,'status':'pass'} for name in autotune.sched.QUALITY_NAMES],
                  'evidence':{'context_verified':True,'gpu_placement_verified':True,'kv_precision_log_evidence':True,'kv_placement_verified':True},
                  'guard':{'state':'stopped','supervisor_valid':True,'cleanup_confirmed':True,'watchdog_returncode':0},
                  'spread':{'gen':[rate,rate],'prefill':[rate*2,rate*2]},'replay_command':'fixture','elapsed':1.}
            return {'id':i,'key':key(c),'config':c,'phase':phase,'category':'reference','status':'ok','data':data}
        rows=[record(1,b,'reference',10.),record(2,hybrid,'reference',20.),record(3,b,'final',10.),record(4,hybrid,'final',20.)]
        manifest={'model':{'path':'fixture.gguf'},'context':524288,'server':'fixture-server','references':profiles}
        with tempfile.TemporaryDirectory() as d:
            db=mock.Mock(); db.rows.return_value=rows
            report=autotune.log_report(P(d),db,'run',manifest,'completed',None,time.monotonic(),key(b))
        refs=report['references']
        self.assertEqual(refs['cpu_only']['status'],'final_validated')
        self.assertEqual(refs['hybrid_gpu']['status'],'final_validated')
        self.assertAlmostEqual(refs['cpu_only']['relative_final']['gen']['generation_percent'],100)
        self.assertAlmostEqual(refs['hybrid_gpu']['relative_final']['gen']['generation_percent'],0)
        self.assertEqual(refs['unmeasured']['status'],'not_measured')
        self.assertEqual(refs['unmeasured']['relative_final'],{})

    def test_runner_commits_unsafe_when_supervisor_fails(self):
        s,b=setup_space()
        evidence={'kv_precision_log_evidence':True,'gpu_placement_verified':True,'runtime_mismatches':[],
                  'cpu_kv_buffer_logged':True,'gpu_kv_buffer_logged':False}
        sample={'gen':10.,'prefill':20.,'ttft':.1,'wall':1.}
        for close_raises in (False,True):
            with tempfile.TemporaryDirectory() as d:
                p=P(d); log=p/'server.log'; log.write_text('fixture')
                db=mock.Mock(); db.start.return_value=1
                r=autotune.Runner(SimpleNamespace(context=524288,extra_reserve_gib=0),p,db,'run','sig',{},'fake',H,MODEL,T,None,EST,time.monotonic()+600,time.time()+600)
                guard=mock.Mock(); guard.cfg={'log_file':str(log),'unit':'owned-fixture.service'}
                if close_raises: guard.close.side_effect=RuntimeError('fixture supervisor communication failure')
                else: guard.close.return_value={'state':'error','supervisor_valid':False,'cleanup_confirmed':True,'reason':'fixture telemetry failure'}
                server=mock.Mock(); server.wait.return_value={'context_verified':True}; server.completion.return_value=sample
                snap={'mem_total':64*G,'mem_available':50*G,'gpus':[]}
                with mock.patch('autotune.unchanged'),mock.patch('autotune.preflight',return_value=snap),mock.patch.object(r,'valid',return_value=({'host_bytes':G},None)),mock.patch('autotune.build_command',return_value=['fake']),mock.patch('autotune.GuardClient',return_value=guard),mock.patch('autotune.Server',return_value=server),mock.patch('autotune.log_evidence',return_value=dict(evidence)),mock.patch('guard.stop_unit',return_value=True):
                    result=r.execute(b,'screen','random',30)
                self.assertEqual(result['status'],'unsafe')
                self.assertTrue(r.stop_all)
                self.assertEqual(db.finish.call_args.args[1],'unsafe')
                self.assertFalse(autotune.history_rows([result]))
                self.assertFalse(autotune.history_rows([dict(result,status='ok')]))

if __name__=='__main__': unittest.main()
