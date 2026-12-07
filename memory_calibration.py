"""Read-only, local allocation evidence; never changes admission or launches inference."""
import argparse
import json
import math
import re
import sqlite3
from pathlib import Path
from contextlib import closing
from research_campaign import VERSIONS, PROTOCOL, valid_screen_observation

SCHEMA='memory-calibration-v1'
CGROUP_FIELDS=('current','anon','file','file_mapped','shmem','unevictable','kernel','inactive_file','active_file')
ESTIMATE_FIELDS=('host_bytes','host_budget_bytes','host_full_residency_upper_bytes',
                 'vram_bytes','vram_budget_bytes','regular_kv_bytes','indexer_cache_bytes',
                 'recurrent_state_bytes','scratch_bytes','host_pinned_graph_subset_bytes_bound',
                 'gpu_device_staging_bytes_bound','draft_kv_bytes_bound','draft_indexer_bytes_bound')
def number(x):
    return x if type(x) in (int,float) and math.isfinite(x) and x>=0 else None

def gpu_temperatures(sample,pci):
    temps=sample.get('temps',{})
    if not pci or not isinstance(temps,dict): return []
    return [v for k,v in temps.items() if isinstance(k,str) and k.startswith('amdgpu|')
            and len(k.split('|'))>=3 and pci in k.split('|')[1] and number(v) is not None]

def peaks(samples,pci=None,*,device_memory=True):
    """Streaming sampled peaks, not simultaneous allocations or exact maxima."""
    cgroup={k:None for k in CGROUP_FIELDS}; gpu={k:None for k in ('vram_used','gtt_used')}
    counts={'samples':0,'owned_cgroup':0,'mapped_gpu':0,'mapped_gpu_temperature':0}
    max_gpu_temperature=None
    def update(target,key,val):
        val=number(val)
        if val is not None: target[key]=max(val,target[key]) if target[key] is not None else val
    for s in samples:
        if not isinstance(s,dict): raise ValueError('Malformed telemetry sample')
        counts['samples']+=1
        cg=s.get('owned_cgroup_memory')
        if isinstance(cg,dict) and number(cg.get('current')) is not None:
            counts['owned_cgroup']+=1
            for k in cgroup: update(cgroup,k,cg.get(k))
        if pci:
            matches=[g for g in s.get('gpus',[]) if isinstance(g,dict) and g.get('pci')==pci]
            if len(matches)==1:
                counts['mapped_gpu']+=1
                if device_memory:
                    for k in gpu: update(gpu,k,matches[0].get(k))
            values=gpu_temperatures(s,pci)
            if values:
                counts['mapped_gpu_temperature']+=1
                max_gpu_temperature=max(values+[max_gpu_temperature] if max_gpu_temperature is not None else values)
    return dict(counts=counts,cgroup_sampled_peak_bytes=cgroup,
                mapped_gpu_sampled_device_total_peak_bytes=gpu,
                mapped_gpu_sampled_max_temperature_c=max_gpu_temperature)

def read_samples(path):
    # Reject corrupt/truncated input instead of quietly turning it into a peak.
    with path.open('rb') as f:
        while True:
            line=f.readline(1024*1024+1)
            if not line: break
            if len(line)>1024*1024 or not line.endswith(b'\n'):
                raise ValueError('Oversized or incomplete telemetry record')
            yield json.loads(line)

def compare(row,samples,pci=None):
    d=row['data']; c=row['config']; a=d.get('allocation_estimate') or {}
    host={k:number(a.get(k)) for k in ESTIMATE_FIELDS}
    scope='gpu' if c.get('gpu_layers',0)>0 else 'cpu_only'
    mtp=c.get('speculative')=='draft-mtp'
    observed=peaks(samples,pci,device_memory=scope=='gpu')
    valid=valid_screen_observation(row)
    p=d.get('guard',{}).get('peak',{})
    recorded={k:number(p.get(k)) for k in ('max_cgroup_memory','max_vram_used','max_gtt_used')}
    if scope=='cpu_only':
        recorded['max_vram_used']=None; recorded['max_gtt_used']=None
    actual=observed['cgroup_sampled_peak_bytes']['current']
    # Preserve separate sources. A missing field or discrepancy is not evidence
    # for reducing memory reserves. GPU total usage includes other processes.
    consistency=(actual==recorded['max_cgroup_memory'] if actual is not None and
                 recorded['max_cgroup_memory'] is not None else None)
    residual=(actual-host['host_bytes'] if valid and consistency is True and
              host['host_bytes'] is not None else None)
    cache=d.get('evidence',{}).get('qwen4exp_allocations',{})
    cache_evidence={}
    if valid and isinstance(cache,dict) and cache.get('verified') is True:
        caches=cache.get('caches',{})
        for k in ('target_regular','target_indexer','draft_regular','draft_indexer'):
            if isinstance(caches.get(k),dict):
                cache_evidence[k]={x:number(caches[k].get(x)) for x in ('k_bytes','v_bytes','host_buffer_bytes','gpu_buffer_bytes')}
        cache_evidence['recurrent']={'host_buffer_bytes':number(cache.get('recurrent_host_buffer_bytes')),
                                    'gpu_buffer_bytes':number(cache.get('recurrent_gpu_buffer_bytes'))}
        cache_evidence['compute_allocations']=[{k:number(x.get(k)) for k in ('host_bytes','device_bytes')}
            for x in cache.get('compute_allocations',[]) if isinstance(x,dict)]
    return {'experiment_id':row['id'],'status':row['status'],'scope':scope,'mtp':mtp,
            'screen_evidence_valid':valid,'allocation_estimate_bytes':host,
            'observed':observed,'watchdog_recorded_peak_bytes':recorded,
            'cgroup_peak_sources_agree':consistency,
            'sampled_cgroup_minus_estimated_host_bytes':residual,
            'verified_logged_cache_buffer_bytes':cache_evidence,
            'interpretation':'Diagnostic only; category peaks overlap and may occur at different times. GPU totals are not owned allocation. No admission changes or cross-class extrapolation.'}

