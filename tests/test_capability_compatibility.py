"""Confirmed CPU reference schema regression and no-op projection."""
import copy
import unittest
from catalog import space,baseline,norm,project_configuration,CPU_NEUTRAL_GPU_FIELDS,key
from adapter import build_command
from autotune import reference_profiles,reviewed_unsafe_keys
from test_v011 import H,T
from test_qwen4exp import fixture,VERSION,CTX
from gguf import memory_estimate
from hardware import G
from types import SimpleNamespace
from tempfile import TemporaryDirectory
from pathlib import Path
import json

class CapabilityProjectionTests(unittest.TestCase):
    def setUp(self):
        self.model=fixture()
        self.est=memory_estimate(self.model,CTX,'q8_0',VERSION,H)
        self.gpu={'engine_device':'Vulkan1','vram_total':8*G,'vram_used':0}
        self.full=space(H,T,self.model,self.est,100*G,self.gpu,CTX)
        self.cpu=space(H,T,self.model,self.est,100*G,None,CTX)
        self.reference=norm(baseline(self.full,T),T)
        self.legacy={k:v for k,v in self.reference.items() if k not in CPU_NEUTRAL_GPU_FIELDS}
    def test_exact_four_fields_stable_after_gpu_disappears(self):
        self.assertEqual(set(self.full),set(self.cpu))
        self.assertEqual({k:self.reference[k] for k in CPU_NEUTRAL_GPU_FIELDS},CPU_NEUTRAL_GPU_FIELDS)
        for k,v in CPU_NEUTRAL_GPU_FIELDS.items(): self.assertEqual(self.cpu[k],[v])
        with TemporaryDirectory() as d:
            p=Path(d)/'reference.json'; p.write_text(json.dumps(self.reference))
            a=SimpleNamespace(context=CTX,reference_config=[p],primary_reference='user_1')
            before=reference_profiles(a,self.full,T,self.model,self.est,100*G,self.gpu)
            after=reference_profiles(a,self.cpu,T,self.model,self.est,100*G,None)
            self.assertEqual(before[0]['config'],after[0]['config'])
            self.assertEqual(after[0]['original_config'],self.reference)
            self.assertEqual(after[0]['configuration_projection']['changes'],[])
            self.assertEqual(json.loads(p.read_text()),self.reference)
    def test_projection_preserves_actual_runtime_arguments(self):
        old=copy.deepcopy(self.legacy)
        view,audit=project_configuration(old,self.cpu,T)
        self.assertEqual(view,self.reference)
        self.assertEqual(set(audit['missing']),set(CPU_NEUTRAL_GPU_FIELDS))
        self.assertEqual(old,self.legacy)
        self.model['path']='/fixture/model.gguf'
        def cmd(c): return build_command('/fixture/server',H,self.model,c,CTX,None,1234,'fixture',VERSION)
        self.assertEqual(cmd(old),cmd(view))
        # Also cover a schema without those four fields, as seen in the
        # actual v0.1.9 failed execution.
        reduced={k:v for k,v in self.cpu.items() if k not in CPU_NEUTRAL_GPU_FIELDS}
        # Preserve numeric domains of unrelated parameters.
        from catalog import NumericSpace,numeric_bounds
        reduced=NumericSpace(reduced,{k:v for k,v in numeric_bounds(self.cpu).items() if k in reduced})
        view,audit=project_configuration(self.reference,reduced,T)
        self.assertEqual(set(audit['additional']),set(CPU_NEUTRAL_GPU_FIELDS))
        self.assertEqual(view,self.legacy)
        self.assertEqual(cmd(view),cmd(self.reference))
    def test_unknown_active_and_hybrid_fields_cannot_be_projected(self):
        for config in (dict(self.legacy,unknown=False),dict(self.legacy,cpu_moe=True),
                       dict(self.legacy,n_cpu_moe=1),dict(self.legacy,host_buffer=False),
                       dict(self.legacy,moe_cache=128),dict(self.legacy,cpu_moe=0),
                       dict(self.legacy,gpu_layers=1)):
            with self.assertRaises(RuntimeError): project_configuration(config,self.cpu,T)
        hybrid=norm(dict(self.reference,gpu_layers=1),T)
        self.assertEqual(project_configuration(hybrid,self.full,T)[0],hybrid)
        with self.assertRaises(RuntimeError): project_configuration(hybrid,self.cpu,T)
        mtp=norm(dict(self.legacy,speculative='draft-mtp',draft_max=2),T)
        self.assertEqual(project_configuration(mtp,self.cpu,T)[0]['draft_max'],2)
        del mtp['draft_max']
        with self.assertRaises(RuntimeError): project_configuration(mtp,self.cpu,T)
    def test_equivalent_legacy_veto_survives_projection(self):
        row={'run_id':'older','id':7,'signature':'old','status':'unsafe','config':self.legacy,
             'key':key(self.legacy),'data':{'config':self.legacy}}
        from unittest.mock import patch
        with patch('autotune.hypothesis',return_value=None):
            vetoes=reviewed_unsafe_keys([row],'new',self.cpu,self.reference,T,Path('/unused'),{})
        self.assertIn(key(self.legacy),vetoes)
        self.assertIn(key(self.reference),vetoes)
