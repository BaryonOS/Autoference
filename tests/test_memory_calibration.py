"""Synthetic evidence only: missing data cannot become calibrated limits."""
import unittest
from unittest.mock import patch
from memory_calibration import peaks,compare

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
