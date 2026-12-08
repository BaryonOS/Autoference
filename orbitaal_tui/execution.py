"""Immutable request, static inspection, explicit authorization, owned-child lifecycle."""
from dataclasses import dataclass, replace
from itertools import islice
import argparse
import collections
import json
import math
import os
from pathlib import Path
import re
import secrets
import subprocess
import sys
import tempfile
import threading
import time

from .core import safe_text
from .transport import read_frame

MODES=(("quick","Quick functional validation"),("initial","Initial exploration"),
       ("extended","Extended adaptive research"),("long","Long investigation"),
       ("custom","Custom authorized budget"),("resume","Resume compatible research"))
MAX_MANIFEST=16*1024*1024
ROOT=Path(__file__).resolve().parents[1]

def engine_modes():
    import autotune
    if getattr(autotune,"VERSION",None)=="0.1.8":
        return {"quick","adaptive","resume"}
    if hasattr(autotune,"research"):
        return {m for m,_ in MODES}|{"adaptive"}
    return set()

def named_resume_supported():
    import autotune
    return hasattr(autotune,"research")

def campaign_resume_supported():
    import autotune
    return hasattr(autotune,"campaigns")

def parse_minutes(value):
    # Unit parsing only. The engine is the authority on admissible budgets.
    match=re.fullmatch(r"(\d+(?:\.\d+)?)([mhd]?)",value.strip().lower())
    if not match: raise ValueError("Enter a positive duration such as 30m, 4h or 2d.")
    result=float(match[1])*{"":1,"m":1,"h":60,"d":1440}[match[2]]
    if not math.isfinite(result) or not math.isfinite(result*60) or result<=0:
        raise ValueError("Duration must be positive and finite")
    return result

@dataclass(frozen=True)
class Request:
    server: Path
    model: Path
    output: Path
    context: int
    kv: str
    mode: str
    minutes: float
    deadline: str|None=None
    reference: str="auto"
    cpu_only: bool=False
    extra_reserve_gib: float=0
    resume_run: str|None=None
    resume_campaign: str|None=None
    optimizer: str="auto"
    seed: int=74123

    @classmethod
    def from_fields(cls,*,server,model,output,context,kv,mode,minutes,deadline="",
                    cpu_only=False,extra_reserve_gib="0",resume_run="",resume_campaign="",
                    optimizer="auto",seed="74123"):
        import autotune
        if mode not in engine_modes():
            raise ValueError("This installed engine does not expose the selected mode. Update the engine; no alternate mode selected.")
        if not str(server).strip() or not str(model).strip(): raise ValueError("Select both an engine executable and a GGUF file")
        s=autotune.path_server(argparse.Namespace(server=Path(server).expanduser()))
        m=Path(model).expanduser().resolve(strict=True)
        if not m.is_file(): raise ValueError("Selected model is not a file")
        if not str(output).strip(): raise ValueError("Select a local results directory")
        if kv not in {"q8_0","f16"} or optimizer not in {"auto","fallback"}: raise ValueError("Unsupported precision or optimizer")
        cutoff=autotune.absolute_cutoff(deadline.strip() or None,time.time())
        rr=resume_run.strip() or None; rc=resume_campaign.strip() or None
        if rr and rc: raise ValueError("Choose one resume source, not both")
        if (rr or rc) and mode!="resume": raise ValueError("Resume source requires resume mode")
        if rr and not named_resume_supported(): raise ValueError("Named-run resume is unavailable in this engine")
        if rc and not campaign_resume_supported(): raise ValueError("Campaign resume is unavailable in this engine")
        request=cls(s,m,Path(output).expanduser().resolve(),int(context),kv,mode,
                    parse_minutes(minutes),cutoff.isoformat() if cutoff else None,
                    cpu_only=bool(cpu_only),extra_reserve_gib=float(extra_reserve_gib),
                    resume_run=rr,resume_campaign=rc,optimizer=optimizer,seed=int(seed))
        request.verify_budget()
        return request

    def verify_budget(self):
        import autotune
        # Re-evaluate the exact engine constraints before inspection and again
        # before physical launch. No silent reduction, cap or deadline rollover.
        if self.mode not in engine_modes(): raise ValueError("Selected research mode is unavailable")
        start,end,wall,_,_=autotune.budget(argparse.Namespace(
            mode=self.mode,minutes=self.minutes,deadline=self.deadline,
            context=self.context,extra_reserve_gib=self.extra_reserve_gib))
        remaining=min(end-start,wall-time.time())
        if remaining<autotune.MIN_SESSION_SECONDS:
            raise ValueError("Insufficient authorized time for existing isolation, reference and cleanup requirements")
        return remaining

    def args(self,inspection=False,output=None):
        result=["plan-only" if inspection else self.mode,"--server",str(self.server),
                "--model",str(self.model),"--output",str(output or self.output),
                "--context",str(self.context),"--kv-cache",self.kv,"--minutes",str(self.minutes),
                "--seed",str(self.seed),"--optimizer",self.optimizer,
                "--extra-reserve-gib",str(self.extra_reserve_gib),"--primary-reference",self.reference]
        if self.deadline: result+=["--deadline",self.deadline]
        if self.cpu_only: result.append("--cpu-only")
        if not inspection:
            if self.resume_run: result+=["--resume-run",self.resume_run]
            if self.resume_campaign: result+=["--resume-campaign",self.resume_campaign]
        return result

    def summary(self):
        return "\n".join((f"Engine: {self.server}",f"Model: {self.model}",f"Context capacity: {self.context:,}",
                         f"KV precision: {self.kv}",f"Mode: {self.mode}",f"Authorized duration: {self.minutes:g} min",
                         f"Absolute stop: {self.deadline or 'none'}",f"Primary reference: {self.reference}",
                         f"CPU only: {self.cpu_only}",f"Extra RAM reserve: {self.extra_reserve_gib:g} GiB",
                         f"Optimizer: {self.optimizer}; seed: {self.seed}",f"Output: {self.output}",
                         f"Resume run: {self.resume_run or 'not selected'}",
                         f"Resume campaign: {self.resume_campaign or 'not selected'}",
                         ("Resume source: all compatible local observations (explicit opt-in)" if self.mode=="resume" and not (self.resume_run or self.resume_campaign) else "Resume scope: selected source or fresh session"),
                         "Compatibility is checked by the engine; static admission is not a safety guarantee."))

