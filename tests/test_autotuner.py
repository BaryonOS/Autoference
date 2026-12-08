import collections, json, os, pathlib, random, struct, subprocess, sys, tempfile, threading, time, unittest
from http.server import BaseHTTPRequestHandler,ThreadingHTTPServer
ROOT=pathlib.Path(__file__).resolve().parents[1]; sys.path.insert(0,str(ROOT))
from hardware import G,M,safety,reserve
from gguf import inspect_file,model_info,memory_estimate
from catalog import Search,space,norm,baseline,key,estimate_candidate,register,pareto
from adapter import Server,detect_device,build_command,require_flags
from guard import supervise,identity,systemd_command
from database import Database
from autotune import PROTOCOL
P=pathlib.Path
HELP='''--model FILE --host HOST --port PORT
--ctx-size N --parallel N --threads N --threads-batch N
--batch-size N --ubatch-size N --device DEV --gpu-layers N
--no-kv-offload --cache-type-k TYPE --cache-type-v TYPE --no-context-shift
--flash-attn [on|off|auto]
--repack, --no-repack --cache-ram N --ctx-checkpoints N --mmap
--poll N --poll-batch N --cpu-moe --slots --api-key KEY
--fit [on|off] --spec-type TYPE
--mystery-mode N
'''

def fixture_gguf(path):
    pack=lambda fmt,*v:struct.pack('<'+fmt,*v)
    string=lambda s:pack('Q',len(s.encode()))+s.encode()
    m={'general.architecture':('s','qwen35moe'),'general.name':('s','fixture'),'qwen35moe.block_count':('i',4),'qwen35moe.context_length':('i',524288),'qwen35moe.embedding_length':('i',8),'qwen35moe.attention.head_count':('i',2),'qwen35moe.attention.head_count_kv':('i',1),'qwen35moe.attention.key_length':('i',4),'qwen35moe.attention.value_length':('i',4),'qwen35moe.attention.recurrent_layers':('a',[True,True,True,False]),'qwen35moe.expert_count':('i',4)}
    out=b'GGUF'+pack('IQQ',3,4,len(m))
    for k,(t,v) in m.items():
        out+=string(k)
        if t=='s': out+=pack('I',8)+string(v)
        elif t=='i': out+=pack('II',4,v)
        else: out+=pack('IIQ',9,7,len(v))+bytes(v)
    for i in range(4): out+=string(f'blk.{i}.weight')+pack('IQIQ',1,16,1,i*32)
    out+=bytes((-len(out))%32)+bytes(128)
    path.write_bytes(out)

class FakeGuard:
    def __init__(self,tmp): self.cfg={'deadline_mono':time.monotonic()+15,'cgroup_file':str(tmp/'cgroup')}; (tmp/'cgroup').touch()
    def assert_running(self): pass

class FakeHTTP(BaseHTTPRequestHandler):
    truncated=False; bad_tokens=False; ctx=524288; cache=True
    def log_message(self,*a): pass
    def sendj(self,obj):
        b=json.dumps(obj).encode(); self.send_response(200); self.send_header('Content-Type','application/json'); self.send_header('Content-Length',str(len(b))); self.end_headers(); self.wfile.write(b)
    def do_GET(self):
        if self.path=='/health': self.sendj({'status':'ok'})
        elif self.path=='/slots': self.sendj([{'n_ctx':self.ctx}])
        else: self.sendj({})
    def do_POST(self):
        data=json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        if self.path=='/tokenize': self.sendj({'tokens':list(range(max(64,len(data['content'].split())*2)))}); return
        if self.path=='/completion':
            n=data['n_predict']; p=len(data['prompt']); cache=p-1 if data['cache_prompt'] and self.cache else 0
            final={'stop':True,'truncated':self.truncated,'timings':{'prompt_n':p-cache-(1 if self.bad_tokens else 0),'cache_n':cache,'predicted_n':n,'prompt_ms':100.0,'predicted_ms':1000.0}}
            b=('data: '+json.dumps({'content':'x','tokens':list(range(n)),'stop':False})+'\n\ndata: '+json.dumps(final)+'\n\n').encode()
            self.send_response(200); self.send_header('Content-Type','text/event-stream'); self.send_header('Content-Length',str(len(b))); self.end_headers(); self.wfile.write(b); return
        if self.path=='/v1/chat/completions':
            p=data['messages'][0]['content']; text='2603' if '137 * 19' in p else 'QUARTZ-739' if 'QUARTZ' in p else 'fn twice(x: i32) -> i32 { x * 2 }' if 'named twice' in p else 'NO' if 'Daxes' in p else 'fn positive(x: i32) -> bool { x > 0 }' if 'Refactor' in p else 'NEBULA-4831'
            msg={'content':text}
            if 'tools' in data: msg={'content':'','tool_calls':[{'function':{'name':'get_value','arguments':'{"key":"alpha"}'}}]}
            self.sendj({'choices':[{'message':msg,'finish_reason':'stop'}],'usage':{'prompt_tokens':2000 if 'access code' in p else 10,'completion_tokens':2}}); return
        self.sendj({})

