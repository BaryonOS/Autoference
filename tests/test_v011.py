"""Regression coverage for v0.1.1; no physical inference load."""
import collections, json, pathlib, random, sys, tempfile, threading, time, unittest
from http.server import ThreadingHTTPServer
from test_autotuner import HELP, FakeHTTP, FakeGuard, fixture_gguf, P
from catalog import space, norm, baseline, key, estimate_candidate, mtp_capable, Search
from gguf import model_info, memory_estimate
from adapter import build_command, log_evidence, Server
from optimizer import ModelSearch, Surrogate, active
from autotune import final_metrics, history_rows
from legacy import hypothesis, import_hypotheses
from hardware import G,M
H=HELP+'''\n--kv-offload --op-offload --no-op-offload --n-cpu-moe N --no-host --moe-cache-mib N
--load-mode mmap|none|dio --lazy-mode off|auto|on
-lv, --verbosity, --log-verbosity N
--spec-type none|draft-mtp --spec-draft-n-max N --spec-draft-n-min N --spec-draft-n-ubatch N
--spec-draft-threads N --spec-draft-type-k TYPE --spec-draft-type-v TYPE
--spec-draft-device DEV --spec-draft-ngl N
'''
T={'affinity':{'all':list(range(8)), 'physical':[0,2,4,6], 'ccd0':[0,1,2]}}
GPU={'engine_device':'Vulkan1','vram_total':8*G,'vram_used':128*M}
MODEL={'path':'/fake/model.gguf','arch':'qwen35moe','meta':{'qwen35moe.nextn_predict_layers':1},'layers':4,'bytes':12*G,'layer_bytes':{i:2*G for i in range(4)},'expert_bytes':{i:int(1.9*G) for i in range(4)},'output_bytes_bound':128*M,'nextn_tensors':['blk.3.nextn.eh_proj.weight']}
EST={'kv_type':'q8_0','kv_bytes':2*G,'kv_layer_bytes':{i:512*M for i in range(4)},'recurrent_allow':0,'max_heads':8}
S=space(H,T,MODEL,EST,50*G,GPU,524288); B=norm(baseline(S,T),T)
class MTPHTTP(FakeHTTP):
    draft_n=80; accepted=40; raw_delta=0
    def do_POST(self):
        if self.path!='/completion': return super().do_POST()
        d=json.loads(self.rfile.read(int(self.headers['Content-Length']))); n=d['n_predict']; p=len(d['prompt']); final={'stop':True,'truncated':False,'timings':{'prompt_n':p,'cache_n':0,'predicted_n':n,'prompt_ms':100.0,'predicted_ms':1000.0,'draft_n':self.draft_n,'draft_n_accepted':self.accepted}}
        b=('data: '+json.dumps({'content':'x','tokens':list(range(n+self.raw_delta)),'stop':False})+'\n\ndata: '+json.dumps(final)+'\n\n').encode(); self.send_response(200); self.send_header('Content-Type','text/event-stream'); self.send_header('Content-Length',str(len(b))); self.end_headers(); self.wfile.write(b)
