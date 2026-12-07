"""Regression fixtures derived from the reported incomplete-final pattern.

Durations in the fixtures are synthetic, not imported historical benchmark data.
"""
import json
import pathlib
import tempfile
import time
import unittest
from types import SimpleNamespace
from unittest.mock import patch, Mock

import autotune
import scheduling as s

GUARD={'state':'stopped','supervisor_valid':True,'cleanup_confirmed':True,'watchdog_returncode':0}
EVIDENCE={k:True for k in ('context_verified','gpu_placement_verified','kv_precision_log_evidence','kv_placement_verified')}
C={'gpu_layers':0,'speculative':'none','lazy_mode':'on','threads':14}
C2=dict(C,threads=7)
def measurement(n,gen=16.,prefill=160.):
    return {'gen':gen,'prefill':prefill,'ttft':n/prefill,'wall':n/prefill+64/gen,
            'total_prompt_tokens':n,'prompt_tokens':n,'cached_tokens':0,
            'generated_tokens':64,'stream_token_count':64,'token_ids_sha256':'c'*64}
def trial(i,c=C,phase='reference',nquality=0,long=True):
    d={'config':dict(c),'screen':[measurement(512),measurement(512)],'long':[measurement(2048),measurement(8192)] if long else [measurement(2048)],
       'metrics':measurement(512),'guard':dict(GUARD),'evidence':dict(EVIDENCE),'spread':{'gen':[16,16],'prefill':[160,160]},
       'stage_durations':{'initialization':5.,'warmup':2.,'screen_512_1':7.2,'screen_512_2':7.2,
                          'verification':1.5,'cleanup':2.},
       'quality':[{'name':name,'status':'pass' if j<nquality else 'not_run',
                    **({'elapsed_seconds':14.} if j<nquality else {'reason':'Synthetic deadline'})}
                   for j,name in enumerate(s.QUALITY_NAMES)] if phase=='final' else []}
    if phase=='final':
        d['stage_durations'].update(cold_2048=17.,cold_8192=60.,quality=14.*nquality)
        d['final_metrics']=autotune.final_metrics(d)
    return {'id':i,'status':'ok','phase':phase,'key':autotune.key(c),'config':dict(c),'data':d}

