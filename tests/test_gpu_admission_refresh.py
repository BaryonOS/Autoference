"""GPU discovery and boundary re-admission with synthetic telemetry only."""
import copy
import unittest
from unittest.mock import patch
from tempfile import TemporaryDirectory
from pathlib import Path
from types import SimpleNamespace
import json
from adapter import discover_device
from autotune import gpu_admission,Runner,record_gpu_admission
from hardware import G
from test_v011 import H,T

LISTING='ggml_vulkan: 1 = AMD Radeon RX 5700 XT (RADV) | uma: 0 | rebar: 0 |\nVulkan1: AMD Radeon RX 5700 XT (8192 MiB, 8000 MiB free)'
PCI='0000:01:00.0'
def telemetry():
    return {'mem_total':64*G,'mem_available':55*G,'swap_in':0,'swap_out':0,
        'temps':{'k10temp|cpu|Tctl':50,'amdgpu|'+PCI+'|edge':45},
        'memory_psi':{'full':0,'some':0},'io_psi':{'full':0},
        'gpus':[{'pci':PCI,'vendor':'0x1002','device':'0x731f','driver':'amdgpu',
                 'vram_total':8*G,'vram_used':128*1024**2,'gtt_total':16*G,'gtt_used':0,
                 'busy':0,'connectors':[],'link_width':'16','link_speed':'16 GT/s'}]}

class GPUAdmissionTests(unittest.TestCase):
    def test_discovered_mapping_survives_transient_rejection(self):
        snap=telemetry(); snap['gpus'][0]['busy']=30
        mapped,diag=discover_device(LISTING,snap)
        self.assertIsNotNone(mapped); self.assertEqual(diag['reason'],'mapped')
        self.assertIn('rust',gpu_admission(mapped,snap)[1])
        snap['gpus'][0]['busy']=0
        self.assertIsNotNone(gpu_admission(mapped,snap)[0])
        del snap['temps']['amdgpu|'+PCI+'|edge']
        self.assertIn('temperatuursensor',gpu_admission(mapped,snap)[1])
        snap=telemetry(); snap['gpus'][0]['vram_used']=7*G
        self.assertIn('VRAM',gpu_admission(mapped,snap)[1])
        snap=telemetry(); snap['gpus'][0]['gtt_used']=None
        self.assertIn('gtt_used',gpu_admission(mapped,snap)[1])
        snap=telemetry(); snap['gpus'][0]['connectors']=['DP-1']
        self.assertIn('display',gpu_admission(mapped,snap)[1])
        snap=telemetry(); snap['gpus'][0]['device']='changed'
        self.assertIn('identity',gpu_admission(mapped,snap)[1])
        self.assertIsNone(discover_device(LISTING+'\nVulkan2: AMD Radeon RX 5700 XT (8192 MiB)',telemetry())[0])

    def test_boundary_refresh_revalidates_runtime_and_device_before_admission(self):
        import time
        with TemporaryDirectory() as d:
            root=Path(d); snap=telemetry(); mapped,_=discover_device(LISTING,snap)
            manifest={'discovered_gpu':mapped,'server_sha256':'hash','server_version':'version'}
            runner=Runner(SimpleNamespace(context=524288,extra_reserve_gib=0),root,None,'r','sig',
                manifest,'binary',H,{},T,None,{},time.monotonic()+300,time.time()+300)
            record_gpu_admission(manifest,root,mapped,None,'GPU temporarily busy','initial')
            with patch('autotune.snapshot',return_value=snap),patch('autotune.unchanged'),patch('autotune.active_processes',return_value=[]),patch('autotune.filehash',return_value='hash'),patch('autotune.probe',side_effect=[H,'version',LISTING]) as probe:
                self.assertTrue(runner.refresh_gpu(force=True))
                self.assertEqual(probe.call_count,3)
                self.assertIsNotNone(runner.gpu)
            busy=copy.deepcopy(snap); busy['gpus'][0]['busy']=50
            with patch('autotune.snapshot',return_value=busy):
                self.assertTrue(runner.refresh_gpu())
            self.assertIsNone(runner.gpu)
            with patch('autotune.snapshot',return_value=snap),patch('autotune.unchanged'),patch('autotune.active_processes',return_value=[]),patch('autotune.filehash',return_value='changed'):
                self.assertFalse(runner.refresh_gpu(force=True))
            self.assertIsNone(runner.gpu)
            self.assertIn('binary identity changed',manifest['gpu_admission_current']['reason'])
            with patch('autotune.snapshot',return_value=snap),patch('autotune.unchanged'),patch('autotune.active_processes',return_value=[]),patch('autotune.filehash',return_value='hash'),patch('autotune.probe',side_effect=[H,'version',LISTING]):
                self.assertTrue(runner.refresh_gpu(force=True))
            states=[json.loads(line) for line in (root/'capability-transitions.jsonl').read_text().splitlines()]
            self.assertEqual([x['admitted'] for x in states],[False,True,False,False,True])
            self.assertEqual(states[2]['observed']['devices'][0]['busy'],50)

    def test_no_mapping_does_not_authorize_unverified_new_device(self):
        import time
        runner=Runner(SimpleNamespace(),Path('/unused'),None,'r','sig',{},'binary',H,{},T,None,{},
                      time.monotonic()+300,time.time()+300)
        with patch('autotune.probe') as probe:
            self.assertFalse(runner.refresh_gpu(force=True))
        probe.assert_not_called()
        self.assertIsNone(runner.gpu)
