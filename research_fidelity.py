"""Prospective independent fidelity selection; no change to final qualification."""
import math
from scheduling import compatible, finite_positive
from research_campaign import valid_screen_observation

LEVELS=(2048,8192)
POLICY='independent-fidelity-v1'

def valid_request(m,n):
    return (isinstance(m,dict) and all(type(m.get(k)) is int and m[k]==v for k,v in
            {'total_prompt_tokens':n,'prompt_tokens':n,'cached_tokens':0,'generated_tokens':64,'stream_token_count':64}.items())
            and all(finite_positive(m.get(k)) for k in ('gen','prefill','wall')))

def request_allowance(n,samples):
    """Slowest recorded rates with an extrapolation margin, not a guarantee."""
    if not samples or any(not finite_positive(s.get(k)) for s in samples for k in ('gen','prefill')):
        return None
    return math.ceil(1.7*(n/min(s['prefill'] for s in samples)+64/min(s['gen'] for s in samples))+15)

def plan(config,rows,context,available):
    """Choose a separately budgeted request before observing the candidate score."""
    counts={n:0 for n in LEVELS}
    samples=[]
    for row in rows:
        if not row.get('resume_timing_eligible',True) or not compatible(config,row['config']) or not valid_screen_observation(row):
            continue
        for m in row['data']['screen']+row['data'].get('long',[]):
            for n in (512,*LEVELS):
                if valid_request(m,n):
                    samples.append(m)
                    if n in counts: counts[n]+=1
                    break
    out={'policy':POLICY,'selected_tokens':None,'required_seconds':0,
         'compatible_request_counts':counts,'basis':'selection before candidate screening result'}
    if not samples:
        return dict(out,reason='no_comparable_token_accounted_cost')
    order=sorted(LEVELS,key=lambda n:(counts[n],n)) if counts[2048] else [2048]
    for n in order:
        if n+64>=context: continue
        seconds=request_allowance(n,samples)
        if seconds is not None and seconds<=140 and seconds+10<=available:
            return dict(out,selected_tokens=n,required_seconds=seconds+10,
                        reason='compatible observed cost fits independent fidelity reserve')
    return dict(out,reason='no_fidelity_fits_context_request_limit_and_remaining_reserve')
