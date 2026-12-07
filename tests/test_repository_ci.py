"""Exercise the real CPU-topology safety refusal without loading a model."""
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import unittest

from test_autotuner import fixture_gguf

ROOT = pathlib.Path(__file__).resolve().parents[1]


class RepositorySafetyTests(unittest.TestCase):
    def test_plan_rejects_insufficient_physical_cores(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            model = root / 'fixture.gguf'
            fixture_gguf(model)
            binary = root / 'fake-llama-server'
            marker = root / 'server-started'
            binary.write_text('#!/bin/sh\ntouch "$(dirname "$0")/server-started"\nexit 97\n')
            binary.chmod(0o700)
            output = root / 'out'
            # Restrict only the child process. Do not change the runner's affinity
            # or replace any production hardware/safety code.
            launcher = ('import os,sys; '
                        'os.sched_setaffinity(0,{min(os.sched_getaffinity(0))}); '
                        'os.execv(sys.executable,[sys.executable,*sys.argv[1:]])')
            command = [sys.executable, '-c', launcher, str(ROOT / 'autotune.py'),
                       'plan-only', '--server', str(binary), '--model', str(model),
                       '--output', str(output), '--cpu-only']
            result = subprocess.run(command, capture_output=True, text=True, timeout=30,
                                    env=dict(os.environ, HOME=str(root)))
            self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
            runs = [p for p in output.iterdir() if p.is_dir()]
            self.assertEqual(len(runs), 1)
            manifest = json.loads((runs[0] / 'manifest.json').read_text())
            self.assertEqual(manifest['status'], 'blocked')
            self.assertEqual(manifest['context'], 524288)
            self.assertIn('Minder dan 3 toegankelijke fysieke cores', manifest['reason'])
            self.assertTrue((runs[0] / 'report.md').exists())
            self.assertFalse(marker.exists(), 'Server must not be executed after refusal')
            self.assertFalse(list(output.rglob('*.sqlite3')))
