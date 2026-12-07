"""Presentation-only regression tests; never load model weights or execute a GPU."""
import io
import json
import pathlib
import tempfile
import threading
import time
import unittest
from unittest import mock

import dashboard as ui
import autotune
from adapter import Server
from gguf import model_info
from test_autotuner import fixture_gguf, FakeGuard

class Terminal(io.StringIO):
    def isatty(self): return True

class DashboardTests(unittest.TestCase):
    def make(self):
        return ui.Dashboard('text',10.,110.,io.StringIO())

    def test_only_committed_valid_observations_can_rank(self):
        d=self.make()
        def result(i,status,gen=10,primary=False,valid=True):
            d.publish('result',{'id':i,'status':status,'metrics':{'gen':gen,'prefill':20.,'ttft':.2},
                                'primary':primary,'guard_valid':valid,'guard':{}})
        result(1,'unsafe',1000,True)
        result(2,'ok',2000,True,False)
        self.assertIsNone(d.state['reference']); self.assertFalse(d.state['best'])
        result(3,'ok',10,True)
        result(4,'ok',12)
        result(5,'timeout',9000)
        result(6,'skipped')
        self.assertEqual(d.state['completed'],6)
        self.assertEqual(d.state['counts'],{'unsafe':1,'ok':2,'ok_unverified':1,'timeout':1,'skipped':1})
        self.assertEqual(d.state['reference']['id'],3)
        self.assertEqual(d.state['best']['gen']['id'],4)
        self.assertAlmostEqual(ui.relative(d.state['best']['gen']['metrics'],d.state['reference']['metrics'])['gen'],20.)
        self.assertFalse(d.state['validated'])
        d.publish('experiment',{'id':7,'phase':'final','category':'final_validation','config':{}})
        self.assertTrue(d.state['experiment_active']); self.assertFalse(d.state.get('request'))

    def test_actual_log_counts_and_task_identity(self):
        prefix='0.00.012.000 I slot update_slots: id  0 | task 17 | '
        new=prefix+'new prompt, n_ctx_slot = 524288, n_keep = 0, task.n_tokens = 8192\n'
        line=prefix+'prompt processing, n_tokens =   2048, progress = 0.25, t =  4.00 s / 512.00 tokens per second\n'
        other=line.replace('task 17','task 18').replace('2048','4096')
        self.assertEqual(ui.prefill_from_log(new+line+other,8192),{'processed':2048,'prefill_tps':512.})
        self.assertIsNone(ui.prefill_from_log(line,8192))
        self.assertIsNone(ui.prefill_from_log(new+line+new,8192))
        self.assertIsNone(ui.prefill_from_log(new+line,4096))
        self.assertIsNone(ui.prefill_from_log(new+line.replace('2048','9000'),8192))

    def test_unknown_progress_and_small_terminal(self):
        d=self.make()
        d.publish('phase',{'name':'reference','status':'running','detail':'Loading'})
        d.publish('request',{'state':'prefill','prompt_total':512,'generation_target':64,'generated':0})
        lines=ui.render_lines(d.state,{},25.,1000.)
        output='\n'.join(lines)
        self.assertIn('budget left 00:01:25',output)
        self.assertIn('processed count not yet observed',output)
        self.assertIn('no successful committed measurements',output)
        self.assertIn('not a safety verdict',output)
        self.assertEqual(ui.bar(1,None),'indeterminate')
        self.assertEqual(ui.bar(65,64),'indeterminate')
        self.assertIn('=',''.join(lines))
        for width,height in ((44,12),(80,24),(120,60)):
            frame=ui.fit_lines(lines,width,height,25.)
            self.assertLessEqual(len(frame),height-2)
            self.assertTrue(all(len(line)<=width-4 for line in frame))
            self.assertTrue(any(line.startswith('Phase:') for line in frame))

    def test_bounded_files_and_freshest_telemetry(self):
        d=self.make()
        with tempfile.TemporaryDirectory() as root:
            p=pathlib.Path(root)
            tel=p/'telemetry.jsonl'; tel.write_text('x'*(ui.TAIL_LIMIT+100)+'\n'+json.dumps({'ts':10,'mem_available':123})+'\n{"partial":')
            guard=p/'guard-status.json'; guard.write_text(json.dumps({'state':'running','updated':10,'cleanup_confirmed':False}))
            cg=p/'cgroup-path.txt'; cg.touch()
            d.publish('guard',{'telemetry_file':str(tel),'status_file':str(guard),'cgroup_file':str(cg)})
            self.assertLessEqual(len(ui.tail(tel).encode()),ui.TAIL_LIMIT)
            self.assertEqual(ui.last_jsonl(tel)['mem_available'],123)
            d.publish('telemetry',{'sample':{'ts':20,'mem_available':456}})
            o=ui.observe(d.state)
            self.assertEqual(o['telemetry']['mem_available'],456)
            self.assertTrue(o['cgroup_path_observed'])
            self.assertIn('stale/unverified','\n'.join(ui.render_lines(d.state,o,25.,30.)))

    def test_text_fallback_lifecycle_and_disable(self):
        self.assertIsNone(ui.start('off',time.monotonic()))
        self.assertFalse(ui.enabled())
        stream=io.StringIO()
        d=ui.start('auto',time.monotonic(),stream=stream)
        try:
            self.assertEqual(d.mode,'text')
            ui.phase('discovery',detail='fixture')
            ui.emit('session_end',status='completed')
        finally: ui.stop(d)
        self.assertFalse(ui.enabled())
        self.assertFalse(d.thread.is_alive())
        self.assertIsNone(d.render_failure)
        self.assertIsNotNone(d.render_cpu_seconds)
        self.assertIn('dashboard: final',stream.getvalue())
        self.assertIn('Session: completed',stream.getvalue())
        self.assertNotIn('\x1b',stream.getvalue())

    def test_renderer_block_does_not_block_publication(self):
        entered=threading.Event(); release=threading.Event()
        def wait(_):
            entered.set(); release.wait(5)
        with mock.patch.object(ui.Dashboard,'_render_text',wait):
            d=ui.start('text',time.monotonic(),stream=io.StringIO())
            try:
                self.assertTrue(entered.wait(2))
                ui.emit('request',state='generating',prompt_total=512,generation_target=64,generated=5)
                self.assertEqual(d.state['request']['generated'],5)
            finally: release.set(); ui.stop(d)
        self.assertFalse(d.thread.is_alive())

    def test_actual_sse_instrumentation_keeps_payload_and_counts(self):
        with tempfile.TemporaryDirectory() as root:
            server=Server(18000,'fixture',FakeGuard(pathlib.Path(root)),524288)
            ids=list(range(512)); n=64
            chunks=[{'content':'x','tokens':list(range(32)),'stop':False},
                    {'content':'','tokens':list(range(32,64)),'stop':False},
                    {'stop':True,'truncated':False,'timings':{'prompt_n':512,'cache_n':0,
                     'predicted_n':64,'prompt_ms':100.,'predicted_ms':1000.}}]
            raw=''.join('data: '+json.dumps(x)+'\n\n' for x in chunks).encode()
            def execute():
                with mock.patch.object(server,'request',return_value=io.BytesIO(raw)) as req:
                    m=server.completion(ids,n)
                    req.assert_called_once()
                    return m,req.call_args
            disabled,args1=execute()
            d=self.make()
            with mock.patch.object(ui,'ACTIVE',d):
                enabled,args2=execute()
            self.assertEqual(args1,args2,'No extra request fields or API calls')
            for k in ('gen','prefill','prompt_tokens','generated_tokens','stream_token_count','token_ids_sha256'):
                self.assertEqual(disabled[k],enabled[k])
            self.assertEqual(d.state['request']['generated'],64)
            self.assertEqual(d.state['request']['evaluated_prompt'],512)
            self.assertEqual(d.state['request']['native']['gen'],64.)
            self.assertFalse(d.state['best'],'An SSE result alone must never rank')

    def test_hash_events_do_not_change_model_identity(self):
        with tempfile.TemporaryDirectory() as root:
            path=pathlib.Path(root)/'model.gguf'; fixture_gguf(path)
            a=model_info(path,time.monotonic()+5)
            d=self.make()
            with mock.patch.object(ui,'ACTIVE',d):
                b=model_info(path,time.monotonic()+5)
            self.assertEqual(a,b)
            self.assertEqual(d.state['phases']['hashing'],'complete')
            self.assertEqual(d.state['phases']['metadata'],'complete')

    def test_validated_dashboard_uses_report_gate(self):
        def row(i,k,gen,quality='pass'):
            config={'speculative':'none','threads':i}
            m={'gen':gen,'prefill':20.,'ttft':.1,'wall':1.}
            def cold(n):
                return dict(m,prompt_tokens=n,total_prompt_tokens=n,cached_tokens=0,
                            generated_tokens=64,stream_token_count=64,token_ids_sha256='c'*64)
            return {'id':i,'phase':'final','status':'ok','key':autotune.key(config),'config':config,
                    'data':{'config':config,'metrics':m,'final_metrics':m,'screen':[cold(512),cold(512)],
                            'long':[cold(2048),cold(8192)],
                            'quality':[{'name':name,'status':quality} for name in autotune.sched.QUALITY_NAMES],
                            'spread':{'gen':[gen,gen],'prefill':[20.,20.]},
                            'guard':{'state':'stopped','supervisor_valid':True,'cleanup_confirmed':True,'watchdog_returncode':0},
                            'evidence':{'context_verified':True,'gpu_placement_verified':True,
                                        'kv_precision_log_evidence':True,'kv_placement_verified':True}}}
        ref=row(1,'ref',10.); bad=row(2,'bad',999.,'not_run'); good=row(3,'good',12.)
        d=self.make()
        with mock.patch.object(ui,'ACTIVE',d):
            autotune.display_validated([bad],ref['key'])
            self.assertFalse(d.state['validated'])
            autotune.display_validated([ref,bad,good],ref['key'])
        self.assertEqual(d.state['validated']['gen']['id'],3)
        self.assertEqual(d.state['final_reference']['id'],1)
        self.assertFalse(d.state['best'])

    def test_optional_rich_renderer_on_simulated_tty(self):
        try: import rich
        except ImportError: self.skipTest('Optional Rich dependency not installed')
        stream=Terminal()
        with mock.patch.object(ui.sys,'stdout',Terminal()):
            d=ui.start('rich',time.monotonic(),stream=stream)
        try:
            self.assertEqual(d.initial_mode,'rich')
            ui.phase('discovery',detail='fixture')
            ui.emit('session_end',status='completed')
        finally: ui.stop(d)
        self.assertFalse(d.thread.is_alive())
        self.assertIsNone(d.render_failure)
        self.assertIn('Autoference',stream.getvalue())

if __name__=='__main__': unittest.main()
