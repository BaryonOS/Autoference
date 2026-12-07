"""Release acceptance: deadline ordering and prelaunch checks (no physical inference)."""
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

import guard
from adapter import GuardClient

class DeadlineAcceptance(unittest.TestCase):
    def config(self,root):
        cfg={'unit':'test-only.service','command':['unused'],'cpus':[0],
             'memory_max':2**30,'cpu_quota':100,'deadline_mono':110.,
             'deadline_wall':1010.,'parent_pid':1,'parent_identity':'fixture',
             'gpu_pci':None}
        for k in ('status_file','log_file','telemetry_file','stop_file','cgroup_file','config_file'):
            cfg[k]=str(root/k)
        return cfg

    def test_preflight_consumes_remaining_budget_no_launch(self):
        with tempfile.TemporaryDirectory() as d:
            cfg=self.config(Path(d)); launch=Mock()
            with patch('guard.time.time',return_value=1000.):
                out=guard.supervise(cfg,launch=launch,telemetry=lambda:{},
                    check=lambda *a,**k:None,clock=Mock(side_effect=[100.,109.]),
                    check_processes=False)
            launch.assert_not_called()
            self.assertEqual(out['state'],'timeout')
            self.assertTrue(out['cleanup_confirmed'])

    def test_late_stop_cannot_qualify_timeout(self):
        with tempfile.TemporaryDirectory() as d:
            cfg=self.config(Path(d)); proc=Mock()
            def launch():
                Path(cfg['stop_file']).touch()
                return proc
            with patch('guard.time.time',return_value=1000.),patch('guard.identity',return_value='fixture'),patch('guard.group_stop'):
                out=guard.supervise(cfg,launch=launch,telemetry=lambda:{},
                    check=lambda *a,**k:None,stopper=lambda _:True,
                    clock=Mock(side_effect=[100.,101.,110.]),check_processes=False)
            self.assertEqual(out['state'],'timeout')
            self.assertTrue(out['cleanup_confirmed'])

    def test_wall_endpoint_limits_systemd_fallback(self):
        with tempfile.TemporaryDirectory() as d:
            cfg=self.config(Path(d)); cfg['deadline_wall']=1004.
            proc=Mock(); popen=Mock(return_value=proc)
            with patch('guard.time.time',return_value=1000.),patch('guard.identity',return_value='fixture'),patch('guard.group_stop'),patch('guard.subprocess.Popen',popen):
                out=guard.supervise(cfg,telemetry=lambda:{},check=lambda *a,**k:None,
                    stopper=lambda _:True,clock=Mock(side_effect=[100.,101.,110.]),
                    check_processes=False)
            self.assertIn('--property=RuntimeMaxSec=4s',popen.call_args.args[0])
            self.assertEqual(out['state'],'timeout')

    def test_client_rejects_expired_wall_endpoint(self):
        with tempfile.TemporaryDirectory() as d:
            client=GuardClient(Path(d)/'guard',['unused'],[0],2**30,time.monotonic()+120,time.time()-1)
            client.proc=Mock(); client.proc.poll.return_value=None; client.ready=True
            with patch.object(client,'state',return_value={'state':'running','unit':client.cfg['unit'],'updated':time.time()}):
                with self.assertRaises(TimeoutError): client.assert_running()

if __name__=='__main__': unittest.main()
