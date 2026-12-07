"""Pure projection of observed engine state into terminal instruments."""
import math
import time
import dashboard as d
from .core import safe_text, status_label, budget_fraction
from .demo import replay

PHASES=("discovery","hardware","capabilities","metadata","hashing","planning","isolation","reference","exploration","final","report")
TITLES={"overview":"SESSION OVERVIEW","experiment":"CURRENT EXPERIMENT","telemetry":"HARDWARE TELEMETRY",
        "pipeline":"RESEARCH PIPELINE","performance":"PERFORMANCE · tok/s","strategy":"RESEARCH STRATEGY","events":"EVENTS / VALIDATION"}

def obj(value): return value if isinstance(value,dict) else {}
def finite(value): return type(value) in (float,int) and math.isfinite(value)
def val(value,limit=140): return "Not observed" if value is None else safe_text(value,limit)
def kv(label,value): return f"{label}: {val(value)}"
def lines(*values): return "\n".join(x for x in values if x is not None)
def meter(value,total,ascii_only=False,width=12):
    fraction=budget_fraction(value,total)
    if fraction is None: return "Indeterminate"
    n=int(fraction*width)
    return ("#" if ascii_only else "━")*n+("." if ascii_only else "─")*(width-n)+f" {fraction:.0%}"

def rates(entry):
    m=obj(obj(entry).get("metrics"))
    return f"gen {d.fmt(m.get('gen'))} | prefill {d.fmt(m.get('prefill'))}" if d.rates(m) else "Not observed"

def performance(entry,reference=None):
    if not d.rates(obj(entry).get("metrics")): return "Not observed"
    delta=d.relative(entry["metrics"],obj(reference).get("metrics"))
    base=f"#{val(entry.get('id'))} {rates(entry)}"
    return base+(f"\n    vs ref: G {delta['gen']:+.1f}% / P {delta['prefill']:+.1f}% / C {delta['combined']:+.1f}%" if delta else "")

def spark(values,ascii_only):
    values=[v for v in values if finite(v) and v>0][-16:]
    if len(values)<2: return "Not enough observations"
    lo,hi=min(values),max(values)
    chars="._-:=+*#" if ascii_only else "▁▂▃▄▅▆▇█"
    return "".join(chars[3 if hi==lo else min(7,int(7*(v-lo)/(hi-lo)))] for v in values)