class Regression(unittest.TestCase):
    def test_q8_primary_f16_separate(self):
        with tempfile.TemporaryDirectory() as t:
            p=P(t)/'fixture.gguf'; fixture_gguf(p); info=model_info(p,time.monotonic()+3); info['meta']['qwen35moe.attention.key_length']=32; info['meta']['qwen35moe.attention.value_length']=32
            a=memory_estimate(info,524288); b=memory_estimate(info,524288,'f16'); self.assertEqual(a['kv_type'],'q8_0'); self.assertEqual(a['kv_bytes'],524288*68); self.assertEqual(b['kv_bytes'],524288*128)
        cmd=build_command('/fake/server',H,MODEL,B,524288,GPU,1234,'key'); self.assertEqual(cmd[cmd.index('--cache-type-k')+1],'q8_0'); self.assertEqual(cmd[cmd.index('--cache-type-v')+1],'q8_0'); self.assertEqual(cmd[cmd.index('--ctx-size')+1],'524288')
    def test_kv_offload_positive_negative_and_legacy_default(self):
        c=dict(B,gpu_layers=1,kv_offload=True); cmd=build_command('/fake/server',H,MODEL,c,524288,GPU,1234,'key'); self.assertIn('--kv-offload',cmd); self.assertNotIn('--no-kv-offload',cmd)
        legacy=H.replace('--kv-offload ',''); self.assertIn(True,space(legacy,T,MODEL,EST,50*G,GPU,524288)['kv_offload']); cmd=build_command('/fake/server',legacy,MODEL,c,524288,GPU,1234,'key'); self.assertNotIn('--kv-offload',cmd); self.assertNotIn('--no-kv-offload',cmd)
        self.assertIn('--no-kv-offload',build_command('/fake/server',H,MODEL,dict(c,kv_offload=False),524288,GPU,1234,'key'))
    def test_cpu_moe_tensor_aware_and_kv_bounds(self):
        c=dict(B,gpu_layers=3,cpu_moe=True,kv_offload=False); a,r=estimate_candidate(c,MODEL,EST,524288,50*G,GPU); self.assertIsNone(r); self.assertLess(a['gpu_weight_bytes_bound'],G); self.assertIsNotNone(estimate_candidate(dict(c,cpu_moe=False),MODEL,EST,524288,50*G,GPU)[1]); b,r=estimate_candidate(dict(c,kv_offload=True),MODEL,EST,524288,50*G,GPU); self.assertIsNone(r); self.assertGreater(b['vram_bytes'],a['vram_bytes']); self.assertGreater(b['host_bytes'],a['host_bytes']); self.assertIsNotNone(estimate_candidate(c,MODEL,EST,524288,10*G,GPU)[1])
    def test_mtp_capability_and_commands(self):
        self.assertTrue(mtp_capable(H,MODEL)); self.assertFalse(mtp_capable(HELP,MODEL)); self.assertFalse(mtp_capable(H,dict(MODEL,nextn_tensors=[]))); self.assertNotIn('draft_device',S)
        c=norm(dict(B,speculative='draft-mtp',draft_max=3,draft_ubatch=64,draft_threads=4),T); cmd=build_command('/fake/server',H,MODEL,c,524288,GPU,1234,'key'); self.assertEqual(cmd[cmd.index('--spec-type')+1],'draft-mtp'); self.assertEqual(cmd[cmd.index('--spec-draft-n-max')+1],'3'); self.assertIn('--spec-draft-type-k',cmd); self.assertNotIn('--spec-draft-device',cmd)
        self.assertGreater(estimate_candidate(c,MODEL,EST,524288,50*G,GPU)[0]['host_bytes'],estimate_candidate(B,MODEL,EST,524288,50*G,GPU)[0]['host_bytes'])
    def test_mtp_actual_counts(self):
        with tempfile.TemporaryDirectory() as t:
            srv=ThreadingHTTPServer(('127.0.0.1',0),MTPHTTP); th=threading.Thread(target=srv.serve_forever,daemon=True); th.start()
            try:
                s=Server(srv.server_address[1],'key',FakeGuard(P(t)),524288,True); m=s.completion(list(range(512)),64); self.assertEqual(m['generated_tokens'],64); self.assertEqual(m['acceptance_rate'],.5); self.assertEqual(m['stream_token_count'],64)
                for draft,acc,delta in ((80,65,0),(0,0,0),(80,40,-1),(80,81,0)):
                    MTPHTTP.draft_n=draft; MTPHTTP.accepted=acc; MTPHTTP.raw_delta=delta
                    with self.assertRaises(RuntimeError): s.completion(list(range(512)),64)
                MTPHTTP.draft_n=80; MTPHTTP.accepted=40; MTPHTTP.raw_delta=0; s.speculative=False
                with self.assertRaises(RuntimeError): s.completion(list(range(512)),64)
            finally: srv.shutdown(); srv.server_close(); th.join(timeout=2)
    def test_new_parameters_and_conditionals(self):
        c=norm(dict(B,gpu_layers=1,cpu_moe=True,n_cpu_moe=2,moe_cache=128,op_offload=False,host_buffer=False,load_mode='dio',lazy_mode='on'),T); self.assertEqual(c['n_cpu_moe'],0); self.assertEqual(c['lazy_mode'],'off'); self.assertFalse(active('draft_max',c)); self.assertFalse(active('n_cpu_moe',c)); cmd=build_command('/fake/server',H,MODEL,c,524288,GPU,1234,'key'); self.assertIn('--no-op-offload',cmd); self.assertIn('--no-host',cmd); self.assertIn('--moe-cache-mib',cmd); self.assertIn('dio',cmd); self.assertNotIn('--spec-draft-n-max',cmd)
        self.assertIn('none',S['load_mode']); self.assertIn('on',S['lazy_mode']); self.assertIn(4,S['n_cpu_moe'])
    def test_output_layer_log_semantics(self):
        with tempfile.TemporaryDirectory() as t:
            p=P(t)/'server.log'; c=dict(B,gpu_layers=3,kv_offload=True)
            for log,ok in [('offloading 2 repeating layers\noffloading output layer to GPU\noffloaded 3/5 layers',True),('offloading 3 repeating layers\noffloading output layer to GPU\noffloaded 4/5 layers',True),('offloaded 4/5 layers',False),('offloading 1 repeating layers\noffloaded 1/5 layers',False)]:
                p.write_text(log+'\nVulkan1 KV buffer size = 100.0 MiB\nK (q8_0): 1 MiB, V (q8_0): 1 MiB\n'); ev=log_evidence(p,c); self.assertEqual(ev['gpu_placement_verified'],ok); self.assertTrue(ev['kv_precision_log_evidence']); self.assertTrue(ev['gpu_kv_buffer_logged'])
    def test_legacy_hypotheses_without_scores(self):
        c=hypothesis({'command':'llama-server --no-op-offload --gpu-layers 2 --kv-offload --cpu-moe','gen':12345},S,B,T); self.assertFalse(c['op_offload']); self.assertTrue(c['kv_offload']); self.assertTrue(c['cpu_moe']); self.assertNotIn('gen',c)
        with tempfile.TemporaryDirectory() as t:
            P(t,'results.jsonl').write_text(json.dumps({'config':c,'status':'ok','gen':99999})+'\n'); h,i=import_hypotheses(P(t),time.monotonic()+3,S,B,T); self.assertEqual(len(h),1); self.assertFalse(h[0]['used_for_ranking']); self.assertNotIn('gen',h[0])
    def test_long_context_changes_final_ranking(self):
        def r(n,rate): return {'total_prompt_tokens':n,'gen':rate,'prefill':rate,'ttft':1,'wall':2}
        x={'screen':[r(512,100)]*2,'long':[r(2048,20),r(8192,10)]}; y={'screen':[r(512,40)]*2,'long':[r(2048,50),r(8192,60)]}; self.assertGreater(final_metrics(y)['gen'],final_metrics(x)['gen']); self.assertIsNone(final_metrics({'screen':x['screen'],'long':[r(2048,20)]}))
    def observations(self):
        obs=[]
        for j,c in enumerate([B,dict(B,threads=3),dict(B,threads=2),dict(B,poll=0),dict(B,poll=50),dict(B,op_offload=False)]):
            c=norm(c,T); obs.append({'config':c,'key':key(c),'metrics':{'gen':10+j*5,'prefill':20+j*10},'duration':10+j,'phase':'screen'})
        return obs
    def test_fallback_predicts_performance_and_cost(self):
        h=self.observations(); m=Surrogate(S,h); a=m.predict(h[0]['config']); b=m.predict(h[-1]['config']); self.assertNotEqual(a,b); self.assertGreater(b[0],a[0]); self.assertGreater(b[2],a[2]); self.assertGreater(m.utility(B),0)
        engine=Search(S,T,B,random.Random(42),backend='fallback'); seen={h['key'] for h in h}; c,mode=engine.choose(h,{'screen':seen,'verify':set()},lambda c:True,{'gen':10,'prefill':20}); self.assertNotIn(key(c),seen) if mode!='verify' else self.assertIn(key(c),seen)
    def test_optuna_multivariate_group_real(self):
        m=ModelSearch(S,74123); 
        if m.optuna is None: self.skipTest('Optional Optuna not installed')
        h=self.observations(); a=m.proposals(h,B,6); self.assertEqual(len(a),6,m.error); self.assertEqual(m.metadata()['backend'],'optuna_multivariate_tpe'); self.assertEqual(a,ModelSearch(S,74123).proposals(h,B,6)); self.assertTrue(all(c['speculative'] in S['speculative'] for c in a))
    def test_protected_random_even_with_bad_history(self):
        m=Search(S,T,B,random.Random(1),backend='fallback'); m.policy=['random']; h=self.observations(); seen={x['key'] for x in h}; c,mode=m.choose(h,{'screen':seen,'verify':set()},lambda c:True,{'gen':10,'prefill':20}); self.assertEqual(mode,'random'); self.assertNotIn(key(c),seen); self.assertEqual(m.last_strategy,'independent_global')
if __name__=='__main__': unittest.main()
