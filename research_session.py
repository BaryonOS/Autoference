"""Local session authorization, compatible learning and bounded-search diagnostics."""
import hashlib
import json
import math
import re
from collections import Counter

POLICY='persistent-research-v1'
DEFAULT_MINUTES={'quick':10,'initial':45,'adaptive':45,'extended':240,'long':1440,'resume':45,
                 'guided':45,'plan-only':45}
STRATEGIES=('exploit','interaction','novelty','random','verify')

def parse_duration(value):
    m=re.fullmatch(r'(\d+(?:\.\d+)?)([mhd]?)',value.strip().lower())
    if not m: raise ValueError('Enter a positive duration such as 30m, 4h or 2d.')
    return session_minutes('custom',float(m[1])*{'':1,'m':1,'h':60,'d':1440}[m[2]])

def session_minutes(mode,value=None,cutoff_seconds=None):
    if value is None:
        if mode=='custom':
            if cutoff_seconds is None or cutoff_seconds<=0: raise ValueError('Custom mode requires --minutes or a future --deadline')
            value=cutoff_seconds/60
        else: value=DEFAULT_MINUTES[mode]
    if type(value) not in (int,float) or not math.isfinite(value) or value<=0 or not math.isfinite(value*60):
        raise ValueError('--minutes must be positive and finite')
    return value

def signature(payload):
    return hashlib.sha256(json.dumps(payload,sort_keys=True).encode()).hexdigest()

def resumed_seed(seed,provenance):
    if not provenance: return seed
    return int(hashlib.sha256(json.dumps([seed,provenance],sort_keys=True).encode()).hexdigest()[:8],16)

def resume_rows(db,compatible,manifest,requested=None):
    """Explicit local read only. Same identity, current workload, valid cleanup.

    A scheduler-only v0.1.7 migration requires the exact reconstructed older
    signature plus the original version. Historical finals contribute only
    their actually measured observations, never a new qualification.
    """
    from adapter import guard_measurement_valid
    from catalog import key
    rows=[]; provenance=[]; eligible_runs=[]
    for run in db.runs():
        if requested and run['id']!=requested: continue
        sig=run['signature']; meta=run['metadata']
        if sig not in compatible or run['status']=='running': continue
        version=compatible[sig]
        if version and meta.get('version')!=version: continue
        if any(meta.get(k)!=manifest.get(k) for k in ('protocol','context','kv_cache','server_sha256')): continue
        if not meta.get('server_sha256') or not meta.get('model',{}).get('sha256') or meta['model']['sha256']!=manifest.get('model',{}).get('sha256'): continue
        eligible_runs.append(run['id'])
        source=[x for x in db.rows(rid=run['id']) if x['signature']==sig and x['status']=='ok'
                and x['phase'] in ('reference','screen','verify','final')
                and x['key']==key(x['config']) and x['data'].get('config')==x['config']
                and isinstance(x['data'].get('metrics'),dict) and all(type(x['data']['metrics'].get(k)) in (int,float) and math.isfinite(x['data']['metrics'][k]) and x['data']['metrics'][k]>0 for k in ('gen','prefill','ttft','wall')) and guard_measurement_valid(x['data'].get('guard'))]
        source=[x for x in source if all(x['data'].get('evidence',{}).get(k) is True for k in
                ('context_verified','gpu_placement_verified','kv_precision_log_evidence','kv_placement_verified'))
                and not x['data']['evidence'].get('runtime_mismatches')
                and (x['config'].get('speculative')!='draft-mtp' or x['data']['evidence'].get('mtp_acceptance_verified') is True)]
        if source:
            rows.extend(source); provenance.append({'run_id':run['id'],'signature':sig,'version':meta.get('version'),
                'experiment_ids':[x['id'] for x in source],'compatibility':'exact' if version is None else 'reviewed v0.1.7 scheduler-only identity',
                'usage':'measured observations; fresh primary reference and final qualification required'})
    if requested and requested not in eligible_runs: raise RuntimeError('Requested resume run is missing or incompatible with current model/runtime/protocol/hardware/search domain')
    if requested and not rows: raise RuntimeError('Requested resume run has no verified compatible observations')
    return rows,provenance

class ResearchProgress:
    """Track proposals separately from physical executions, never a global optimum."""
    def __init__(self):
        self.by_strategy={k:Counter() for k in STRATEGIES}
        self.selection_rounds=0; self.physical_executions=0
        self.empty_rounds=0; self.empty_modes=set()
        self.best_trace=[]; self.coverage_trace=[]; self.last=None; self.observed_unique=0
    def record_selection(self,category,diagnostics,selected):
        self.selection_rounds+=1
        counts=self.by_strategy.setdefault(category,Counter())
        counts.update({k:v for k,v in diagnostics.get('counts',{}).items() if type(v) is int and v>=0})
        counts['selection_rounds']+=1
        if selected: counts['selected']+=1
        else: counts['no_candidate']+=1
        self.last={'strategy':category,**diagnostics}
    def record_launch(self,category,row):
        if row is None: return
        c=self.by_strategy.setdefault(category,Counter()); c['attempt_records']+=1
        if row['status']=='skipped': c['live_admission_rejected']+=1; return
        if row['data'].get('physical_execution_started') is True:
            c['executed']+=1; self.physical_executions+=1
        c['successful' if row['status']=='ok' else row['status']]+=1
    def progress(self,mode,useful):
        if useful: self.empty_rounds=0; self.empty_modes.clear()
        else: self.empty_rounds+=1; self.empty_modes.add(mode)
    def exhausted(self):
        return self.empty_rounds>=20 and set(STRATEGIES)<=self.empty_modes
    def observe(self,history):
        unique={h['key'] for h in history}
        if len(unique)<=self.observed_unique: return
        self.observed_unique=len(unique)
        best=max((math.sqrt(h['metrics']['gen']*h['metrics']['prefill']) for h in history),default=None)
        if best is not None: self.best_trace=(self.best_trace+[best])[-20:]
    def recent_gain(self):
        return self.best_trace[-1]/self.best_trace[0]-1 if len(self.best_trace)>=12 and self.best_trace[0]>0 else None
    def plateau(self):
        gain=self.recent_gain()
        return gain is not None and gain<.01
    def coverage(self,space,history,pairs):
        from optimizer import active
        unique={h['key']:h for h in history}
        values={k:len({str(h['config'].get(k)) for h in unique.values() if active(k,h['config'])}) for k in space if len(space[k])>1}
        relative_gain=self.recent_gain()
        return {'unique_measured_configurations':len(unique),'observed_active_levels':values,'observed_interactions':len(pairs),
                'recent_best_relative_gain':relative_gain,
                'stagnation_signal':'small_recent_gain' if self.plateau() else 'not_established',
                'uncertainty':(self.last or {}).get('selected_heuristics'),
                'scope':'observed coverage only; conditional numeric domain not exhausted; no global-optimality claim'}
    def snapshot(self):
        return {'strategy_counts':{k:dict(v) for k,v in self.by_strategy.items()},
                'selection_rounds':self.selection_rounds,'physical_executions':self.physical_executions,
                'consecutive_no_useful_rounds':self.empty_rounds,'last_selection':self.last}
