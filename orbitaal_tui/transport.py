"""Versioned, bounded, private snapshot transport for a separately owned CLI child.

Only the existing dashboard renderer thread performs observation/file I/O.
Publication is a coalesced latest-value snapshot, not an experiment record.
A missing or rejected frame never changes engine behavior or safety decisions.
"""
import json
import math
import os
from pathlib import Path
import stat
import tempfile
import time

import dashboard
from .core import safe_text

SCHEMA="autoference-orbitaal-snapshot-v1"
MAX_FRAME=256*1024
MAX_HISTORY=64
INTERVAL=dashboard.TEXT_INTERVAL
STATE_KEYS=("phase","phases","stage","model","work","plan","experiment","experiment_active",
            "reference_checks","selection_work","request","last_request","quality","qualification",
            "qualification_summary","counts","completed","reference","best","validated",
            "final_reference","last_result","research_progress","session_end","recent")
HISTORY_KINDS=frozenset(("phase","stage","experiment","result","qualification",
                         "qualification_summary","failure","session_end","event","note","validated"))

def bounded(value,depth=0,budget=None):
    """Truncation is only a display limitation; no value is promoted to evidence."""
    if budget is None: budget=[4096,64000]
    budget[0]-=1
    if depth>7 or budget[0]<0 or budget[1]<0:
        return "[preview limit]"
    if value is None or type(value) is bool: return value
    if type(value) in (int,float):
        try: return value if math.isfinite(value) else None
        except OverflowError: return None
    if isinstance(value,str):
        text=safe_text(value,min(2048,max(0,budget[1])))
        budget[1]-=len(text)
        return text
    if isinstance(value,dict):
        from itertools import islice
        return {safe_text(k,120):bounded(v,depth+1,budget) for k,v in islice(value.items(),128) if budget[0]>0 and budget[1]>0}
    if isinstance(value,(list,tuple)):
        return [bounded(v,depth+1,budget) for v in value[:128] if budget[0]>0 and budget[1]>0]
    return safe_text(value,2048)

def atomic_frame(path,value):
    raw=json.dumps(value,ensure_ascii=True,allow_nan=False,separators=(",",":")).encode()
    if len(raw)>MAX_FRAME: raise ValueError("Presentation snapshot exceeds size limit")
    name=None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent,prefix=".snapshot-",delete=False) as handle:
            name=handle.name
            handle.write(raw)
        os.replace(name,path)
        name=None
    finally:
        if name is not None:
            try: os.unlink(name)
            except OSError: pass

def read_frame(path,session,after=-1):
    """Read only the caller-owned transport file; reject stale or invalid frames."""
    fd=None
    try:
        fd=os.open(path,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
        if not stat.S_ISREG(os.fstat(fd).st_mode): return None
        with os.fdopen(fd,"rb") as handle:
            fd=None
            raw=handle.read(MAX_FRAME+1)
        if len(raw)>MAX_FRAME: return None
        value=json.loads(raw)
        if not isinstance(value,dict) or value.get("schema")!=SCHEMA or value.get("session")!=session:
            return None
        seq=value.get("sequence")
        if type(seq) is not int or seq<=after: return None
        if not all(isinstance(value.get(k),dict) for k in ("state","observed","authorized")): return None
        history=value.get("history")
        if not isinstance(history,list) or len(history)>MAX_HISTORY: return None
        if not all(isinstance(row,list) and len(row)==3 and type(row[0]) is int and isinstance(row[1],str) and isinstance(row[2],dict) for row in history): return None
        return value
    except (OSError,ValueError,TypeError,RecursionError): return None
    finally:
        if fd is not None: os.close(fd)

def cpu_sample():
    try:
        with open("/proc/stat","rb") as handle:
            parts=handle.readline(1024).split()
        if parts[0]!=b"cpu" or len(parts)<9: return None
        values=[int(v) for v in parts[1:9]]
        return (sum(values),values[3]+values[4])
    except (OSError,ValueError,IndexError): return None

def cpu_percent(previous,current):
    if previous is None or current is None: return None
    total=current[0]-previous[0]; idle=current[1]-previous[1]
    return 100*(total-idle)/total if total>0 and 0<=idle<=total else None

class SnapshotDashboard(dashboard.Dashboard):
    """Same scientific observation reducer; distinct recorded presentation mode."""
    def __init__(self,started,deadline,path,session,metadata,stream=None):
        super().__init__("text",started,deadline,stream)
        self.mode=self.initial_mode="orbitaal"
        self.path=Path(path); self.session=session; self.authorized=dict(metadata)
        self.history=(); self.sequence=0; self.event_sequence=0
        self.experiment_started=None
        self.previous_cpu=None

    def publish(self,kind,payload):
        super().publish(kind,payload)
        if kind=="experiment": self.experiment_started=time.monotonic()
        if kind=="result": self.experiment_started=None
        if kind in HISTORY_KINDS:
            # The producer never serializes or waits for rendering. The fixed
            # tuple holds only small, selected event fields, not raw records.
            keys=("id","name","phase","status","category","strategy","reason","detail",
                  "label","message","config","metrics","counts","guard_valid","primary")
            entry={k:(dashboard.clean(payload[k],500) if isinstance(payload[k],str) else payload[k]) for k in keys if k in payload}
            self.event_sequence+=1
            self.history=(self.history+((self.event_sequence,kind,entry),))[-MAX_HISTORY:]

    def _render_text(self):
        while True:
            self._frame()
            if self.stop.wait(INTERVAL): break
        self._frame()

    def _frame(self):
        state=self.state
        now=time.monotonic(); wall=time.time()
        observed=dashboard.observe(state)
        cpu=cpu_sample()
        observed["cpu_utilization"]=cpu_percent(self.previous_cpu,cpu)
        self.previous_cpu=cpu
        observed["watchdog_age_seconds"]=None
        gs=observed.get("watchdog")
        if isinstance(gs,dict) and dashboard.number(gs.get("updated")):
            observed["watchdog_age_seconds"]=max(0,wall-gs["updated"])
        self.sequence+=1
        value={"schema":SCHEMA,"session":self.session,"sequence":self.sequence,
               "wall_time":wall,"elapsed_seconds":max(0,now-self.started),
               "authorized_seconds":self.deadline-self.started if self.deadline is not None else None,
               "remaining_seconds":max(0,self.deadline-now) if self.deadline is not None else None,
               "experiment_elapsed_seconds":max(0,now-self.experiment_started) if self.experiment_started is not None else None,
               "authorized":bounded(self.authorized),
               "state":bounded({k:state[k] for k in STATE_KEYS if k in state}),
               "observed":bounded(observed),"history":bounded(self.history),
               "preview":True}
        try:
            atomic_frame(self.path,value)
            self.frames+=1
        except (OSError,ValueError,TypeError,RecursionError) as exc:
            self.presentation_errors+=1
            self.render_failure=dashboard.clean(exc)
