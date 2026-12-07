"""Integrated v0.1.4 capability and memory-admission regression fixtures."""
import math
import pathlib
import tempfile
import time
import unittest
from types import SimpleNamespace
from unittest.mock import patch

from test_v011 import H, T
from test_qwen4exp import fixture, VERSION, CTX, synthetic_log
from hardware import G, M
from gguf import memory_estimate
from catalog import (help_blocks, has, option_values, loading_modes, lazy_modes, space,
                     baseline, norm, estimate_candidate, ple_active_page_span,
                     qwen4exp_graph_workspace, annotate_catalog)
from adapter import build_command, qwen4exp_allocation_evidence, detect_device
from autotune import reference_profiles, plan_allocations, allocation_requirement

# Verbatim option block from maintainer's physical v0.1.3 diagnostic.
LAZY_HELP = """--lazy-mode MODE
    (default: auto)
    - on: read the rows of such tensors from disk on demand instead of
      keeping them resident (requires mmap)
    - auto: on, but only for tensors larger than 4 GiB
    - off: always keep them resident
"""
# Description/value domain transcribed from the reviewed common/arg.cpp.
LOAD_HELP = """-lm,   --load-mode MODE                 model loading mode (default: auto)
                                        - auto: mmap, unless a device does not support it
                                        - none: no special loading mode
                                        - mmap: memory-map model (if mmap disabled, slower load)
                                        - mlock: force system to keep model in RAM
                                        - mmap+mlock: mmap + force system to keep model in RAM
                                        - dio: use DirectIO if available
"""
HELP014=H.replace('--load-mode mmap|none|dio --lazy-mode off|auto|on','')+LOAD_HELP+LAZY_HELP
PLE=11520258048
FILE_BYTES=36239364384
REPORTED_LOW=55620021127
REPORTED_CPU=56003140359
REPORTED_BUDGET=40373621270