def panels(frame,*,ascii_only=False,message="",active=False,synthetic=False):
    if not isinstance(frame,dict):
        return [(key,title,message+"\nAwaiting observed state." if key=="overview" else "Not observed. No inferred state or progress.") for key,title in TITLES.items()]
    s=obj(frame.get("state")); o=obj(frame.get("observed")); a=obj(frame.get("authorized"))
    label=" · SIMULATED" if synthetic else ""
    phase=val(s.get("phase")); model=obj(s.get("model")); end=obj(s.get("session_end"))
    elapsed=frame.get("elapsed_seconds"); total=frame.get("authorized_seconds"); remaining=frame.get("remaining_seconds")
    age=max(0,time.time()-frame["wall_time"]) if finite(frame.get("wall_time")) else None
    freshness=("Stale frame — no current safety verdict" if active and (age is None or age>8) else
               "Last recorded frame" if not active and not synthetic else "Observed frame")
    budget=meter(min(elapsed,total),total,ascii_only) if finite(elapsed) and finite(total) and total>0 and elapsed>=0 else "Inspection / unknown"
    rprogress=obj(s.get("research_progress")); coverage=obj(rprogress.get("coverage"))
    overview=lines(message,kv("Model",model.get("name") or a.get("model")),
                   kv("Runtime (selected)",a.get("server")),kv("Autoference",a.get("engine_version")),
                   kv("Mode",a.get("mode")),kv("Phase",phase),
                   kv("Status",status_label(end.get("status","running"),ascii_only) if end or active or synthetic else "No active worker"),
                   "Elapsed "+d.clock(elapsed)+" | remaining "+d.clock(remaining),
                   "Time budget: "+budget,kv("Measured configurations",coverage.get("unique_measured_configurations")),
                   kv("Observed interactions",coverage.get("observed_interactions")),freshness)
    e=obj(s.get("experiment")); req=obj(s.get("request")); p=obj(o.get("prefill"))
    config=obj(e.get("config"))
    preview=" · ".join(f"{safe_text(k,60)}={val(v,50)}" for k,v in list(sorted(config.items()))[:7])
    if len(config)>7: preview+=" · more in event inspector"
    experiment=lines(kv("Trial",e.get("id")),kv("Strategy",e.get("strategy") or e.get("category")),
                     kv("Why",e.get("reason")),kv("Task",s.get("stage")),
                     kv("Context",model.get("context") or a.get("context")),kv("KV precision",model.get("kv") or a.get("kv")),
                     kv("Configuration",preview or None),
                     "Elapsed since experiment event: "+d.clock(frame.get("experiment_elapsed_seconds")),
                     kv("Request",req.get("label")),kv("Requested prompt tokens",req.get("prompt_total")),
                     kv("Observed prefill tokens",p.get("processed") if req.get("state")=="prefill" else req.get("evaluated_prompt")),
                     kv("Generation token IDs",f"{req.get('generated')}/{req.get('generation_target')}" if finite(req.get("generated")) and finite(req.get("generation_target")) else None),
                     meter(req.get("generated"),req.get("generation_target"),ascii_only) if req else None,
                     "TTFT "+d.fmt(req.get("ttft")," s",3)+" | provisional stream "+d.fmt(req.get("stream_tps")," t/s"),
                     ("Native request timing (not a committed trial): gen "+d.fmt(obj(req.get("native")).get("gen")," t/s")+" | prefill "+d.fmt(obj(req.get("native")).get("prefill")," t/s")) if req.get("native") else None)
    t=obj(o.get("telemetry")); gpu_lines=[]; temps=obj(t.get("temps"))
    cpu=[v for k,v in temps.items() if k.split("|")[0] in ("k10temp","coretemp","zenpower","cpu_thermal","acpitz","x86_pkg_temp") and finite(v)]
    for g in t.get("gpus",[])[:4] if isinstance(t.get("gpus"),list) else []:
        g=obj(g); gt=[v for k,v in temps.items() if k.startswith("amdgpu|") and g.get("pci") and g["pci"] in k and finite(v)]
        gpu_lines.extend((f"{val(g.get('card'))} utilization {d.fmt(g.get('busy'),'%')} | {d.fmt(max(gt) if gt else None,' °C',1)}",
                          "VRAM "+d.gib(g.get("vram_used"))+"/"+d.gib(g.get("vram_total"))+" "+meter(g.get("vram_used"),g.get("vram_total"),ascii_only),
                          "GTT "+d.gib(g.get("gtt_used"))+"/"+d.gib(g.get("gtt_total"))+" "+meter(g.get("gtt_used"),g.get("gtt_total"),ascii_only)))
    avail=t.get("mem_available"); ram=t.get("mem_total")
    used=ram-avail if finite(ram) and finite(avail) else None
    cg=obj(t.get("owned_cgroup_memory")); watchdog=obj(o.get("watchdog")); wa=o.get("watchdog_age_seconds")
    watchstate=val(watchdog.get("state"))
    if active and (not finite(wa) or age is None or wa+age>8): watchstate+=" (stale / unverified)"
    telemetry=lines("Point-in-time samples; not session peaks",
                    "Sample age "+d.fmt(max(0,time.time()-t["ts"]) if finite(t.get("ts")) else None," s",1),
                    "CPU "+d.fmt(o.get("cpu_utilization"),"%",1)+" | "+d.fmt(max(cpu) if cpu else None," °C",1),
                    "RAM "+d.gib(used)+"/"+d.gib(ram)+" "+meter(used,ram,ascii_only),
                    "Available "+d.gib(avail),*gpu_lines,
                    "Swap "+d.gib(t.get("swap_used"))+" | in/out cumulative "+d.gib(t.get("swap_in"))+" / "+d.gib(t.get("swap_out")),
                    "Memory PSI some/full "+d.fmt(obj(t.get("memory_psi")).get("some"),"%")+" / "+d.fmt(obj(t.get("memory_psi")).get("full"),"%"),
                    "Owned cgroup "+d.gib(cg.get("current"))+" | anon "+d.gib(cg.get("anon"))+" | file "+d.gib(cg.get("file")),
                    kv("Watchdog",watchstate),kv("Cleanup confirmed",watchdog.get("cleanup_confirmed")),
                    kv("Isolation cgroup observed",o.get("cgroup_path_observed")),kv("Watchdog reason",watchdog.get("reason")))
    pipeline=lines(*[(">" if ascii_only else "▎") + " " + status_label(obj(s.get("phases")).get(k,"pending"),ascii_only)+"  "+k if k==s.get("phase") else
                    "  "+status_label(obj(s.get("phases")).get(k,"pending"),ascii_only)+"  "+k for k in PHASES],
                   kv("Verification / quality task",s.get("stage")) if s.get("phase")=="final" else kv("Current task",s.get("stage")))
    ref=obj(s.get("reference")); latest=obj(s.get("last_result")); best=obj(s.get("best")); validated=obj(s.get("validated"))
    valid_latest=latest.get("status")=="ok" and latest.get("guard_valid") is True
    obs=[obj(detail.get("metrics")).get("gen") for seq,kind,detail in frame.get("history",[])
         if kind=="result" and detail.get("status")=="ok" and detail.get("guard_valid") is True]
    perf=lines("Screen reference: "+performance(ref),
               "Latest committed: "+(performance(latest,ref) if valid_latest else "No verified successful latest result"),
               *["Best observed "+k+": "+performance(obj(best.get(k)),ref) for k in ("gen","prefill","combined")],
               "Engine-qualified final smoke checks:",
               *[k+": "+performance(obj(v),obj(s.get("final_reference"))) for k,v in validated.items() if v],
               "None established" if not any(validated.values()) else None,
               "Recent verified generation: "+spark(obs,ascii_only),
               kv("Uncertainty",coverage.get("uncertainty")),
               "Qualification is not independent external replication.")
    counts=obj(rprogress.get("strategy_counts")); count_lines=[]
    for strategy in ("exploit","interaction","novelty","random","verify","drift_check"):
        c=obj(counts.get(strategy))
        if c:
            count_lines.append(strategy+": "+", ".join(f"{safe_text(k,36)} {val(v,24)}" for k,v in c.items()))
        else: count_lines.append(strategy+": Not observed")
    strategy=lines(*count_lines,kv("Committed attempts",s.get("completed")),
                   kv("Recorded outcomes",s.get("counts")),kv("Candidate checks",obj(s.get("selection_work")).get("evaluated")),
                   kv("Observed coverage scope",coverage.get("scope")))
    quality=obj(s.get("quality")); qualification=obj(s.get("qualification")); summary=obj(s.get("qualification_summary"))
    events=lines("Quality smoke checks: "+(str(quality.get("done"))+"/7 recorded" if type(quality.get("done")) is int and 0<=quality["done"]<=7 else "Not observed"),
                 meter(quality.get("done"),7,ascii_only) if quality else None,
                 kv("Checks passed",quality.get("passed")),kv("Qualification",qualification.get("status")),
                 kv("Final summary",summary or None),kv("End status",end.get("status")),kv("End reason",end.get("reason")),
                 *[safe_text(x,180) for x in s.get("recent",[])[-3:]],"Use /events for bounded event details.")
    content=dict(overview=overview,experiment=experiment,telemetry=telemetry,pipeline=pipeline,performance=perf,strategy=strategy,events=events)
    return [(k,title+(label if k=="overview" else ""),content[k]) for k,title in TITLES.items()]

