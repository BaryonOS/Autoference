"""Synthetic Qwen4Exp geometry and guided startup regressions; no model inference."""
import copy
import json
import pathlib
import struct
import tempfile
import time
import unittest
from unittest.mock import patch
from types import SimpleNamespace
from test_v011 import H, T
from test_autotuner import fixture_gguf
from hardware import G, M
from gguf import QWEN4EXP_REVIEWED, discover, memory_estimate, model_info
from catalog import space, baseline, norm, estimate_candidate
from adapter import qwen4exp_allocation_evidence, build_command
from autotune import guided_start, guided_plan_blocker

P=pathlib.Path
CTX=524288
VERSION='version: 1.1.1-dev (build 13069, commit '+QWEN4EXP_REVIEWED[:9]+')'
GPU={'engine_device':'Vulkan1','vram_total':64*G,'vram_used':128*M}

def fixture():
    # Synthetic geometry, not an inspection of the maintainer's weights.
    n=41; ple=10*G; row=128
    fields={'block_count':n,'context_length':CTX,'embedding_length':2048,
            'attention.head_count':16,'attention.head_count_kv':2,
            'attention.key_length':256,'attention.value_length':256,
            'full_attention_interval':4,'nextn_predict_layers':1,
            'attention.indexer.head_count':4,'attention.indexer.key_length':128,
            'attention.indexer.top_k':2048,
            'attention.compress_ratios':[4 if i%4==3 or i==40 else 0 for i in range(n)],
            'ssm.conv_kernel':4,'ssm.inner_size':4096,'ssm.state_size':128,
            'ssm.time_step_rank':32,'ssm.group_count':16,
            'hyper_connection.count':4,'hyper_connection.low_rank':256,
            'ple.layers':[1],'ple.ngram_size':3,'ple.heads_per_ngram':8,'ple.conv_kernel':4,
            'embedding_length_per_layer_input':128}
    return {'arch':'qwen4exp','layers':n,'meta':{'qwen4exp.'+k:v for k,v in fields.items()},
            'path':'/synthetic/model.gguf','bytes':34*G,'layer_bytes':{i:512*M for i in range(n)},
            'expert_bytes':{i:400*M for i in range(n)},'max_layer_bytes':512*M,
            'output_bytes_bound':ple+512*M,'global_tensor_bytes':{'token_embd.weight':256*M,
                'output.weight':256*M,'per_layer_token_embd.weight':ple},
            'ple_table':{'shape':[128,ple//row],'bytes':ple,'row_bytes':row,'tensor_type':24},
            'nextn_tensors':['blk.40.nextn.eh_proj.weight']}

def config(model,est,gpu=None):
    s=space(H,T,model,est,100*G,gpu,CTX)
    return norm(baseline(s,T),T)

def synthetic_log(e,a,mtp=False):
    lines=[]
    def cache(k,v,kt,vt,nlayers):
        lines.append(f'llama_kv_cache: CPU KV buffer size = {(k+v)/M:.2f} MiB')
        lines.append(f'llama_kv_cache: size = {(k+v)/M:.2f} MiB ({CTX} cells, {nlayers} layers, 1/1 seqs), K ({kt}): {k/M:.2f} MiB, V ({vt}): {v/M:.2f} MiB')
    if a['ple_lazy_mapping_required']:
        lines.append(f'tensor per_layer_token_embd.weight (size = {e["ple_table_bytes"]//M} MiB) lazy read enabled')
    cache(e['target_k_bytes'],e['target_v_bytes'],e['kv_type'],e['kv_type'],len(e['target_dense_layer_ids']))
    lines.append(f'llama_memory_recurrent: CPU RS buffer size = {(a["recurrent_state_bytes"]+a["draft_rollback_bytes"])/M:.2f} MiB')
    lines.append(f'creating indexer KV cache, size = {CTX} cells')
    cache(e['indexer_bytes'],0,e['indexer_type'],e['kv_type'],len(e['target_dense_layer_ids']))
    lines.append('sched_reserve: CPU compute buffer size = 128.00 MiB')
    if mtp:
        cache(e['draft_k_bytes'],e['draft_v_bytes'],e['draft_cache_type_k'],e['draft_cache_type_v'],len(e['draft_dense_layer_ids']))
        lines.append(f'creating indexer KV cache, size = {CTX} cells')
        cache(e['draft_indexer_bytes'],0,e['draft_indexer_type'],e['draft_cache_type_v'],len(e['draft_dense_layer_ids']))
        lines.append('sched_reserve: CPU compute buffer size = 64.00 MiB')
    return '\n'.join(lines)+'\n'

class Qwen4ExpTests(unittest.TestCase):
    def test_exact_persistent_cache_geometry_and_padding(self):
        m=fixture(); e=memory_estimate(m,CTX,'q8_0',VERSION,H)
        self.assertEqual(e['target_dense_layer_ids'],list(range(3,40,4)))
        self.assertEqual(e['draft_dense_layer_ids'],[40])
        self.assertEqual(e['recurrent_layers'],30)
        self.assertEqual(e['kv_bytes'],10*CTX*1088)
        self.assertEqual(e['indexer_bytes'],10*CTX*272)
        self.assertEqual(e['indexer_value_bytes'],0)
        self.assertEqual(e['indexer_key_head_width'],256)
        self.assertEqual(e['indexer_key_heads'],1)
        self.assertEqual(e['draft_k_bytes']+e['draft_v_bytes'],CTX*1088)
        self.assertEqual(e['draft_indexer_bytes'],CTX*272)
        self.assertEqual(e['recurrent_allow'],30*4*(3*8192+128*4096)+4*9*8192)
        self.assertEqual(memory_estimate(m,CTX+1,'q8_0',VERSION,H)['padded_context'],CTX+256)
        f=memory_estimate(m,CTX,'f16',VERSION,H)
        self.assertEqual(f['kv_bytes'],10*CTX*2048)
        self.assertEqual(f['indexer_bytes'],10*CTX*512)
        no_flags=memory_estimate(m,CTX,'q8_0',VERSION,'')
        self.assertEqual(no_flags['draft_cache_type_k'],'f16')
        self.assertEqual(no_flags['draft_indexer_bytes'],CTX*512)

    def test_unknown_metadata_revision_and_layout_fail_closed(self):
        for field in ('attention.indexer.key_length','ssm.inner_size','hyper_connection.count','ple.ngram_size'):
            m=fixture(); del m['meta']['qwen4exp.'+field]
            with self.assertRaises(ValueError): memory_estimate(m,CTX,'q8_0',VERSION,H)
        with self.assertRaises(ValueError): memory_estimate(fixture(),CTX,'q8_0','unreviewed abcdef123',H)
        for field,value in [('attention.compress_ratios',[4]*40+[8]),
                            ('attention.indexer.key_length',129),
                            ('attention.sliding_window',1024)]:
            m=fixture(); m['meta']['qwen4exp.'+field]=value
            with self.assertRaises(ValueError): memory_estimate(m,CTX,'q8_0',VERSION,H)

    def test_memory_components_reserves_and_mtp(self):
        m=fixture(); e=memory_estimate(m,CTX,'q8_0',VERSION,H); c=config(m,e,GPU)
        a,r=estimate_candidate(c,m,e,CTX,100*G,GPU); self.assertIsNone(r)
        self.assertTrue(a['ple_lazy_mapping_required'])
        self.assertGreater(a['host_full_residency_upper_bytes'],a['host_bytes'])
        self.assertEqual(a['regular_kv_bytes'],e['kv_bytes'])
        self.assertEqual(a['indexer_cache_bytes'],e['indexer_bytes'])
        self.assertGreater(a['qsa_workspace']['total_bytes'],0)
        full,r=estimate_candidate(dict(c,lazy_mode='off'),m,e,CTX,100*G,GPU)
        self.assertIsNone(r); self.assertGreater(full['host_bytes'],a['host_bytes'])
        low,why=estimate_candidate(c,m,e,CTX,8*G,GPU,details=True)
        self.assertIn('RAM peak estimate',why); self.assertEqual(low['host_budget_bytes'],int(8*G*.91))
        self.assertIsNone(estimate_candidate(c,m,e,CTX,8*G,GPU)[0])
        mtp=norm(dict(c,speculative='draft-mtp',draft_max=3,draft_ubatch=64),T)
        d,r=estimate_candidate(mtp,m,e,CTX,100*G,GPU); self.assertIsNone(r)
        self.assertEqual(d['draft_indexer_bytes_bound'],e['draft_indexer_bytes'])
        self.assertGreater(d['draft_rollback_bytes'],0)
        self.assertEqual(d['draft_weight_bytes_bound'],0)
        self.assertGreater(d['host_bytes'],a['host_bytes'])
        self.assertIsNotNone(estimate_candidate(dict(mtp,draft_max=32,ubatch=32),m,e,CTX,100*G,GPU)[1])
        hybrid=norm(dict(mtp,gpu_layers=5,cpu_moe=True,kv_offload=True),T)
        g,r=estimate_candidate(hybrid,m,e,CTX,100*G,GPU); self.assertIsNone(r)
        self.assertGreater(g['gpu_indexer_bytes_bound'],0)
        self.assertEqual(g['gpu_draft_indexer_bytes_bound'],e['draft_indexer_bytes'])
        self.assertLess(g['gpu_global_bytes_bound'],G)
        cmd=build_command('/fake/server',H,m,mtp,CTX,GPU,1234,'key')
        self.assertEqual(cmd[cmd.index('--ctx-size')+1],str(CTX))
        self.assertEqual(cmd[cmd.index('--cache-type-k')+1],'q8_0')
        self.assertEqual(cmd[cmd.index('--fit')+1],'off')

    def test_log_evidence_missing_or_incompatible_is_rejected(self):
        m=fixture(); e=memory_estimate(m,CTX,'q8_0',VERSION,H)
        for mtp in (False,True):
            c=config(m,e)
            if mtp: c=norm(dict(c,speculative='draft-mtp',draft_max=3,draft_ubatch=64),T)
            a,r=estimate_candidate(c,m,e,CTX,100*G,None); self.assertIsNone(r)
            text=synthetic_log(e,a,mtp)
            with tempfile.TemporaryDirectory() as d:
                p=P(d)/'server.log'; p.write_text(text)
                good=qwen4exp_allocation_evidence(p,c,e,a)
                self.assertTrue(good['verified'])
                self.assertEqual(len(good['caches']),4 if mtp else 2)
                for broken in (text.replace('creating indexer KV cache','missing indexer'),
                               text.replace('V (q8_0): 0.00','V (q8_0): 1.00'),
                               text.replace('K (q8_0)','K (f16)'),
                               text.replace('CPU KV buffer','Vulkan1 KV buffer'),
                               text.replace('lazy read enabled','lazy mapping absent')):
                    p.write_text(broken)
                    with self.assertRaises(RuntimeError): qwen4exp_allocation_evidence(p,c,e,a)

    def test_metadata_roundtrip_from_synthetic_gguf_header(self):
        pack=lambda fmt,*v:struct.pack('<'+fmt,*v)
        string=lambda s:pack('Q',len(s.encode()))+s.encode()
        fields=dict(fixture()['meta'],**{'general.architecture':'qwen4exp'})
        tensors=[(f'blk.{i}.weight',(16,),1,32) for i in range(41)]
        tensors+=[('blk.40.nextn.eh_proj.weight',(16,),1,32),
                  ('per_layer_token_embd.weight',(128,16),24,2048)]
        raw=b'GGUF'+pack('IQQ',3,len(tensors),len(fields))
        for name,value in fields.items():
            raw+=string(name)
            if isinstance(value,str): raw+=pack('I',8)+string(value)
            elif isinstance(value,list):
                raw+=pack('IIQ',9,4,len(value))+pack('I'*len(value),*value)
            else: raw+=pack('II',4,value)
        off=0
        for name,dims,ty,size in tensors:
            raw+=string(name)+pack('I',len(dims))+pack('Q'*len(dims),*dims)+pack('IQ',ty,off)
            off+=size
        raw+=bytes((-len(raw))%32)+bytes(off)
        with tempfile.TemporaryDirectory() as d:
            p=P(d)/'qwen4exp-fixture.gguf'; p.write_bytes(raw)
            m=model_info(p,time.monotonic()+5)
            self.assertEqual(m['arch'],'qwen4exp')
            self.assertEqual(m['ple_table']['shape'],[128,16])
            self.assertEqual(m['ple_table']['row_bytes'],128)
            self.assertEqual(m['meta']['qwen4exp.attention.compress_ratios'],fields['qwen4exp.attention.compress_ratios'])
            e=memory_estimate(m,CTX,'q8_0',VERSION,H)
            self.assertEqual(e['indexer_bytes'],10*CTX*272)
            self.assertTrue(e['mtp_tail_only'])

    def test_inventory_deduplicates_only_shared_file_identity(self):
        with tempfile.TemporaryDirectory() as d:
            root=P(d); repo=root/'models--example--Qwen4'; blob=repo/'blobs'/'weights'; blob.parent.mkdir(parents=True)
            fixture_gguf(blob)
            for rev in ('a'*40,'b'*40,'c'*40):
                p=repo/'snapshots'/rev/'Qwen4.gguf'; p.parent.mkdir(parents=True)
                if rev[0]=='c': p.write_bytes(blob.read_bytes())
                else: p.symlink_to(blob)
            (root/'tokenizer.gguf').write_bytes(b'GGUF'+struct.pack('<IQQ',3,0,0))
            fixture_gguf(root/'ggml-vocab-test.gguf')
            (root/'broken.gguf').write_bytes(b'bad')
            fixture_gguf(root/'model-00001-of-00002.gguf')
            found,excluded=discover([root],time.monotonic()+5)
            self.assertEqual(len(found),2)
            self.assertEqual(found[0]['bytes'],found[1]['bytes'])
            aliased=next(x for x in found if x['alias_paths'])
            self.assertEqual(len(aliased['snapshots']),2)
            self.assertEqual(len(aliased['distinct_snapshot_candidates']),1)
            self.assertEqual(len(excluded),4)
            self.assertTrue(model_info(P(aliased['path']),time.monotonic()+5)['sha256'])

    def test_guided_plan_blockers_and_explicit_start(self):
        manifest={'status':'plan_only','baseline_allocation_estimate':{'host_bytes':1},
                  'allocation_plan':{'admissible':1},'active_processes':[]}
        self.assertIsNone(guided_plan_blocker(manifest))
        for bad in ({'status':'blocked'},{'baseline_blocker':'RAM'},{'active_processes':[1]},
                    {'preflight_blocker':'temperature'},{'allocation_plan':{'admissible':0}}):
            self.assertTrue(guided_plan_blocker(dict(manifest,**bad)))
        with tempfile.TemporaryDirectory() as d:
            root=P(d); model=root/'model.gguf'; fixture_gguf(model)
            server=root/'llama-server'; server.touch(); server.chmod(0o700)
            a=SimpleNamespace(mode='guided',server=server,model=model,output=root/'out',
                context=CTX,kv_cache='q8_0',seed=74123,optimizer='fallback',deadline='21:45',
                extra_reserve_gib=0,cpu_only=False,minutes=None,model_root=[],
                legacy_root=None,reference_config=[],replay_config=None)
            calls=[]
            def run(cmd,**kw):
                calls.append(cmd)
                if cmd[2]=='plan-only':
                    folder=P(cmd[cmd.index('--output')+1])/'run'; folder.mkdir()
                    (folder/'manifest.json').write_text(json.dumps(manifest))
                return SimpleNamespace(returncode=0)
            with patch('autotune.sys.stdin.isatty',return_value=True),patch('autotune.subprocess.run',side_effect=run),patch('builtins.input',return_value=''):
                self.assertEqual(guided_start(a),0)
            self.assertEqual([x[2] for x in calls],['plan-only'])
            calls.clear()
            with patch('autotune.sys.stdin.isatty',return_value=True),patch('autotune.subprocess.run',side_effect=run),patch('builtins.input',return_value='3'):
                self.assertEqual(guided_start(a),0)
            self.assertEqual([x[2] for x in calls],['plan-only','adaptive'])
            self.assertNotIn('--legacy-root',calls[-1])
            calls.clear(); manifest['baseline_blocker']='RAM'
            with patch('autotune.sys.stdin.isatty',return_value=True),patch('autotune.subprocess.run',side_effect=run),patch('builtins.input',return_value='3'):
                self.assertEqual(guided_start(a),2)
            self.assertEqual([x[2] for x in calls],['plan-only'])
