"""Explicitly synthetic, temporary data. Never populate a real research store."""
import json
from pathlib import Path
import sqlite3
from .core import Event, Projection

def populate(path):
    # Exclusive creation prevents accidental replacement of an existing database.
    with open(path,"xb"):
        pass
    conn=sqlite3.connect(path)
    try:
        conn.executescript("""
        CREATE TABLE runs(id TEXT PRIMARY KEY, signature TEXT, started REAL, ended REAL, status TEXT, metadata TEXT);
        CREATE TABLE experiments(id INTEGER PRIMARY KEY, run_id TEXT, signature TEXT, phase TEXT, category TEXT, config_key TEXT, config TEXT, started REAL, ended REAL, status TEXT, data TEXT);
        CREATE TABLE research_campaigns(id TEXT PRIMARY KEY,measurement_signature TEXT,created REAL,metadata TEXT);
        CREATE TABLE research_checkpoints(run_id TEXT,sequence INTEGER,signature TEXT,created REAL,data TEXT,PRIMARY KEY(run_id,sequence));
        """)
        conn.execute("INSERT INTO research_campaigns VALUES(?,?,?,?)",("synthetic-campaign","synthetic-measurement",1000,json.dumps({"synthetic":True,"scope":"example only"})))
        for index,status in enumerate(("complete","incomplete","unsafe","interrupted","running"),1):
            rid="synthetic-"+status
            conn.execute("INSERT INTO runs VALUES(?,?,?,?,?,?)",(rid,"synthetic-protocol",1000+index*100, None if status=="running" else 1400+index*100,status,json.dumps({"synthetic":True,"model":"fictional model","qualification":"not empirical"})))
            for n,experiment_status in enumerate(("ok","unsafe","incomplete"),1):
                data={"synthetic":True,"qualification":{"status":"incomplete"},"reason":"synthetic demonstration; no inference performed"}
                if n==1:data["metrics"]={"gen":25.0+index,"prefill":180.0+index,"ttft":.6}
                conn.execute("INSERT INTO experiments VALUES(?,?,?,?,?,?,?,?,?,?,?)",((index-1)*3+n,rid,"synthetic-protocol","final" if n==3 else "screen","random" if n==1 else "verify","synthetic-config",json.dumps({"synthetic":True,"context":524288,"kv":"q8_0"}),1000,1010,experiment_status,json.dumps(data)))
            conn.execute("INSERT INTO research_checkpoints VALUES(?,?,?,?,?)",(rid,1,"synthetic-protocol",1000+index*100,json.dumps({"synthetic":True,"coverage":{"scope":"example, not empirical"}})))
            if status!="running":write_demo_report(Path(path).parent,rid,status,index)
        conn.commit()
    finally:
        conn.close()

def write_demo_report(root,rid,status,index):
    directory=root/rid
    directory.mkdir(mode=0o700,exist_ok=False)
    ident=(index-1)*3+1
    example={"id":ident,"config":{"synthetic":True,"context":524288,"kv":"q8_0"},
             "metrics":{"gen":25.+index,"prefill":180.+index,"ttft":.6}}
    manifest={"synthetic":True,"signature":"synthetic-protocol","status":status,
              "model":{"path":"fictional.gguf"},"server":"fictional runtime","context":524288,
              "kv_cache":"q8_0","protocol":"synthetic example","mode":"extended"}
    selection={"synthetic":True,"session_id":rid,"status":status,"reason":"Synthetic example only",
               "experiment_count":3,"elapsed_seconds":1440,"unused_budget_seconds":2160,
               "validated_smoke_winners":{"gen":None,"prefill":None,"combined":None},
               "best_observed_not_quality_certified":{"gen":example,"prefill":example,"combined":example},
               "pareto_observed":[dict(example["metrics"],id=ident,config=example["config"])],
               "pareto_validated":[],"references":{"synthetic-reference":{"kind":"example","primary":True,"status":"screen_only","relative_screen":{},"relative_final":{}}},
               "qualification_diagnostics":[{"id":ident+2,"status":"incomplete","qualified":False,
                    "criteria":[{"criterion":"quality smoke checks","status":"not_run","reason":"Synthetic incomplete example"},
                                {"criterion":"independent reference","status":"incomplete","reason":"No empirical validation"}]}],
               "scheduling_decisions":[{"purpose":"Synthetic final verification","status":"not_run","reason":"Illustrative missing validation"}],
               "research_coverage":{"scope":"Synthetic example only; no empirical coverage"},
               "research_progress":{"strategy_counts":{"random":{"proposed":2,"executed":1}}},
               "campaign_id":"synthetic-campaign","resume_sources":[],
               "validation_scope":"SIMULATED — no model execution or scientific qualification"}
    for name,value in (("manifest.json",manifest),("selection.json",selection)):
        (directory/name).write_text(json.dumps(value),encoding="utf-8")

def replay(state="active"):
    p=Projection()
    terminal=state in {"completed","incomplete","unsafe","interrupted"}
    current="final" if state=="validation" else "report" if terminal else "exploration"
    phases={x:"complete" for x in ("discovery","hardware","capabilities","metadata","hashing","planning","isolation","reference")}
    phases.update(exploration="stopped" if state in {"unsafe","interrupted"} else "complete" if current!="exploration" else "running",final="running" if state=="validation" else "complete" if state=="completed" else "incomplete" if terminal else "pending",report="complete" if terminal else "pending")
    status={"completed":"complete","incomplete":"incomplete","unsafe":"unsafe","interrupted":"interrupted"}.get(state,"running")
    records=[
        ("session",{"model":"Fictional 35B model","engine":"Synthetic runtime","mode":"Extended adaptive research (example)","elapsed_seconds":1440 if terminal else 870,"authorized_seconds":3600,"status":status}),
        ("phase",{"current":current,"phases":phases}),
        ("experiment",{"id":"SYN-042","strategy":"Protected random exploration","reason":"Synthetic example of an admissible independent draw","context":524288,"precision":"q8_0","task":"Final quality checks" if state=="validation" else "Synthetic token stream","active":not terminal}),
        ("progress",{"received_tokens":32,"requested_tokens":64,"prefill_tokens":None,"ttft_ms":None}),
        ("performance",{"reference_gen":25.0,"latest_gen":27.0,"best_gen":29.0,"reference_prefill":180.0,"latest_prefill":185.0,"best_prefill":190.0,"combined":"Not assessed","validated":"None; synthetic only","uncertainty":"Not measured"}),
        ("telemetry",{"ram_available_gib":22.0,"vram_used_gib":12.0,"gpu_busy_percent":80,"cpu_utilization":None,"temperatures":"Not observed","swap":"Not observed","pressure":"Not observed","gtt":"Not observed","cgroup":"Synthetic; no owned process","watchdog":"Not running; replay only"}),
        ("strategy",{"random":"2 proposed / 1 admitted / 1 executed","interaction":"1 proposed / 0 admitted / 0 executed","novelty":"Not observed","exploitation":"Not observed","drift":"Not observed","verification":"Not observed"}),
        ("validation",{"status":"incomplete","checks_observed":2 if state=="validation" else None,"checks_required":7 if state=="validation" else None,"qualification":"Not qualified — synthetic only"}),
        ("event",{"message":"SIMULATED replay; never entered empirical storage."}),
        ("session_end",{"status":status,"reason":"Synthetic end state" if terminal else "Replay frame, not a live process"}),
    ]
    for sequence,(kind,payload) in enumerate(records):
        p.apply(Event("synthetic-"+state,sequence,kind,payload,True))
    return p