class UnitTests(unittest.TestCase):
    def setUp(self): self.tmp=tempfile.TemporaryDirectory(); self.p=P(self.tmp.name)
    def tearDown(self): self.tmp.cleanup()
    def test_gguf_and_hybrid_memory(self):
        p=self.p/'model.gguf'; fixture_gguf(p); info=model_info(p,time.monotonic()+5); est=memory_estimate(info,524288,'f16')
        self.assertEqual(est['dense_layers'],1); self.assertEqual(est['recurrent_layers'],3); self.assertEqual(est['kv_bytes'],524288*16); self.assertTrue(info['sha256']); self.assertEqual(info['max_layer_bytes'],32)
    def test_truncated_gguf(self):
        p=self.p/'bad.gguf'; fixture_gguf(p); p.write_bytes(p.read_bytes()[:-16]);
        with self.assertRaises(ValueError): inspect_file(p,time.monotonic()+5)
    def test_missing_shard(self):
        p=self.p/'model-00001-of-00002.gguf'; fixture_gguf(p)
        with self.assertRaises((ValueError,FileNotFoundError)): model_info(p,time.monotonic()+5)
    def test_memory_bound(self):
        c={'ubatch':64,'flash':'on','repack':False,'gpu_layers':0}; m={'bytes':20*G}; e={'kv_bytes':10*G,'recurrent_allow':2*G,'max_heads':16}
        self.assertIsNone(estimate_candidate(c,m,e,524288,50*G,None)[1]); self.assertIsNotNone(estimate_candidate(c,m,e,524288,35*G,None)[1]); c['repack']=True; self.assertIsNotNone(estimate_candidate(c,m,e,524288,50*G,None)[1])
    def test_unknown_flag_not_executed(self):
        x=next(x for x in register(HELP) if x['name']=='--mystery-mode'); self.assertEqual(x['status'],'discovered_unverified')
    def test_missing_required_option(self):
        with self.assertRaises(RuntimeError): require_flags(HELP.replace('--no-context-shift',''))
    def test_command_fixed_context_f16(self):
        c={'threads':8,'threads_batch':12,'batch':256,'ubatch':64,'gpu_layers':0,'flash':'on','repack':False,'affinity':'all','poll':25,'kv_cache':'f16'}; cmd=build_command('/fake/llama-server',HELP,{'path':'/fake/model.gguf'},c,524288,None,18000,'abc')
        for flag,value in [('--ctx-size','524288'),('--cache-type-k','f16'),('--cache-type-v','f16'),('--gpu-layers','0'),('--device','none'),('--parallel','1')]: self.assertEqual(cmd[cmd.index(flag)+1],value)
        self.assertIn('--no-context-shift',cmd); self.assertNotIn('--mystery-mode',cmd)
    def test_device_mapping(self):
        cards=[dict(vendor='0x1002',driver='amdgpu',connectors=[],vram_total=8*G,vram_used=0,gtt_used=0,gtt_total=16*G,pci='0000:01:00.0'),dict(vendor='0x1002',driver='amdgpu',connectors=['HDMI'],vram_total=512*M,vram_used=0,gtt_used=0,gtt_total=16*G,pci='0000:02:00.0')]
        text='Vulkan5: AMD Radeon RX 5700 XT (8192 MiB, 8000 MiB free)\nVulkan2: AMD Radeon Graphics (512 MiB, 400 MiB free)'; self.assertEqual(detect_device(text,{'gpus':cards})['engine_device'],'Vulkan5'); self.assertIsNone(detect_device(text+'\nVulkan6: AMD Radeon RX 5700 XT (8192 MiB, 8000 MiB free)',{'gpus':cards}))
    def test_search_policy(self):
        topo={'affinity':{'all':[0,1,2,3,4,5],'physical':[0,2,4]}}; s={'affinity':['all','physical'],'threads':[2,3,6],'threads_batch':[2,3,6],'batch':[128,256,512],'ubatch':[32,64,128],'gpu_layers':[0],'flash':['on','off','auto'],'repack':[False,True]}; b=norm(baseline(s,topo),topo); engine=Search(s,topo,b,random.Random(42)); self.assertEqual(collections.Counter(engine.mode() for _ in range(20)),{'exploit':7,'interaction':4,'novelty':4,'random':3,'verify':2})
        excluded={'screen':{key(b)},'verify':set()}; old=[]
        for _ in range(12):
            c,mode=engine.choose(old,excluded,lambda c:True,{'gen':10,'prefill':10})
            if c is None:
                self.assertEqual(mode,'verify'); continue
            self.assertNotIn(key(c),excluded['screen']); excluded['screen'].add(key(c)); self.assertLessEqual(c['threads'],len(topo['affinity'][c['affinity']])); self.assertLessEqual(c['ubatch'],c['batch'])
    def test_pareto(self): self.assertEqual(len(pareto([{'gen':10,'prefill':2},{'gen':2,'prefill':10},{'gen':1,'prefill':1}])),2)
    def test_sqlite_recovery(self):
        p=self.p/'db.sqlite'; db=Database(p); db.new_run('a','s',{}); id=db.start('a','s','screen','random','c',{}); db.close(); db=Database(p); db.recover(); self.assertEqual(db.rows(sig='s')[0]['status'],'abandoned'); db.finish(id,'ok',{'metrics':{'gen':1}}); db.close(); db=Database(p); self.assertEqual(db.rows(sig='s')[0]['data']['metrics']['gen'],1); self.assertEqual(db.rows(sig='different'),[]); db.close()
    def fake_snapshot(self): return {'mem_total':64*G,'mem_available':45*G,'swap_in':0,'swap_out':0,'temps':{'k10temp|cpu|Tctl':50},'memory_psi':{'full':0,'some':0},'io_psi':{'full':0},'gpus':[]}
    def test_safety_pressure(self):
        s=self.fake_snapshot(); self.assertIsNone(safety(s,pre=True)); x=dict(s,mem_available=4*G); self.assertIn('RAM',safety(x)); x=dict(s,memory_psi={'some':10}); self.assertIn('Geheugendruk',safety(x)); x=dict(s,swap_out=65*M); self.assertIn('Swap',safety(x,base=s)); x=dict(s,temps={}); self.assertIn('sensor',safety(x))
    def guard_cfg(self,seconds=1):
        cfg={'unit':'test-only.service','command':['/bin/sleep','30'],'cpus':[0],'memory_max':2*G,'cpu_quota':100,'deadline_mono':time.monotonic()+seconds,'deadline_wall':time.time()+seconds,'parent_pid':os.getpid(),'parent_identity':identity(os.getpid()),'gpu_pci':None}
        for k in ('status_file','log_file','telemetry_file','stop_file','cgroup_file','config_file'): cfg[k]=str(self.p/k)
        return cfg
    def run_guard(self,cfg,telemetry=None,stop=False):
        children=[]
        def launch():
            p=subprocess.Popen(['/bin/sleep','30'],start_new_session=True); children.append(p)
            if stop: P(cfg['stop_file']).touch()
            return p
        status=supervise(cfg,launch=launch,telemetry=telemetry or self.fake_snapshot,stopper=lambda u:True,poll=.04,check_processes=False)
        self.assertTrue(status['cleanup_confirmed']); self.assertTrue(all(c.poll() is not None for c in children)); return status,children
    def test_watchdog_timeout_kills_hang(self):
        s,children=self.run_guard(self.guard_cfg(2.15)); self.assertEqual(s['state'],'timeout'); self.assertEqual(len(children),1)
    def test_watchdog_memory_abort(self):
        count=0
        def telemetry():
            nonlocal count; count+=1; s=self.fake_snapshot();
            if count>1: s['mem_available']=3*G
            return s
        s,c=self.run_guard(self.guard_cfg(3),telemetry); self.assertEqual(s['state'],'unsafe'); self.assertEqual(len(c),1)
    def test_watchdog_stop_request(self):
        s,c=self.run_guard(self.guard_cfg(3),stop=True); self.assertEqual(s['state'],'stopped'); self.assertEqual(len(c),1)
    def test_watchdog_parent_gone(self):
        cfg=self.guard_cfg(3); cfg['parent_identity']='invalid'; s,c=self.run_guard(cfg); self.assertEqual(s['state'],'interrupted'); self.assertEqual(len(c),0)
    def test_watchdog_block_before_launch(self):
        s,c=self.run_guard(self.guard_cfg(3),lambda:dict(self.fake_snapshot(),mem_available=1*G)); self.assertEqual(s['state'],'unsafe'); self.assertEqual(len(c),0)
    def test_api_protocol(self):
        srv=ThreadingHTTPServer(('127.0.0.1',0),FakeHTTP); thread=threading.Thread(target=srv.serve_forever,daemon=True); thread.start()
        try:
            g=FakeGuard(self.p); s=Server(srv.server_address[1],'secret',g,524288); self.assertTrue(s.wait()['context_verified']); ids=s.bench_prompt(512); self.assertEqual(len(ids),512)
            m=s.completion(ids,64); self.assertEqual(m['gen'],64); self.assertEqual(m['prefill'],5120); self.assertEqual(m['total_prompt_tokens'],512)
            m=s.completion(ids,64,warm=True); self.assertEqual(m['cached_tokens'],511)
            # quality() intentionally refuses late requests, so supply adequate independent test time.
            g.cfg['deadline_mono']=time.monotonic()+120; q=s.quality(time.monotonic()+100); self.assertEqual(len(q),7); self.assertTrue(all(x['status']=='pass' for x in q))
            FakeHTTP.truncated=True
            with self.assertRaises(RuntimeError): s.completion(ids,64)
            FakeHTTP.truncated=False; FakeHTTP.bad_tokens=True
            with self.assertRaises(RuntimeError): s.completion(ids,64)
            FakeHTTP.bad_tokens=False; FakeHTTP.ctx=262144
            with self.assertRaises(RuntimeError): s.wait()
        finally:
            FakeHTTP.truncated=False; FakeHTTP.bad_tokens=False; FakeHTTP.ctx=524288; srv.shutdown(); srv.server_close(); thread.join(timeout=2)
    def test_systemd_arguments(self):
        c=self.guard_cfg(3); cmd=systemd_command(c,3); self.assertIn('--property=MemorySwapMax=0',cmd); self.assertIn('--property=KillMode=control-group',cmd); self.assertIn('--property=RuntimeMaxSec=3s',cmd); self.assertIn('--property=MemoryMax='+str(2*G),cmd)
    def test_plan_only_end_to_end(self):
        p=self.p/'Qwen4-35B-A3B-Q4_K_M.gguf'; fixture_gguf(p); binary=self.p/'fake-llama-server'; binary.write_text('#!/bin/sh\nif [ "$1" = "--help" ]; then cat <<\'EOF\'\n'+HELP+'EOF\nelif [ "$1" = "--version" ]; then echo fixture-v1; else exit 97; fi\n'); binary.chmod(0o700)
        out=self.p/'out'; cmd=[sys.executable,str(ROOT/'autotune.py'),'plan-only','--server',str(binary),'--model',str(p),'--output',str(out),'--cpu-only']; result=subprocess.run(cmd,capture_output=True,text=True,timeout=30,env=dict(os.environ,HOME=str(self.p)))
        self.assertEqual(result.returncode,0,result.stdout+result.stderr); run=next(out.iterdir()); manifest=json.loads((run/'manifest.json').read_text()); self.assertEqual(manifest['status'],'plan_only'); self.assertEqual(manifest['context'],524288); self.assertFalse((out/'experiments.sqlite3').exists()); self.assertTrue((run/'report.md').exists()); self.assertTrue((run/'catalog.json').exists())

if __name__=='__main__': unittest.main(verbosity=2)