def demo_frame(name):
    """Use the exact same instrument projection with labelled synthetic input."""
    p=replay(name).latest; session=p["session"]; e=p["experiment"]; g=p["progress"]; perf=p["performance"]
    terminal=name in {"completed","incomplete","unsafe","interrupted"}
    now=time.time(); G=1024**3
    def entry(id,gen,prefill): return {"id":id,"metrics":{"gen":gen,"prefill":prefill}}
    ref=entry(1,perf["reference_gen"],perf["reference_prefill"])
    latest=entry(8,perf["latest_gen"],perf["latest_prefill"])
    latest.update(status="ok",guard_valid=True)
    state={"model":{"name":session["model"],"context":e["context"],"kv":e["precision"]},
           "phase":p["phase"].get("current","final" if name=="validation" else "exploration"),"phases":p["phase"]["phases"],
           "stage":e.get("task"),"experiment":{"id":e.get("id"),"category":"random","strategy":e.get("strategy"),"reason":e.get("reason"),"config":{"context":e["context"],"kv":e["precision"]}},
           "request":{"label":e.get("task"),"state":"generation","generated":g["received_tokens"],"generation_target":g["requested_tokens"],"prompt_total":None},
           "reference":ref,"last_result":latest,"best":{"gen":entry(4,perf["best_gen"],perf["latest_prefill"]),"prefill":entry(5,perf["latest_gen"],perf["best_prefill"])},
           "validated":{},"completed":8,"counts":{"ok":5,"skipped":2,"unsafe":1},
           "research_progress":{"coverage":{"scope":"Synthetic example; no measured coverage","unique_measured_configurations":None},"strategy_counts":{}},
           "quality":{"done":p["validation"].get("checks_observed"),"passed":p["validation"].get("checks_passed")},
           "qualification":{"status":p["validation"].get("status")},
           "recent":[p["event"]["message"]]}
    if terminal: state["session_end"]={"status":session["status"],"reason":p["session_end"]["reason"]}
    return {"session":"synthetic-demo","sequence":1,"wall_time":now,"authorized":{"mode":session["mode"],"server":session["engine"],"engine_version":"synthetic","context":e["context"],"kv":e["precision"]},
            "state":state,"observed":{"telemetry":{"ts":now,"mem_total":64*G,"mem_available":30*G,"swap_used":0,"gpus":[{"card":"Synthetic GPU","busy":82,"vram_used":12*G,"vram_total":24*G}],"temps":{"k10temp|demo|Tctl":54}},
            "cpu_utilization":39.5,"watchdog":{"state":"SIMULATED only","cleanup_confirmed":None}},
            "elapsed_seconds":session["elapsed_seconds"],"authorized_seconds":session["authorized_seconds"],
            "remaining_seconds":max(0,session["authorized_seconds"]-session["elapsed_seconds"]),
            "history":[[1,"phase",{"name":"reference","status":"complete"}],[2,"result",latest],[3,"event",{"message":p["event"]["message"]}]]}
