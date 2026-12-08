"""Prospective workload-aware scheduling; never alters a watchdog deadline."""
import math
import time
from collections import Counter
from catalog import learning_config

QUALITY_NAMES=('arithmetic','instruction','rust','logic','refactor','recall','tool_use')
QUALITY_LIMITS=dict.fromkeys(QUALITY_NAMES,100.)
QUALITY_LIMITS['tool_use']=90.
# Preserve the existing request limits. Cold-start quality allowance is a
# conservative sum of those limits, not an asserted measured duration.
POLICY='workload-aware-v1'
MANDATORY=('initialization','warmup','screen_512_1','screen_512_2',
           'cold_2048','cold_8192','quality','verification','cleanup')

def finite_positive(x):
    return type(x) in (float,int) and math.isfinite(x) and x>0

def compatible(a,b):
    # Timing transfer is restricted to the same execution class. Different
    # offload/repack/MTP layouts get a conservative prior, not a measured cost.
    keys=('gpu_layers','kv_offload','cpu_moe','n_cpu_moe','moe_cache',
          'speculative','load_mode','lazy_mode','repack')
    return all(a.get(k)==b.get(k) for k in keys)

def estimate_validation(config,rows):
    """Use only successful current-session observations supplied by caller.

    Per-stage upper engineering estimates, not guaranteed runtime bounds.
    Unknown quality stages reserve their existing request limits.
    """
    valid=[r for r in rows if r.get('status')=='ok']
    same=[r for r in valid if compatible(config,learning_config(r))]
    exact=[r for r in same if learning_config(r)==config]
    source=exact or same
    rates=[]; samples={}
    quality={k:[] for k in QUALITY_NAMES}
    for r in source:
        d=r['data']
        for k,v in d.get('stage_durations',{}).items():
            if finite_positive(v): samples.setdefault(k,[]).append(v)
        for m in d.get('screen',[])+d.get('long',[]):
            if all(finite_positive(m.get(k)) for k in ('gen','prefill','wall')):
                rates.append(m)
    # A measured quality test transfers only within the same execution class.
    # Use every compatible quality record even if this candidate has exact
    # screening measurements but has not yet been quality-tested.
    for r in same:
        d=r['data']
        for q in d.get('quality',[]):
            if q.get('name') in quality and q.get('status') in ('pass','fail') and finite_positive(q.get('elapsed_seconds')):
                quality[q['name']].append(q['elapsed_seconds'])
    # Never assume a faster unmeasured class. A cross-class fallback is a
    # deliberately conservative planning prior, with provenance labelled.
    fallback=not rates
    if not rates:
        rates=[m for r in valid for m in r['data'].get('screen',[])
               if all(finite_positive(m.get(k)) for k in ('gen','prefill','wall'))]
    gen=min((m['gen'] for m in rates),default=1.)*(.65 if fallback else .85)
    prefill=min((m['prefill'] for m in rates),default=8.)*(.50 if fallback else .75)
    def stage(name,prior):
        return max(prior,1.35*max(samples.get(name,[0.]))+2.)
    def cold(name,n):
        # Account for the long-context slowdown uncertainty and request cap.
        # The request still has its original 150s timeout and may fail.
        length_factor={512:1.,2048:1.15,8192:1.40}[n]
        return stage(name,length_factor*n/prefill+64/gen+4.)
    stages={'initialization':stage('initialization',25. if fallback else 10.),
            'warmup':stage('warmup',max(4.,64/prefill+8/gen+2.)),
            'screen_512_1':cold('screen_512_1',512),
            'screen_512_2':cold('screen_512_2',512),
            'cold_2048':cold('cold_2048',2048),
            'cold_8192':cold('cold_8192',8192),
            'verification':stage('verification',8.),
            'cleanup':stage('cleanup',8.)}
    qcost={}
    for name in QUALITY_NAMES:
        observed=quality[name]
        # Do not let a tiny observed completion erase a meaningful margin.
        # Incomplete stages retain their existing maximum request allowance.
        qcost[name]=max(12. if name!='tool_use' else 16.,
                        1.6*max(observed)+5.) if observed else QUALITY_LIMITS[name]
    stages['quality']=sum(qcost.values())+7.  # existing quality deadline guard
    total=math.ceil(sum(stages.values())+max(15.,.12*sum(stages.values())))
    return {'policy':POLICY,'stages_seconds':stages,'quality_seconds':qcost,
            'required_seconds':total,'source_experiment_ids':[r.get('id') for r in source],
            'basis':'exact configuration' if exact else 'same execution class' if same else 'conservative cold-start prior',
            'rate_prior':{'gen':gen,'prefill':prefill},
            'unknown_quality_stages':[k for k in QUALITY_NAMES if not quality[k]]}

def remaining(end,wall,cleanup,clock=time.monotonic,wall_clock=time.time):
    return max(0.,min(end-clock(),wall-wall_clock())-cleanup)

