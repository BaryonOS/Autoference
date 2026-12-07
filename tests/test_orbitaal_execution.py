import argparse
import json
import os
from pathlib import Path
import tempfile
import time
import unittest
from unittest.mock import patch

import autotune
from orbitaal_tui.execution import Controller, Request, OwnedWorker, Plan, parse_minutes, engine_modes
from orbitaal_tui.transport import SnapshotDashboard, read_frame, atomic_frame, SCHEMA, MAX_FRAME, cpu_percent

class TestExecution(unittest.TestCase):
    def test_duration_and_exact_command(self):
        self.assertEqual(parse_minutes("2d"),2880)
        self.assertEqual(parse_minutes("4h"),240)
        for value in ("0","nan","-1","1e9999",""):
            with self.assertRaises(ValueError): parse_minutes(value)
        r=Request(Path("/bin/echo"),Path("/tmp/model.gguf"),Path("/tmp/out"),524288,"f16","resume",10,
                  "2030-01-01T10:00:00+01:00",reference="cpu_only",resume_run="run-1")
        args=r.args()
        for flag,value in (("--context","524288"),("--kv-cache","f16"),("--resume-run","run-1"),("--primary-reference","cpu_only")):
            self.assertEqual(args[args.index(flag)+1],value)
        self.assertNotIn("--resume-run",r.args(inspection=True))
        self.assertEqual(r.args(inspection=True)[0],"plan-only")
        self.assertEqual(r.args()[0],"resume")
        if "long" in engine_modes():
            long=Request(Path("/bin/echo"),Path("/tmp/m"),Path("/tmp/o"),524288,"q8_0","long",2880)
            self.assertGreater(long.verify_budget(),86400)
        else:
            with self.assertRaises(ValueError):
                Request(Path("/bin/echo"),Path("/tmp/m"),Path("/tmp/o"),524288,"q8_0","long",2880).verify_budget()

    def test_authorization_and_cancel(self):
        class Fake:
            def __init__(self,args):
                self.args=args; self.snapshot=None; self.notes=(); self.stop_requested=False
            def cancel(self):
                if self.stop_requested:return False
                self.stop_requested=True;return True
            def update(self):return None
        with tempfile.TemporaryDirectory() as d:
            r=Request(Path("/bin/echo"),Path(d)/"model",Path(d),524288,"q8_0","quick",10)
            c=Controller(Fake)
            plan=Plan(r,Path(d)/"manifest.json",None,{})
            with self.assertRaises(RuntimeError): c.authorize(plan,"AUTHORIZE")
            c.plan=plan
            with self.assertRaises(ValueError): c.authorize(plan,"yes")
            self.assertFalse(c.active)
            c.plan=Plan(r,plan.manifest,"blocked",{})
            with self.assertRaises(RuntimeError): c.authorize(c.plan,"AUTHORIZE")
            c.plan=plan;c.authorize(plan,"AUTHORIZE")
            self.assertEqual(c.worker.args[0],"quick");self.assertIsNone(c.plan)
            with self.assertRaises(RuntimeError): c.authorize(plan,"AUTHORIZE")
            self.assertTrue(c.cancel());self.assertFalse(c.cancel())

    def test_snapshot_bounds_and_unverified_result(self):
        with tempfile.TemporaryDirectory() as d:
            path=Path(d)/"snapshot.json"
            dash=SnapshotDashboard(time.monotonic(),None,path,"session",{"mode":"plan-only"})
            for i in range(100): dash.publish("note",{"message":str(i)})
            dash.publish("result",{"id":1,"status":"ok","guard_valid":False,"metrics":{"gen":10,"prefill":10}})
            dash._frame()
            frame=read_frame(path,"session")
            self.assertEqual(frame["schema"],SCHEMA)
            self.assertEqual(len(frame["history"]),64)
            self.assertEqual(frame["state"]["counts"]["ok_unverified"],1)
            self.assertFalse(frame["state"]["best"])
            self.assertIsNone(frame["authorized_seconds"])
            self.assertIsNone(read_frame(path,"wrong"))
            self.assertIsNone(read_frame(path,"session",frame["sequence"]))
            path.write_bytes(b"x"*(MAX_FRAME+1))
            self.assertIsNone(read_frame(path,"session"))
            self.assertEqual(cpu_percent((10,5),(20,10)),50)
            self.assertIsNone(cpu_percent((20,10),(10,5)))

    def test_actual_plan_only_worker_no_inference(self):
        from test_autotuner import fixture_gguf, HELP
        from hardware import topology
        try: topology()
        except RuntimeError as exc: self.skipTest(str(exc))
        with tempfile.TemporaryDirectory() as d:
            root=Path(d);model=root/"Qwen4-35B-A3B-Q4_K_M.gguf";fixture_gguf(model)
            binary=root/"fake-llama-server"
            binary.write_text('#!/bin/sh\nif [ "$1" = "--help" ]; then cat <<\'EOF\'\n'+HELP+'EOF\nelif [ "$1" = "--version" ]; then echo fixture-v1; else exit 97; fi\n')
            binary.chmod(0o700)
            r=Request(binary,model,root/"out",524288,"q8_0","quick",10,cpu_only=True)
            worker=OwnedWorker(r.args(inspection=True),env=dict(os.environ,HOME=d))
            try:
                until=time.monotonic()+35
                while worker.update() is None and time.monotonic()<until:time.sleep(.05)
                self.assertEqual(worker.process.poll(),0,tuple(worker.notes))
                worker.close_finished()
                self.assertEqual(worker.snapshot["state"]["session_end"]["status"],"plan_only")
                manifests=list((root/"out").glob("*/manifest.json"))
                self.assertEqual(len(manifests),1)
                m=json.loads(manifests[0].read_text())
                self.assertEqual(m["presentation"]["mode"],"orbitaal")
                self.assertEqual(m["presentation"]["refresh_seconds"],3.)
                self.assertEqual(m["context"],524288)
                self.assertFalse((root/"out"/"experiments.sqlite3").exists())
            finally:
                if worker.process.poll() is None:
                    worker.cancel()
                    worker.process.wait(timeout=15)
                if worker.private is not None:worker.close_finished()
