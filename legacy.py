"""Read-only hypothesis import: never execute historical commands or reuse their scores."""
import csv, json, pathlib, shlex, time, math
from catalog import norm,key,numeric_bounds,numeric_contains
P=pathlib.Path
ALIASES={
 'threads':('threads','n_threads','t'), 'threads_batch':('threads_batch','n_threads_batch','tb'),
 'gpu_layers':('gpu_layers','n_gpu_layers','ngl'), 'batch':('batch','batch_size','n_batch','b'),
 'ubatch':('ubatch','ubatch_size','n_ubatch','ub'), 'poll':('poll',), 'poll_batch':('poll_batch',),
 'flash':('flash','flash_attn','flash_attention'), 'repack':('repack',), 'cpu_moe':('cpu_moe',),
 'n_cpu_moe':('n_cpu_moe','ncmoe'), 'kv_offload':('kv_offload','kvo'), 'op_offload':('op_offload',),
 'load_mode':('load_mode',), 'lazy_mode':('lazy_mode',), 'host_buffer':('host_buffer',),
 'moe_cache':('moe_cache','moe_cache_mib'), 'speculative':('speculative','spec_type'),
 'draft_max':('draft_max','spec_draft_n_max','draft_n_max','draft_max_tokens'),
 'draft_ubatch':('draft_ubatch','spec_draft_n_ubatch'), 'draft_threads':('draft_threads','threads_draft','spec_draft_threads'),
 'draft_device':('draft_device',), 'affinity':('affinity',),
}
FLAGS={ '--threads':'threads','-t':'threads','--threads-batch':'threads_batch','-tb':'threads_batch', '--gpu-layers':'gpu_layers','--n-gpu-layers':'gpu_layers','-ngl':'gpu_layers', '--batch-size':'batch','-b':'batch','--ubatch-size':'ubatch','-ub':'ubatch','--poll':'poll','--poll-batch':'poll_batch','--flash-attn':'flash','-fa':'flash','--n-cpu-moe':'n_cpu_moe','--load-mode':'load_mode','--lazy-mode':'lazy_mode','--moe-cache-mib':'moe_cache','--spec-type':'speculative','--spec-draft-n-max':'draft_max','--spec-draft-n-ubatch':'draft_ubatch','--spec-draft-threads':'draft_threads','--threads-draft':'draft_threads'}
BOOL_FLAGS={'--no-op-offload':('op_offload',False),'--op-offload':('op_offload',True),'--no-kv-offload':('kv_offload',False),'--kv-offload':('kv_offload',True),'--cpu-moe':('cpu_moe',True),'--no-repack':('repack',False),'--repack':('repack',True),'--no-host':('host_buffer',False),'--mmap':('load_mode','mmap'),'--no-mmap':('load_mode','none')}

def asdict(value):
    if isinstance(value,dict): return value
    if isinstance(value,str) and len(value)<=100000:
        try: d=json.loads(value); return d if isinstance(d,dict) else {}
        except ValueError: return {}
    return {}

def command_values(cmd):
    if isinstance(cmd,str):
        if len(cmd)>100000: return {}
        try: cmd=shlex.split(cmd)
        except ValueError: return {}
    if not isinstance(cmd,list) or len(cmd)>1000 or not all(isinstance(x,str) for x in cmd): return {}
    out={}; i=0
    while i<len(cmd):
        flag,sep,val=cmd[i].partition('=')
        if flag in BOOL_FLAGS: k,v=BOOL_FLAGS[flag]; out[k]=v
        elif flag in FLAGS and (sep or i+1<len(cmd)):
            if not sep: i+=1; val=cmd[i]
            out[FLAGS[flag]]=val
        i+=1
    return out

def approved_value(v,choices):
    for x in choices:
        if type(x) is bool:
            if type(v) is bool and v==x: return x
            if str(v).strip().lower() in (('true','1','yes','on') if x else ('false','0','no','off')): return x
        elif type(x) is int:
            try:
                if not isinstance(v,bool) and float(v)==x: return x
            except (TypeError,ValueError,OverflowError): pass
        elif isinstance(v,str) and v.strip().lower()==x.lower(): return x
    return None

def hypothesis(record,space,base,topo):
    if not isinstance(record,dict): return None
    merged=dict(record)
    for name in ('parameters','params','settings','configuration','config','data'):
        obj=asdict(record.get(name)); merged.update(obj)
        if name=='data': merged.update(asdict(obj.get('config')))
    for name in ('command','cmd','server_command','replay_command','argv','args'):
        merged.update(command_values(merged.get(name)))
    merged={str(k).lower().replace('-','_'):v for k,v in merged.items()}
    for neg,pos in [('no_op_offload','op_offload'),('no_kv_offload','kv_offload'),('no_host','host_buffer'),('no_repack','repack')]:
        if neg in merged:
            v=approved_value(merged[neg],[False,True]);
            if v is not None: merged[pos]=not v
    c=dict(base); recognized=0
    for k,names in ALIASES.items():
        if k not in space: continue
        for name in names:
            if name in merged:
                value=approved_value(merged[name],space[k])
                if value is None and k in numeric_bounds(space):
                    try:
                        v=merged[name]; parsed=int(v)
                        if not isinstance(v,bool) and float(v)==parsed and numeric_contains(space,k,parsed): value=parsed
                    except (ValueError,TypeError,OverflowError): pass
                if value is not None: c[k]=value; recognized+=1; break
    return norm(c,topo) if recognized else None

def import_hypotheses(root,deadline,space,base,topo):
    found=[]; seen={key(base)}; inventory=[]
    if not root.is_dir(): return found,inventory
    def ingest(obj,path):
        if len(found)>=60: return
        if isinstance(obj,dict):
            if str(obj.get('status','')).lower() in ('unsafe','error','timeout','failed','abandoned'): return
            c=hypothesis(obj,space,base,topo)
            if c is not None and key(c) not in seen:
                found.append({'config':c,'source':str(path),'used_for_ranking':False}); seen.add(key(c))
        elif isinstance(obj,list):
            for x in obj[:200]: ingest(x,path)
    for path in root.rglob('*'):
        if time.monotonic()>deadline or len(inventory)>=80: break
        if path.name not in ('summary.csv','results.jsonl','selection.json','manifest.json') or not path.is_file(): continue
        rec={'path':str(path),'used_for_ranking':False}; before=len(found)
        try:
            # Bound memory and time even for malformed or huge local files.
            with open(path,'r',encoding='utf-8',errors='replace') as f: content=f.read(1024*1024)
            if path.suffix=='.csv':
                for row in csv.DictReader(content.splitlines()):
                    if time.monotonic()>deadline: break
                    ingest(row,path)
            elif path.suffix=='.jsonl':
                for line in content.splitlines():
                    if time.monotonic()>deadline: break
                    try: ingest(json.loads(line),path)
                    except ValueError: pass
            else:
                obj=json.loads(content); ingest(obj,path)
                if isinstance(obj,dict):
                    for k in ('best','selection','baseline','best_config','best_observed_not_quality_certified','validated_smoke_winners'):
                        val=obj.get(k)
                        if isinstance(val,dict):
                            ingest(val,path)
                            for v in val.values(): ingest(v,path)
            rec['hypotheses']=len(found)-before
        except (OSError,ValueError,csv.Error) as e: rec['warning']=str(e)[:200]
        inventory.append(rec)
    return found,inventory