def estimate_screen(config,rows,extended=False):
    """Workload-cost allowance; no scientific inference from unseen timing."""
    plan=estimate_validation(config,rows); stages=plan['stages_seconds']
    names=['initialization','warmup','screen_512_1','verification','cleanup']
    if extended: names+=['screen_512_2','cold_2048']
    else: names+=['screen_512_2']  # sufficient for named references too
    cost=sum(stages[k] for k in names)
    return {'required_seconds':math.ceil(max(40.,cost*1.25+8.)), 'basis':plan['basis'], 'stages_seconds':{k:stages[k] for k in names}}

def decision(config,rows,available,reserve=0.,purpose='final'):
    estimate=estimate_validation(config,rows)
    need=estimate['required_seconds']
    # Preserve the estimate for the priority work, and do not start a
    # mandatory sequence if only a knowingly incomplete budget fits.
    allowance=max(0.,available-reserve-2.)
    allowed=allowance>=need
    # Extra margin where possible, without consuming another reserved final.
    seconds=min(allowance,max(need,math.ceil(need*1.2))) if allowed else 0.
    return {'purpose':purpose,'config':dict(config),'remaining_seconds':available,
            'reserved_for_other_seconds':reserve,'estimate':estimate,
            'allocated_seconds':seconds,'status':'admitted' if allowed else 'not_run',
            'reason':'Required workload estimate fits authorized remaining budget' if allowed else 'Insufficient budget for estimated complete mandatory workload'}

def criteria(row,reference,guard_valid):
    """Mirror the existing scientific gates; diagnostics never confer status."""
    d=row['data']; ev=d.get('evidence',{}); q=d.get('quality',[]); out=[]
    def add(name,status,reason=''):
        out.append({'criterion':name,'status':status,'reason':reason})
    add('successful_execution','passed' if row['status']=='ok' else 'failed',d.get('reason') or row['status'])
    add('independent_cleanup','passed' if guard_valid else 'failed' if d.get('guard') else 'missing','Existing supervisor termination predicate')
    for k in ('context_verified','gpu_placement_verified','kv_precision_log_evidence','kv_placement_verified'):
        add(k,'passed' if ev.get(k) is True else 'failed' if k in ev else 'missing')
    add('runtime_mismatches','passed' if not ev.get('runtime_mismatches') else 'failed',str(ev.get('runtime_mismatches',{})))
    if row['config'].get('speculative')=='draft-mtp':
        add('mtp_acceptance_verified','passed' if ev.get('mtp_acceptance_verified') is True else 'failed' if 'mtp_acceptance_verified' in ev else 'missing')
    add('two_cold_512_repeats','passed' if len(d.get('screen',[]))>=2 else 'not_run',f"{len(d.get('screen',[]))}/2 recorded")
    for n in (2048,8192):
        present=any(m.get('total_prompt_tokens')==n for m in d.get('long',[]))
        add(f'cold_{n}','passed' if present else 'not_run',d.get('stage_reasons',{}).get(f'cold_{n}',''))
    add('weighted_final_metrics','passed' if d.get('final_metrics') is not None else 'missing','No substitution of short metrics')
    for i,name in enumerate(QUALITY_NAMES):
        record=next((x for x in q if x.get('name')==name),q[i] if i<len(q) and 'name' not in q[i] else None)
        status=record.get('status') if record else None
        add('quality_'+name,{'pass':'passed','fail':'failed','error':'failed','not_run':'not_run'}.get(status,'missing'),
            (record.get('reason') or record.get('error') or '') if record else d.get('stage_reasons',{}).get('quality','No record'))
    for k in ('gen','prefill'):
        v=d.get('spread',{}).get(k); m=d.get('metrics',{}).get(k)
        add('repeat_spread_'+k,'passed' if v and finite_positive(m) and (v[1]-v[0])/max(.001,m)<=.12 else 'failed' if v and finite_positive(m) else 'missing')
    if reference is not None:
        add('primary_reference_qualified','passed' if reference else 'missing','Independent primary reference must satisfy the same gate')
    counts=dict(Counter(x['status'] for x in out))
    return {'criteria':out,'counts':counts,'stage_durations_seconds':dict(d.get('stage_durations',{})),
            'stage_reasons':dict(d.get('stage_reasons',{})),'schedule':d.get('validation_schedule')}

def retryable(row):
    """Only a successful, safely closed but incomplete workload is retryable."""
    if not row or row.get('status')!='ok': return False
    from adapter import guard_measurement_valid
    if not guard_measurement_valid(row['data'].get('guard')): return False
    d=row['data']; q=d.get('quality',[])
    if any(x.get('status') not in ('pass','not_run') for x in q): return False
    if any(d.get('evidence',{}).get(k) is not True for k in ('context_verified','gpu_placement_verified','kv_precision_log_evidence','kv_placement_verified')): return False
    if d.get('evidence',{}).get('runtime_mismatches'): return False
    return d.get('final_metrics') is None or len(q)!=7 or any(x.get('status')=='not_run' for x in q)