def diagnostic_model():
    m=fixture(); m['bytes']=FILE_BYTES
    m['ple_table']={'shape':[128,PLE//72],'bytes':PLE,'row_bytes':72,'tensor_type':2}
    m['global_tensor_bytes']['per_layer_token_embd.weight']=PLE
    m['output_bytes_bound']=PLE+512*M
    return m

class IntegratedAdmissionTests(unittest.TestCase):
    def test_exact_multiline_lazy_fixture_and_full_load_block(self):
        self.assertEqual(option_values(LAZY_HELP,'--lazy-mode'),{'on','auto','off'})
        self.assertEqual(option_values(LOAD_HELP,'-lm'),{'auto','none','mmap','mlock','mmap+mlock','dio'})
        self.assertEqual(loading_modes(LOAD_HELP),['mmap','none','dio'])
        self.assertEqual(lazy_modes(LAZY_HELP),['off','auto','on'])
        self.assertIn('requires mmap',help_blocks(LAZY_HELP)['--lazy-mode']['description'])
        self.assertFalse(has('--first N\n    see --second for details\n    --second is a reference\n','--second'))
        self.assertFalse(has('--lazy-mode-extra MODE','--lazy-mode'))
        self.assertEqual(option_values('--lazy-mode MODE\n    (default: auto)\n    on is mentioned, not declared\n','--lazy-mode'),set())
        self.assertEqual(loading_modes('--load-mode MODE\n    - mmap: memory-map\n    - mlock: unsafe\n'),['mmap'])

    def test_multiline_alias_enums_and_decoys(self):
        h="""-fa,   --flash-attn MODE
    - on: enabled
    - off: disabled
    - auto: automatic
-fit,  --fit [on|off]
--cache-type-k TYPE
    allowed values: f16, q8_0,
      q4_0
--spec-type none,draft-mtp,ngram-simple
    see --spec-draft-n-max for the draft length
--spec-draft-type-k, -ctkd, --cache-type-k-draft TYPE
    allowed values: f16, q8_0
"""
        self.assertEqual(option_values(h,'--flash-attn'),{'on','off','auto'})
        self.assertEqual(option_values(h,'--fit'),{'on','off'})
        self.assertEqual(option_values(h,'--cache-type-k'),{'f16','q8_0','q4_0'})
        self.assertEqual(option_values(h,'--cache-type-k-draft'),{'f16','q8_0'})
        self.assertEqual(option_values(h,'--spec-type'),{'none','draft-mtp','ngram-simple'})
        self.assertFalse(has(h,'--spec-draft-n-max'))

    def test_supplied_diagnostic_arithmetic_and_lazy_nonlazy_chain(self):
        m=diagnostic_model(); e=memory_estimate(m,CTX,'q8_0',VERSION,HELP014)
        self.assertEqual(e['ple_lookup_heads'],16)
        with patch.dict(e,{'page_size':4096}):
            self.assertEqual(ple_active_page_span(PLE,72,4096,16,32),8*M)
            self.assertAlmostEqual(PLE/G,10.729076385498047)
            s=space(HELP014,T,m,e,100*G,None,CTX)
            self.assertEqual(s['lazy_mode'],['on','auto','off'])
            self.assertEqual(s['load_mode'],['mmap','none','dio'])
            c=norm(dict(baseline(s,T),batch=32,ubatch=32,lazy_mode='on'),T)
            lazy,why=estimate_candidate(c,m,e,CTX,100*G,None); self.assertIsNone(why)
            full,why=estimate_candidate(dict(c,lazy_mode='off'),m,e,CTX,100*G,None); self.assertIsNone(why)
            self.assertEqual(lazy['ple_active_page_bytes_estimate'],8*M)
            self.assertEqual(full['ple_active_page_bytes_estimate'],PLE)
            self.assertEqual(lazy['host_full_residency_upper_bytes'],full['host_bytes'])
            self.assertEqual(full['host_bytes']-lazy['host_bytes'],full['host_model_weight_bytes_bound']-lazy['host_model_weight_bytes_bound'])
            self.assertEqual(lazy['host_budget_bytes'],int(100*G*.91))
            cmd=build_command('/fake/server',HELP014,m,c,CTX,None,1234,'fixture')
            for flag,value in (('--load-mode','mmap'),('--lazy-mode','on'),('--batch-size','32'),('--ubatch-size','32'),('--ctx-size','524288'),('--cache-type-k','q8_0'),('--cache-type-v','q8_0')):
                self.assertEqual(cmd[cmd.index(flag)+1],value)
            self.assertIn('--no-repack',cmd)
            with tempfile.TemporaryDirectory() as d:
                p=pathlib.Path(d)/'server.log'; log=synthetic_log(e,lazy)
                p.write_text(log)
                self.assertTrue(qwen4exp_allocation_evidence(p,c,e,lazy)['verified'])
                p.write_text(log.replace('lazy read enabled','unverified mapping'))
                with self.assertRaises(RuntimeError): qwen4exp_allocation_evidence(p,c,e,lazy)
                p.write_text(log.replace('128.00 MiB','999999.00 MiB'))
                with self.assertRaises(RuntimeError): qwen4exp_allocation_evidence(p,c,e,lazy)
        # Reconstruct the reported v0.1.3 aggregate by retaining all unprovided
        # component bytes as a residual. This is diagnostic arithmetic, not
        # a claim that the complete physical model metadata were supplied.
        old_weight=math.ceil(FILE_BYTES*1.12)
        residual=REPORTED_LOW-old_weight
        self.assertEqual(old_weight+residual,REPORTED_LOW)
        new_weight=math.ceil((FILE_BYTES-PLE+8*M)*1.12)
        corrected_only_for_lazy=new_weight+residual
        self.assertGreater(corrected_only_for_lazy,REPORTED_BUDGET)
        self.assertAlmostEqual((corrected_only_for_lazy-REPORTED_BUDGET)/G,2.1915,places=3)
        self.assertEqual(old_weight+(REPORTED_CPU-old_weight),REPORTED_CPU)

    def test_capability_report_explains_excluded_values(self):
        m=diagnostic_model(); e=memory_estimate(m,CTX,'q8_0',VERSION,HELP014)
        s=space(HELP014,T,m,e,100*G,None,CTX)
        reg={x['name']:x for x in annotate_catalog(HELP014,s,m,e,None)}
        self.assertEqual({x['value'] for x in reg['load_mode']['excluded_values']},{'auto','mlock','mmap+mlock'})
        self.assertTrue(reg['gpu_layers']['exclusion_reason'])
        self.assertEqual(reg['lazy_mode']['status'],'enabled_in_search')
        self.assertEqual(reg['--fit']['status'],'fixed_runtime_control')
        self.assertEqual(reg['--mystery-mode']['status'],'discovered_unverified')

    def test_device_local_vs_unverified_ram_and_gpu_reserves(self):
        m=diagnostic_model(); e=memory_estimate(m,CTX,'q8_0',VERSION,HELP014)
        gpu={'engine_device':'Vulkan1','vram_total':64*G,'vram_used':128*M,'device_local_verified':True}
        s=space(HELP014,T,m,e,100*G,gpu,CTX)
        c=norm(dict(baseline(s,T),batch=32,ubatch=32,gpu_layers=6,cpu_moe=True,kv_offload=True,op_offload=False),T)
        a,r=estimate_candidate(c,m,e,CTX,100*G,gpu,details=True); self.assertIsNone(r)
        old,r=estimate_candidate(c,m,e,CTX,100*G,dict(gpu,device_local_verified=False),details=True); self.assertIsNone(r)
        self.assertTrue(a['device_local_accounting_verified'])
        self.assertFalse(old['device_local_accounting_verified'])
        self.assertEqual(a['vram_bytes'],old['vram_bytes'])
        self.assertEqual(old['unverified_gpu_host_duplication_bytes'],old['vram_bytes'])
        self.assertGreater(sum(a['gpu_exact_cache_payload_bytes'].values()),0)
        self.assertGreater(a['gpu_device_staging_bytes_bound'],0)
        self.assertEqual(a['gtt_growth_guard_bytes'],G)
        self.assertEqual(a['host_model_weight_bytes_bound'],old['host_model_weight_bytes_bound'])
        self.assertLess(a['host_bytes'],old['host_bytes'])
        self.assertEqual(a['host_budget_bytes'],int(100*G*.91))
        self.assertEqual(a['vram_budget_bytes'],gpu['vram_total']-gpu['vram_used']-math.ceil(.15*gpu['vram_total']))
        # Keep the actual CPU and Vulkan enumeration identity requirement.
        snap={'gpus':[dict(vendor='0x1002',driver='amdgpu',connectors=[],vram_total=8*G,vram_used=0,gtt_used=0,gtt_total=16*G,pci='0000:01:00.0')]}
        listing='Vulkan1: AMD Radeon RX 5700 XT (8192 MiB, 8000 MiB free)\n'
        self.assertFalse(detect_device(listing,snap)['device_local_verified'])
        self.assertTrue(detect_device('ggml_vulkan: 1 = AMD Radeon RX 5700 XT (RADV) | uma: 0 | rebar: 0 |\n'+listing,snap)['device_local_verified'])
        self.assertFalse(detect_device('ggml_vulkan: 1 = AMD Radeon RX 5700 XT (RADV) | uma: 1 | rebar: 0 |\n'+listing,snap)['device_local_verified'])

    def test_fused_scores_not_per_head_matrix(self):
        e=memory_estimate(diagnostic_model(),CTX,'q8_0',VERSION,HELP014)
        w=qwen4exp_graph_workspace(e,32)
        self.assertFalse(w['per_head_score_matrix_allocated'])
        self.assertEqual(w['score_output_and_copy_bytes'],4*w['pool_count_padded']*32*2)
        self.assertGreater(w['unfused_full_mask_bytes'],0)
        self.assertGreater(w['pool_reduction_norm_rotation_bytes'],0)

    def test_reference_choice_and_required_available_ram(self):
        m=diagnostic_model(); e=memory_estimate(m,CTX,'q8_0',VERSION,HELP014)
        s=space(HELP014,T,m,e,100*G,None,CTX)
        a=SimpleNamespace(context=CTX,reference_config=[],primary_reference='auto')
        full=reference_profiles(a,s,T,m,e,100*G,None)
        by={p['id']:p for p in full}
        low=by['cpu_low_memory']['allocation_estimate']['host_bytes']
        conventional=by['cpu_only']['allocation_estimate']['host_bytes']
        self.assertLess(low,conventional)
        cap=math.ceil(low/.91)+100
        refs=reference_profiles(a,s,T,m,e,cap,None)
        self.assertEqual(refs[0]['id'],'cpu_low_memory')
        self.assertIsNone(refs[0]['blocker'])
        self.assertTrue(next(p for p in refs if p['id']=='cpu_only')['blocker'])
        explicit=reference_profiles(SimpleNamespace(context=CTX,reference_config=[],primary_reference='cpu_only'),s,T,m,e,cap,None)
        self.assertEqual(explicit[0]['id'],'cpu_only')
        self.assertTrue(explicit[0]['blocker'])
        audit=plan_allocations(s,T,refs,m,e,CTX,5*G,None,74123,time.monotonic()+10,limit=80)
        need=allocation_requirement(audit,8*G)
        self.assertGreater(need['required_mem_available_bytes'],8*G)
        self.assertEqual(need['required_mem_available_bytes'],need['required_cgroup_cap_bytes']+8*G)
