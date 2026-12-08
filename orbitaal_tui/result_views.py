"""Read the engine's reported outcomes, not a second scientific qualification engine."""
import json
from .core import safe_text
from dashboard import fmt
from adapter import guard_measurement_valid

REPORT_SECTIONS=(("summary","Summary"),("winners","Qualified / observed"),
                 ("pareto_observed","Pareto: screen"),("pareto_validated","Pareto: qualified"),
                 ("references","Reference comparisons"),("qualification","Validation criteria"),
                 ("scheduling","Scheduling / not run"),("coverage","Coverage / learning"),
                 ("provenance","Compatibility / provenance"))
PAGE=12

def obj(x):return x if isinstance(x,dict) else {}
def plain(x,limit=500):
    if x is None:return "Not recorded"
    if isinstance(x,(dict,list)):x=json.dumps(x,ensure_ascii=False)
    return safe_text(x,limit)
def fields(values):return "\n".join(f"{key}: {plain(value)}" for key,value in values)
def metrics(x):
    m=obj(x)
    return f"Generation {fmt(m.get('gen'),' tok/s')} | prefill {fmt(m.get('prefill'),' tok/s')} | TTFT {fmt(m.get('ttft'),' s',3)}"
def candidate(x):
    if not isinstance(x,dict):return "None established"
    return f"Experiment #{plain(x.get('id'))}: "+metrics(x.get("metrics") or x)+"\nConfig: "+plain(x.get("config"),900)

def report_section(report,section,offset=0):
    s=obj(report["selection"]); m=obj(report["manifest"]);r=obj(report["run"])
    source="SIMULATED — no empirical research" if s.get("synthetic") is True or m.get("synthetic") is True else "Engine-generated report; no cross-session reranking."
    heading=f"SESSION {plain(r.get('id'))}\nRecorded status: {plain(r.get('status'))}\n{source}\n"
    if section=="summary":
        model=obj(m.get("model"))
        return heading+"\n"+fields([("Model",model.get("path")),("Model SHA-256",model.get("sha256")),
            ("Runtime",m.get("server")),("Runtime SHA-256",m.get("server_sha256")),("Protocol",m.get("protocol")),
            ("Context capacity",m.get("context")),("KV precision",m.get("kv_cache")),("Mode",m.get("mode")),
            ("Experiment count",s.get("experiment_count")),("Elapsed seconds",s.get("elapsed_seconds")),
            ("Exploration ended",s.get("exploration_end_reason")),("Unused authorized seconds",s.get("unused_budget_seconds")),
            ("Reason",s.get("reason")),("Validation scope",s.get("validation_scope")),("Raw directory",report.get("directory"))]),False
    if section=="winners":
        final=obj(s.get("validated_smoke_winners"));observed=obj(s.get("best_observed_not_quality_certified"))
        body=["ENGINE-QUALIFIED FINAL SMOKE WINNERS"]
        for k in ("gen","prefill","combined"):body.append(k.upper()+"\n"+candidate(final.get(k)))
        body.append("BEST OBSERVED — NOT QUALITY CERTIFIED")
        for k in ("gen","prefill","combined"):body.append(k.upper()+"\n"+candidate(observed.get(k)))
        body.append("Reported relative improvements: "+plain(s.get("relative_to_final_reference"),1500))
        body.append("Smoke qualification is not independent external replication or general model quality equivalence.")
        return heading+"\n"+"\n\n".join(body),False
    if section in {"pareto_observed","pareto_validated","qualification","scheduling","references"}:
        key={"qualification":"qualification_diagnostics","scheduling":"scheduling_decisions"}.get(section,section)
        data=s.get(key)
        if section=="references":items=list(obj(data).items())
        else:items=data if isinstance(data,list) else []
        body=[f"{dict(REPORT_SECTIONS)[section]} · {len(items)} recorded entries · page {offset//PAGE+1}"]
        if not items:body.append("None recorded; missing evidence is not a pass.")
        for item in items[offset:offset+PAGE]:
            if section.startswith("pareto"):
                body.append(candidate(item))
            elif section=="references":
                name,value=item;v=obj(value)
                body.append(plain(name)+" · "+plain(v.get("status"))+"\n"+
                            fields([("Kind",v.get("kind")),("Primary",v.get("primary")),("Blocker",v.get("blocker")),
                                ("Screen comparison",v.get("relative_screen")),("Final comparison",v.get("relative_final"))]))
            elif section=="qualification":
                v=obj(item);criteria=v.get("criteria") if isinstance(v.get("criteria"),list) else []
                body.append(f"Experiment #{plain(v.get('id'))} · {plain(v.get('status'))}\nQualified: {plain(v.get('qualified'))}\n"+
                            "\n".join(plain(obj(c).get("criterion"))+" — "+plain(obj(c).get("status"))+" — "+plain(obj(c).get("reason"),220) for c in criteria[:40]))
            else:
                v=obj(item)
                body.append(fields([(k.replace("_"," ").title(),v.get(k)) for k in ("purpose","status","reason","experiment_id","allocated_seconds","remaining_seconds","estimate")]))
        return heading+"\n"+"\n\n".join(body),offset+PAGE<len(items)
    if section=="coverage":
        return heading+"\n"+fields([("Observed research coverage",s.get("research_coverage")),
            ("Strategy and execution counts",s.get("research_progress")),("Recorded tested parameter pairs",m.get("tested_parameter_pairs")),
            ("Optimizer metadata",s.get("optimizer")),("Exploration end reason",s.get("exploration_end_reason"))])+\
            "\n\nCoverage is observed scope only. A recorded interaction or heuristic is not a causal parameter-effect proof. Inspect interaction-category experiments for evidence.",False
    if section=="provenance":
        return heading+"\n"+fields([("Run signature",r.get("signature")),("Measurement identity",s.get("measurement_identity")),
            ("Research identity",s.get("research_identity")),("Campaign",s.get("campaign_id")),("Source kind",s.get("campaign_source_kind")),
            ("Resume semantics",s.get("resume_semantics")),("Resume sources",s.get("resume_sources")),
            ("Recorded presentation profile",m.get("presentation"))])+\
            "\n\nCompatibility is decided by the research engine when explicitly resuming, not by this browser.",False
    return heading+"\nUnknown report section",False

def experiment_detail(row,evidence):
    guard=obj(evidence.get("guard"))
    valid=guard_measurement_valid(guard)
    qualified=obj(evidence.get("qualification"))
    body=["EXPERIMENT EVIDENCE",fields([("Recorded execution status",row.get("status")),
          ("Independent guard measurement valid",valid),("Qualification status",qualified.get("status")),
          ("Reason",evidence.get("reason")),("Stage reasons",evidence.get("stage_reasons"))])]
    if evidence.get("metrics") is not None:
        body.append(("Recorded native metrics" if valid and row.get("status")=="ok" else "Recorded metrics — not verified successful")+": "+metrics(evidence["metrics"]))
    if evidence.get("final_metrics") is not None:body.append("Recorded final metrics: "+metrics(evidence["final_metrics"]))
    body.append("Recorded qualification: "+plain(qualified or None,1600))
    body.append("Recorded guard state: "+plain(guard.get("state"))+" | cleanup: "+plain(guard.get("cleanup_confirmed")))
    if guard.get("peak") is not None:body.append("Guard-reported experiment peak (not a session snapshot): "+plain(guard["peak"],1200))
    if evidence.get("quality") is not None:body.append("Recorded smoke checks: "+plain(evidence["quality"],2000))
    if evidence.get("evidence") is not None:body.append("Runtime evidence: "+plain(evidence["evidence"],2000))
    return "\n\n".join(body)