@dataclass(frozen=True)
class Plan:
    request: Request
    manifest: Path
    blocker: str|None
    evidence: dict

def inspect_manifest(request,directory):
    import autotune
    paths=list(islice(directory.glob("*/manifest.json"),2))
    if len(paths)!=1: raise RuntimeError("Inspection did not produce exactly one manifest")
    with paths[0].open("rb") as handle:
        raw=handle.read(MAX_MANIFEST+1)
    if len(raw)>MAX_MANIFEST: raise RuntimeError("Inspection manifest too large; inspect the original report")
    manifest=json.loads(raw)
    if not isinstance(manifest,dict): raise RuntimeError("Invalid inspection manifest")
    if manifest.get("context")!=request.context or manifest.get("kv_cache")!=request.kv:
        raise RuntimeError("Inspection protocol identity differs from the requested protocol")
    if Path(str(manifest.get("server",""))).resolve()!=request.server or Path(str(manifest.get("model",{}).get("path",""))).resolve()!=request.model:
        raise RuntimeError("Inspection engine or model identity differs from the request")
    blocker=autotune.guided_plan_blocker(manifest)
    primary=next((x for x in manifest.get("references",[]) if x.get("primary")),None)
    if not blocker and (not primary or not isinstance(primary.get("id"),str)):
        blocker="No explicitly identified primary reference"
    frozen=replace(request,reference=primary["id"]) if primary and primary.get("id") else request
    evidence={k:manifest.get(k) for k in ("status","version","server_version","allocation_plan","allocation_requirement",
                                          "baseline_allocation_estimate","memory_estimate","preflight_blocker",
                                          "baseline_blocker","safe_gpu","context_warning")}
    return Plan(frozen,paths[0],str(blocker) if blocker else None,evidence)