class ValidationSchedulingTests(unittest.TestCase):
    def test_incomplete_149_second_final_is_never_qualified(self):
        rows=[trial(66,phase='final',nquality=6),trial(67,C2,phase='final',nquality=6),
              trial(68,dict(C,threads=28),phase='final',nquality=6),
              trial(69,dict(C,threads=8),phase='final',nquality=3),
              trial(70,dict(C,threads=6),phase='final',nquality=7,long=False)]
        diagnostics=autotune.final_diagnostics(rows,autotune.key(C))
        self.assertEqual(sum(r['qualified'] for r in diagnostics),0)
        self.assertEqual(sum(r['status']=='incomplete' for r in diagnostics),5)
        self.assertEqual(sum(q['status']=='pass' for r in rows for q in r['data']['quality']),28)
        self.assertEqual(sum(q['status']=='not_run' for r in rows for q in r['data']['quality']),7)
        self.assertFalse(s.decision(C,[trial(1)],149.)['allocated_seconds'])
        plan=s.decision(C,[trial(1),rows[0]],1111.)
        self.assertEqual(plan['status'],'admitted')
        self.assertGreater(plan['allocated_seconds'],149.)
        self.assertIn('tool_use',plan['estimate']['unknown_quality_stages'])
        self.assertTrue(s.retryable(rows[0]))
        self.assertTrue(s.retryable(rows[-1]))

    def test_measured_stages_reduce_cold_start_uncertainty(self):
        reference=trial(1); final=trial(2,phase='final',nquality=7)
        prior=s.estimate_validation(C,[reference])
        updated=s.estimate_validation(C,[reference,final])
        self.assertEqual(len(prior['unknown_quality_stages']),7)
        self.assertEqual(updated['unknown_quality_stages'],[])
        self.assertLess(updated['required_seconds'],prior['required_seconds'])
        # Exact screening on a second same-class candidate must not hide
        # measured quality durations from the reference.
        candidate=trial(3,C2)
        transfer=s.estimate_validation(C2,[reference,final,candidate])
        self.assertFalse(transfer['unknown_quality_stages'])
        other=s.estimate_validation(dict(C,gpu_layers=3),[reference,final])
        self.assertEqual(len(other['unknown_quality_stages']),7)

    def test_budget_and_independent_retry_preserve_prior(self):
        first=trial(66,phase='final',nquality=6)
        retry=trial(71,phase='final',nquality=7)
        candidate=trial(72,C2,phase='final',nquality=7)
        diag=autotune.final_diagnostics([first,retry,candidate],autotune.key(C))
        self.assertFalse(diag[0]['qualified'])
        self.assertTrue(diag[1]['qualified'])
        self.assertTrue(diag[2]['qualified'])
        self.assertEqual(first['data']['quality'][-1]['status'],'not_run')
        with patch.object(s,'estimate_validation',return_value={'required_seconds':300}):
            self.assertEqual(s.decision(C,[],600.,350.)['status'],'not_run')
            plan=s.decision(C,[],600.,200.)
            self.assertEqual(plan['status'],'admitted')
            self.assertLessEqual(plan['allocated_seconds'],398.)
        self.assertEqual(s.remaining(1000,2000,55,lambda:300,lambda:1900),45.)
        first['data']['quality'][0]['status']='fail'
        self.assertFalse(s.retryable(first))

    def test_malformed_final_evidence_never_qualifies(self):
        import copy
        reference=trial(1,phase='final',nquality=7)
        self.assertTrue(autotune.final_validation_pass(reference,reference))
        changes=[
            lambda d:d.update(spread={}),
            lambda d:d['quality'].__setitem__(1,dict(d['quality'][0])),
            lambda d:d['long'][1].update(prompt_tokens=2048),
            lambda d:d['long'][0].update(cached_tokens=1),
            lambda d:d['final_metrics'].update(gen=999),
            lambda d:d['metrics'].update(gen=999),
            lambda d:d['screen'][0].update(stream_token_count=63),
        ]
        for change in changes:
            bad=copy.deepcopy(reference); change(bad['data'])
            self.assertFalse(autotune.final_validation_pass(bad,reference))
        self.assertFalse(autotune.final_validation_pass(dict(reference,status='timeout'),reference))

    def test_execute_final_never_launches_an_incomplete_budget(self):
        r=Mock(); r.resume_observations=[]; r.end=time.monotonic()+200; r.wall=time.time()+200; r.manifest={'baseline':C}
        current=[trial(1)]; manifest={}
        with tempfile.TemporaryDirectory() as root:
            self.assertIsNone(autotune.execute_final(r,C,current,manifest,pathlib.Path(root),'reference'))
            r.execute.assert_not_called()
            decision=json.loads((pathlib.Path(root)/'scheduling.jsonl').read_text())
            self.assertEqual(decision['status'],'not_run')
            self.assertGreater(decision['estimate']['required_seconds'],decision['remaining_seconds'])

    def test_execute_final_uses_remaining_allowance_not_old_cap(self):
        r=Mock(); r.resume_observations=[]; r.end=time.monotonic()+1200; r.wall=time.time()+1200; r.manifest={'baseline':C}
        r.execute.return_value=trial(71,phase='final',nquality=7)
        current=[trial(1),trial(66,phase='final',nquality=6)]; manifest={}
        with tempfile.TemporaryDirectory() as root:
            out=autotune.execute_final(r,C,current,manifest,pathlib.Path(root),'retry')
            self.assertEqual(out['id'],71)
            self.assertGreater(r.execute.call_args.args[3],149)
            self.assertEqual(len(current),3)
            self.assertEqual(len((pathlib.Path(root)/'scheduling.jsonl').read_text().splitlines()),2)

if __name__=='__main__': unittest.main()
