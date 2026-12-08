"""Synthetic evidence only: missing data cannot become calibrated limits."""
import unittest
from unittest.mock import patch
from memory_calibration import peaks,compare,admission_summary

class CalibrationTests(unittest.TestCase):
    def test_peak_is_not_last_sample_and_categories_overlap(self):
        p=peaks([{'owned_cgroup_memory':{'current':100,'anon':60,'file':40,'file_mapped':30}},
                 {'owned_cgroup_memory':{'current':80,'anon':70}}])
        self.assertEqual(p['cgroup_sampled_peak_bytes']['current'],100)
        self.assertEqual(p['cgroup_sampled_peak_bytes']['anon'],70)
        self.assertEqual(p['cgroup_sampled_peak_bytes']['file_mapped'],30)
        self.assertIsNone(p['cgroup_sampled_peak_bytes']['kernel'])

    def test_cpu_telemetry_never_establishes_gpu_or_mtp_envelope(self):
        row={'id':1,'status':'ok','config':{'gpu_layers':0},'data':{
            'allocation_estimate':{'host_bytes':120},'guard':{'peak':{'max_cgroup_memory':100,'max_vram_used':999}}}}
        with patch('memory_calibration.valid_screen_observation',return_value=True):
            r=compare(row,[{'owned_cgroup_memory':{'current':100},'gpus':[{'pci':'x','vram_used':50}]}],'x')
        self.assertEqual(r['sampled_cgroup_minus_estimated_host_bytes'],-20)
        self.assertIsNone(r['observed']['mapped_gpu_sampled_device_total_peak_bytes']['vram_used'])
        self.assertIsNone(r['watchdog_recorded_peak_bytes']['max_vram_used'])
        self.assertFalse(r['mtp'])

    def test_missing_or_unverified_telemetry_cannot_create_residual(self):
        row={'id':1,'status':'unsafe','config':{},'data':{'allocation_estimate':{'host_bytes':120},
             'guard':{'peak':{'max_cgroup_memory':100}}}}
        self.assertIsNone(compare(row,[])['sampled_cgroup_minus_estimated_host_bytes'])
        self.assertIsNone(compare(row,[{'owned_cgroup_memory':{'current':100}}])['sampled_cgroup_minus_estimated_host_bytes'])

    def test_only_exact_mapped_gpu_is_reported(self):
        p=peaks([{'gpus':[{'pci':'a','vram_used':100},{'pci':'b','vram_used':999,'gtt_used':20}]}],'a')
        self.assertEqual(p['mapped_gpu_sampled_device_total_peak_bytes']['vram_used'],100)
        self.assertIsNone(p['mapped_gpu_sampled_device_total_peak_bytes']['gtt_used'])

    def test_verified_nested_runtime_cache_evidence_and_temperature(self):
        row={'id':1,'status':'ok','config':{'gpu_layers':0},'data':{
            'evidence':{'qwen4exp_allocations':{'verified':True,'caches':{'target_regular':
                {'k_bytes':10,'v_bytes':20,'host_buffer_bytes':30,'gpu_buffer_bytes':0}},
                'recurrent_host_buffer_bytes':7,'recurrent_gpu_buffer_bytes':0,
                'compute_allocations':[{'host_bytes':60,'device_bytes':0}]}}}}
        with patch('memory_calibration.valid_screen_observation',return_value=True):
            result=compare(row,[{'gpus':[{'pci':'0000:01:00.0','vram_used':99}],
                'temps':{'amdgpu|/sys/devices/0000:01:00.0|edge':40}}],'0000:01:00.0')
        self.assertEqual(result['verified_logged_cache_buffer_bytes']['target_regular']['host_buffer_bytes'],30)
        self.assertEqual(result['verified_logged_cache_buffer_bytes']['recurrent']['host_buffer_bytes'],7)
        self.assertEqual(result['verified_logged_cache_buffer_bytes']['compute_allocations'][0]['host_bytes'],60)
        self.assertEqual(result['observed']['counts']['mapped_gpu_temperature'],1)
        self.assertEqual(result['observed']['mapped_gpu_sampled_max_temperature_c'],40)
        self.assertIsNone(result['observed']['mapped_gpu_sampled_device_total_peak_bytes']['vram_used'])

    def test_static_audit_keeps_mtp_and_gpu_separate(self):
        def candidate(gpu,mtp,host,vram,admitted):
            return {'config':{'gpu_layers':gpu,'speculative':'draft-mtp' if mtp else 'none'},
                    'admissible':admitted,'allocation':{'host_bytes':host,'host_budget_bytes':100,
                     'vram_bytes':vram,'vram_budget_bytes':20},'reason':'fixture'}
        out=admission_summary({'candidates':[candidate(0,False,90,0,True),
            candidate(0,True,110,0,False),candidate(1,False,108,22,False),
            candidate(1,False,101,21,False)]})['groups']
        self.assertEqual(out['cpu_no_mtp']['admitted'],1)
        self.assertEqual(out['cpu_mtp']['nearest_blocked']['host_excess_bytes'],10)
        self.assertEqual(out['gpu_no_mtp']['nearest_blocked']['vram_excess_bytes'],1)
        self.assertNotIn('gpu_mtp',out)