class OwnedWorker:
    """The UI owns only this child/control pipe, never the watchdog or server."""
    def __init__(self,engine_args,*,env=None):
        self.private=tempfile.TemporaryDirectory(prefix="autoference-orbitaal-")
        self.path=Path(self.private.name)/"snapshot.json"
        self.session=secrets.token_hex(16)
        self.snapshot=None; self.stop_requested=False
        self.notes=()
        cmd=[sys.executable,"-m","orbitaal_tui.worker","--snapshot",str(self.path),"--session",self.session,"--",*engine_args]
        try:
            self.process=subprocess.Popen(cmd,cwd=ROOT,env=env,stdin=subprocess.PIPE,stdout=subprocess.PIPE,
                                          stderr=subprocess.STDOUT,start_new_session=True,bufsize=0)
        except BaseException:
            self.private.cleanup(); raise
        self.reader=threading.Thread(target=self._drain,name="orbitaal-worker-output",daemon=True)
        self.reader.start()

    def _drain(self):
        try:
            while True:
                chunk=self.process.stdout.read(4096)
                if not chunk: break
                for line in chunk.decode("utf-8",errors="replace").splitlines():
                    self.notes=(self.notes+(safe_text(line,500),))[-64:]
        except (OSError,ValueError): pass
        finally:
            self.process.stdout.close()

    def update(self):
        previous=self.snapshot["sequence"] if self.snapshot else -1
        frame=read_frame(self.path,self.session,previous)
        if frame is not None: self.snapshot=frame
        return self.process.poll()

    def cancel(self):
        if self.process.poll() is not None or self.stop_requested: return False
        self.stop_requested=True
        # EOF requests controlled interruption even if the UI itself exits.
        # Never kill a process group, escalate, or bypass guard cleanup.
        try: self.process.stdin.close()
        except OSError: pass
        return True

    def close_finished(self):
        if self.process.poll() is None: raise RuntimeError("Cannot dispose of an active worker")
        self.update()
        if not self.process.stdin.closed: self.process.stdin.close()
        self.reader.join(timeout=.25)
        self.private.cleanup()

class Controller:
    """One inspected immutable request, one explicit launch authorization."""
    def __init__(self,worker_factory=OwnedWorker):
        self.worker_factory=worker_factory
        self.worker=None; self.kind=None; self.request=None; self.plan=None
        self.plan_directory=None; self.snapshot=None; self.notes=(); self.exit_code=None
        self.message="No owned research session"
        self.terminal_status=None

    @property
    def active(self):
        return self.worker is not None

    def inspect(self,request):
        if self.active: raise RuntimeError("An owned inspection or research session is active")
        request.verify_budget()
        self.plan=None; self.request=request; self.snapshot=None; self.exit_code=None; self.terminal_status=None
        request.output.mkdir(mode=0o700,parents=True,exist_ok=True)
        self.plan_directory=Path(tempfile.mkdtemp(prefix="guided-plan-",dir=request.output))
        self.worker=self.worker_factory(request.args(inspection=True,output=self.plan_directory))
        self.kind="inspection"
        self.message="Static inspection only; no model inference authorized"

    def authorize(self,plan,confirmation):
        if self.active or plan is None or plan is not self.plan or plan.blocker:
            raise RuntimeError("A successful, current, owned static inspection is required")
        if confirmation!="AUTHORIZE":
            raise ValueError("Type AUTHORIZE to start physical execution")
        plan.request.verify_budget()
        self.worker=self.worker_factory(plan.request.args())
        self.request=plan.request; self.plan=None; self.snapshot=None; self.notes=()
        self.exit_code=None; self.terminal_status=None; self.kind="research"
        self.message="Authorized worker started; independent live safety checks remain binding"

    def cancel(self):
        if self.active and self.worker.cancel():
            self.message="Stop requested; waiting for the owned worker and independent cleanup"
            return True
        return False

    def update(self):
        if not self.active: return None
        worker=self.worker
        code=worker.update()
        self.snapshot=worker.snapshot
        self.notes=tuple(worker.notes)
        if code is None: return None
        worker.close_finished()
        self.snapshot=worker.snapshot; self.notes=tuple(worker.notes)
        self.exit_code=code; self.worker=None
        ended=(self.snapshot or {}).get("state",{}).get("session_end") or {}
        self.terminal_status=ended.get("status")
        if self.kind=="inspection":
            if code!=0 or worker.stop_requested:
                self.message=f"Inspection stopped or failed (exit {code}); no physical authorization"
                self.plan=None
            else:
                try:
                    self.plan=inspect_manifest(self.request,self.plan_directory)
                    self.message=("Static inspection blocked: "+self.plan.blocker if self.plan.blocker else
                                  "Static inspection passed; explicit physical authorization required")
                except (RuntimeError,OSError,ValueError,TypeError,KeyError) as exc:
                    self.plan=None; self.message="Inspection evidence unavailable: "+safe_text(exc)
        else:
            self.message=(f"Worker exited {code}; engine reported {self.terminal_status}" if self.terminal_status else
                          f"Worker exited {code}; final engine status not observed. Inspect original reports; cleanup not asserted.")
        return self.kind

def discover_local():
    import autotune
    from gguf import discover
    servers=autotune.server_candidates()
    models,excluded=discover(autotune.model_roots(argparse.Namespace(model_root=[])),time.monotonic()+90)
    return servers,models,excluded