def admission_summary(plan):
    """Describe the recorded static audit, not a physical allocation experiment."""
    groups={}
    for candidate in plan.get('candidates',[]):
        config=candidate.get('config') or {}; a=candidate.get('allocation') or {}
        name=('gpu' if config.get('gpu_layers',0)>0 else 'cpu')+('_mtp' if config.get('speculative')=='draft-mtp' else '_no_mtp')
        group=groups.setdefault(name,{'evaluated':0,'admitted':0,'blocked':0,'unknown_estimates':0,
                                     'nearest_blocked':None})
        group['evaluated']+=1
        if candidate.get('admissible') is True:
            group['admitted']+=1
            continue
        group['blocked']+=1
        host,host_budget,vram,vram_budget=(number(a.get(k)) for k in ('host_bytes','host_budget_bytes','vram_bytes','vram_budget_bytes'))
        if None in (host,host_budget,vram,vram_budget):
            group['unknown_estimates']+=1
            continue
        h=max(0,host-host_budget); v=max(0,vram-vram_budget)
        item={'config':config,'reason':candidate.get('reason'),'host_excess_bytes':h,'vram_excess_bytes':v,
              'host_estimate_bytes':host,'host_budget_bytes':host_budget,'vram_estimate_bytes':vram,'vram_budget_bytes':vram_budget}
        old=group['nearest_blocked']
        if old is None or h+v<old['host_excess_bytes']+old['vram_excess_bytes']:
            group['nearest_blocked']=item
    return {'schema':SCHEMA,'kind':'recorded_static_admission_audit','groups':groups,
            'scope':'bounded candidate design; admission violations are estimates, not measured allocation failures'}

def reports(output,rid):
    if not re.fullmatch(r'\d{8}-\d{6}-[0-9a-f]{8}',rid):
        raise ValueError('Specify an actual Autoference run ID')
    output=Path(output).resolve()
    dbpath=output/'experiments.sqlite3'
    with closing(sqlite3.connect(dbpath.as_uri()+'?mode=ro',uri=True)) as db:
        db.row_factory=sqlite3.Row
        run=db.execute('SELECT * FROM runs WHERE id=?',(rid,)).fetchone()
        if not run or run['status']=='running' or run['ended'] is None:
            raise ValueError('Run not found or not finished')
        m=json.loads(run['metadata'])
        if (m.get('version') not in VERSIONS or m.get('signature')!=run['signature'] or
                m.get('protocol')!=PROTOCOL+'-'+str(m.get('kv_cache'))):
            raise ValueError('Not a reviewed local v6 Autoference run')
        yield {'schema':SCHEMA,'run_id':rid,'version':m['version'],'protocol':m['protocol'],
               'context_capacity':m.get('context'),'scope':'local diagnostic; not an admission calibration certificate'}
        pci=(m.get('safe_gpu') or {}).get('pci')
        initial=m.get('initial_telemetry') or {}
        yield {'schema':SCHEMA,'kind':'recorded_initial_gpu_telemetry',
               'mapped_gpu_present':bool(pci),
               'devices':[{'pci':g.get('pci'),'driver':g.get('driver'),
                   'temperature_sensor_count':len(gpu_temperatures(initial,g.get('pci'))),
                   'vram_total_bytes':number(g.get('vram_total')),
                   'vram_used_bytes':number(g.get('vram_used'))}
                   for g in initial.get('gpus',[]) if isinstance(g,dict)],
               'scope':'initial recorded snapshot, not a session-wide peak'}
        plan_path=output/rid/'allocation-plan.json'
        if plan_path.is_file():
            try:
                # The runtime's original allocation audit is bounded to 4096 candidates.
                with plan_path.open('rb') as f:
                    raw=f.read(64*1024**2+1)
                if len(raw)>64*1024**2: raise ValueError('Allocation audit too large')
                plan=json.loads(raw)
                if len(plan.get('candidates',[]))>4096: raise ValueError('Unexpected allocation audit size')
                yield admission_summary(plan)
            except (OSError,ValueError,TypeError,AttributeError):
                yield {'schema':SCHEMA,'kind':'recorded_static_admission_audit','error':'invalid or unreadable'}
        else:
            yield {'schema':SCHEMA,'kind':'recorded_static_admission_audit','error':'missing'}
        for r in db.execute('SELECT * FROM experiments WHERE run_id=? ORDER BY id',(rid,)):
            row=dict(r); row['config']=json.loads(row['config']); row['data']=json.loads(row['data']); row['key']=row['config_key']
            if row['signature']!=run['signature']:
                yield {'experiment_id':row['id'],'error':'inconsistent experiment signature'}; continue
            path=output/rid/'experiments'/f"{row['id']:05d}"/'telemetry.jsonl'
            if not path.is_file():
                yield dict(compare(row,[],pci),telemetry_status='missing'); continue
            try:
                result=compare(row,read_samples(path),pci)
            except (OSError,ValueError,TypeError):
                yield {'experiment_id':row['id'],'error':'unreadable or invalid telemetry'}; continue
            yield dict(result,telemetry_status='read')

def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output-dir',type=Path,required=True)
    parser.add_argument('--run-id',required=True)
    a=parser.parse_args()
    for r in reports(a.output_dir,a.run_id):
        print(json.dumps(r,allow_nan=False))

if __name__=='__main__': main()
