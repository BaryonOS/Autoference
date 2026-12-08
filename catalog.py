"""Curated semantics + dynamic local help discovery, never execute unknown options."""
import re, json, random, math, collections
from functools import lru_cache
from hardware import G
SOURCE='https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md'
KNOWN={
 'threads':(['--threads'],'CPU generatie-threads','A','CPU-affiniteit begrenst waarden'),
 'threads_batch':(['--threads-batch'],'CPU prefill-threads','A','CPU-affiniteit begrenst waarden'),
 'batch':(['--batch-size'],'Logische batch','B','ubatch <= batch'),
 'ubatch':(['--ubatch-size'],'Fysieke microbatch','B','geheugenraming'),
 'poll':(['--poll'],'CPU polling percentage','A','0–50'),
 'poll_batch':(['--poll-batch'],'Prefill polling','A','0–50'),
 'flash':(['--flash-attn'],'Attention-kernel','B','off alleen bij ruime scratch-marge'),
 'repack':(['--repack','--no-repack'],'Gewichtsherpakking','B','extra RAM voor repack'),
 'gpu_layers':(['--n-gpu-layers','--gpu-layers'],'Aantal GPU-lagen','B','dedicated AMD met telemetrie en tensorbewuste allocatiegrens'),
 'cpu_moe':(['--cpu-moe'],'Experts op CPU','B','MoE model en veilige GPU-offload'),
 'affinity':([], 'CPU-cachetopologie, fysieke/logische cores','A','OS-affiniteit, gereserveerde cores'),
 'load_mode':(['--mmap','--no-mmap','--load-mode','--direct-io'],'Model laden','A','mmap, none en dio; conservatieve piekraming; nooit mlock'),
 'kv_cache':(['--cache-type-k','--cache-type-v'],'KV-precisie','C','Q8_0 referentie; F16 uitsluitend afzonderlijke sessie'),
 'speculative':(['--spec-type'],'Speculative decoding','B','gebundelde MTP-head, lokale ondersteuning, echte acceptatietellers'),
 'tensor_placement':(['--override-tensor'],'Tensorplaatsing','B','niet automatisch: tensors/allocatieplan valideren'),
 'moe_cache':(['--moe-cache-mib'],'Expert caching MiB','B','begrensd GPU-geheugen en CPU-experts'),
 'multi_gpu':(['--tensor-split','--split-mode'],'Multi-GPU','B','uitgesteld: device mapping en isolatie'),
 'host_buffer':(['--no-host'],'Hostbuffers','B','GPU, conservatieve allocatiegrens'),
 'direct_io':(['--load-mode','--direct-io'],'Direct I/O','A','onderdeel load_mode wanneer lokale syntax bevestigd'),
 'context_checkpoint':(['--ctx-checkpoints','--swa-checkpoints'],'Checkpoints','A','v1 uit wegens potentiële duplicatie'),
 'prefix_cache':(['--cache-prompt','--cache-ram'],'Prefix caching','B','v1 request cold/warm apart; RAM-cache uit'),
 'numa':(['--numa'],'NUMA','A','uitgesteld: NUMA/CPU-affiniteit-interacties'),
 'compile':([], 'Compilers, LTO, PGO, SIMD, andere backends','B','uitgesteld: geen builds/downloads'),
 'system':([], 'ZRAM, Zswap, HugePages, scheduler, energieprofielen','A','uitgesteld: geen systeemwijzigingen'),
 'other_hw':([], 'NPU, TPU, FPGA, remote, Apple, Intel, NVIDIA','B','adapters nog niet geïmplementeerd'),
}
KNOWN.update({
 'kv_offload':(['--kv-offload','--no-kv-offload'],'KV-cacheplaatsing','B','GPU en per-layer KV-budget'),
 'op_offload':(['--op-offload','--no-op-offload'],'Host tensoroperaties offloaden','B','expliciet aan/uit'),
 'lazy_mode':(['--lazy-mode'],'Lazy tensor loading','A','alleen mmap; volledige hostreserve'),
 'n_cpu_moe':(['--n-cpu-moe'],'Experts eerste N lagen op CPU','B','geverifieerde expert-tensornamen'),
 'draft_max':(['--spec-draft-n-max'],'MTP draftlengte','B','alleen MTP'),
 'draft_ubatch':(['--spec-draft-n-ubatch'],'MTP microbatch','B','alleen MTP'),
 'draft_device':(['--spec-draft-device','--device-draft'],'MTP device','B','uitgesteld voor gebundelde MTP: targetmodel wordt gedeeld'),
 'draft_threads':(['--spec-draft-threads','--threads-draft'],'MTP threads','B','affinity begrensd'),
})
ACTIVE={'threads','threads_batch','batch','ubatch','poll','poll_batch','flash','repack','gpu_layers','cpu_moe','affinity','load_mode','lazy_mode','kv_cache','kv_offload','op_offload','n_cpu_moe','host_buffer','moe_cache','speculative','draft_max','draft_ubatch','draft_threads'}
_DECL=re.compile(r'^(?P<indent>[ \t]*)(?P<body>--?[A-Za-z0-9][A-Za-z0-9_-]*(?=\s|,|$).*)$')
_FLAG=re.compile(r'(?<!\S)--?[A-Za-z0-9][A-Za-z0-9_-]*(?=\s|,|$)')
_VALUE=re.compile(r'[a-z0-9][a-z0-9_+.-]*')

@lru_cache(maxsize=8)
def help_blocks(helptext):
    """Parse option declarations, aliases, and continuation descriptions.

    llama.cpp prints headers at column zero and descriptions at column 40.
    Compact older/test formats may declare several flags on one line.
    An indented reference to another flag is not an option declaration.
    """
    lines=helptext.expandtabs(8).splitlines()
    declared=[len(m['indent']) for l in lines if (m:=_DECL.match(l))]
    base=min(declared,default=0); groups=[]; current=[]
    for line in lines:
        m=_DECL.match(line)
        if not m or len(m['indent'])!=base:
            if current:
                if not line.strip(): current=[]
                elif line.startswith(' '*(base+1)): current[-1]['description'].append(line.strip())
                else: current=[]
            continue
        header=m['body']; desc=''
        # Wide columns delimit prose, except comma-separated alias padding.
        for gap in re.finditer(r' {2,}',header):
            before=header[:gap.start()].rstrip(); after=header[gap.end():]
            if before.endswith(',') or not after or after.startswith('-'): continue
            header,desc=before,after; break
        matches=list(_FLAG.finditer(header)); current=[]
        for i,match in enumerate(matches):
            end=matches[i+1].start() if i+1<len(matches) else len(header)
            hint=header[match.end():end].strip()
            flag=match.group()
            if i and header[matches[i-1].end():match.start()].strip()==',':
                current[-1]['aliases'].append(flag)
                current[-1]['hint']=hint.rstrip(',').strip()
            else:
                item={'aliases':[flag],'hint':hint.rstrip(',').strip(),'description':[]}
                groups.append(item); current.append(item)
        if current and desc: current[-1]['description'].append(desc)
    out={}
    for item in groups:
        hint=item['hint']; desc=item['description']; values=set()
        def add_list(value):
            v=value.strip().strip('[]{}()')
            parts=[p.strip().strip("'\"") for p in re.split(r'[,|/]',v)]
            if parts and all(_VALUE.fullmatch(p) for p in parts):
                values.update(parts)
        if any(ch in hint for ch in '|,/') or (hint.startswith(('[','{')) and hint.endswith((']','}'))):
            add_list(hint)
        for j,line in enumerate(desc):
            bullet=re.match(r'^-\s+([a-z0-9][a-z0-9_+.-]*)\s*:',line)
            if bullet: values.add(bullet[1])
            allowed=re.match(r'^(?:allowed|supported|valid|possible)\s+(?:values|types)\s*:\s*(.*)',line,re.I)
            if allowed:
                value=allowed[1]
                for following in desc[j+1:]:
                    if not value.rstrip().endswith(','): break
                    value+=' '+following
                add_list(value)
        block={'aliases':tuple(item['aliases']),'hint':hint,'description':'\n'.join(desc),'values':frozenset(values)}
        for flag in item['aliases']:
            old=out.get(flag)
            if old:
                block=dict(block,values=old['values']|block['values'],aliases=tuple(dict.fromkeys(old['aliases']+block['aliases'])),
                           description=old['description']+'\n'+block['description'])
            out[flag]=block
    return out

def has(helptext,flag): return flag in help_blocks(helptext)
def first(helptext,flags): return next((f for f in flags if has(helptext,f)),None)
def option_values(helptext,flag): return help_blocks(helptext).get(flag,{}).get('values',frozenset())
def supports_value(helptext,flag,value): return value in option_values(helptext,flag)
def cache_precision_supported(helptext,flag,precision):
    # Older help may only expose TYPE. Preserve the existing precision/log
    # gates, but never override an explicitly incompatible enumerated domain.
    values=option_values(helptext,flag)
    return has(helptext,flag) and (not values or precision in values)

def loading_modes(helptext):
    if has(helptext,'--load-mode'):
        return [v for v in ('mmap','none','dio') if supports_value(helptext,'--load-mode',v)]
    return [v for v,f in (('mmap','--mmap'),('none','--no-mmap')) if has(helptext,f)]

def lazy_modes(helptext):
    return [v for v in ('off','auto','on') if supports_value(helptext,'--lazy-mode',v)]

FIXED_RUNTIME={
    '--model':'Fixed selected GGUF identity','--host':'Loopback only','--port':'Owned loopback endpoint',
    '--ctx-size':'Fixed requested context capacity','--parallel':'One sequence',
    '--device':'Explicit CPU or verified dedicated GPU','--no-context-shift':'Context shifting disabled',
    '--fit':'Automatic parameter fitting disabled','--slots':'Context verification endpoint',
    '--no-webui':'Disable unused web interface','--api-key':'Local ephemeral endpoint credential',
    '--spec-draft-n-min':'Fixed minimum draft length when supported',
    '--spec-draft-sampling':'Fixed greedy draft sampling when declared',
    '--spec-draft-type-k':'Draft K precision fixed by admitted protocol',
    '--cache-type-k-draft':'Alias of draft K precision',
    '--spec-draft-type-v':'Draft V precision fixed by admitted protocol',
    '--cache-type-v-draft':'Alias of draft V precision',
    '--list-devices':'Read-only device enumeration','--verbose':'Read-only device-enumeration diagnostic',
    '--log-verbose':'Alias of diagnostic verbosity','--help':'Read-only capability discovery',
    '--verbosity':'Fixed runtime evidence level 4 for the reviewed revision',
    '--log-verbosity':'Alias of fixed runtime evidence verbosity','-lv':'Alias of fixed runtime evidence verbosity',
    '--version':'Read-only runtime identity discovery',
}

def register(helptext):
    entries=[]; matched=set()
    for key,(flags,desc,quality,req) in KNOWN.items():
        available=[f for f in flags if has(helptext,f)]; matched.update(available)
        entries.append({'name':key,'meaning':desc,'flags':flags,'detected':available,'quality_class':quality,'requirements':req,'conflicts':'Zie runtime constraint solver','safety':'Preflight + afzonderlijke supervisor' if key in ACTIVE else req,'estimated_test_seconds':'afgeleid uit eerdere duur' if key in ACTIVE else None,'source':SOURCE,'status':'candidate' if key in ACTIVE and (available or not flags) else 'deferred_or_unavailable'})
    # Only declared options, never flags mentioned in prose. Unknown options
    # remain inventory-only.
    for f,block in help_blocks(helptext).items():
        if (f.startswith('--') or f in FIXED_RUNTIME) and f not in matched:
            entries.append({'name':f,'meaning':block['description'][:500],'flags':[f],'detected':[f],
                'quality_class':'fixed' if f in FIXED_RUNTIME else 'unknown','requirements':FIXED_RUNTIME.get(f,'Manual semantic review required'),'conflicts':'not a search parameter',
                'safety':FIXED_RUNTIME.get(f,'Never execute unknown options'),'estimated_test_seconds':None,'source':'local llama-server --help','status':'fixed_runtime_control' if f in FIXED_RUNTIME else 'discovered_unverified'})
    for item in entries:
        item['help_blocks']=[{'flag':f,'aliases':list(help_blocks(helptext)[f]['aliases']),
            'hint':help_blocks(helptext)[f]['hint'],'description':help_blocks(helptext)[f]['description'],
            'declared_values':sorted(option_values(helptext,f))} for f in item['detected']]
    return entries

def mtp_capable(helptext,model):
    tail=model['meta'].get(model['arch']+'.nextn_predict_layers',0)
    return (type(tail) is int and 0<tail<model['layers'] and bool(model.get('nextn_tensors'))
        and {'none','draft-mtp'}<=option_values(helptext,'--spec-type')
        and has(helptext,'--spec-draft-n-max'))

class NumericSpace(dict):
    """Coarse design levels plus stable integer domains; no performance-based pruning."""
    def __init__(self,levels,bounds):
        super().__init__(levels); self.bounds=bounds

def numeric_bounds(s):
    return getattr(s,'bounds',{})

def numeric_contains(s,k,v):
    if k not in numeric_bounds(s): return any(type(v) is type(x) and v==x for x in s[k])
    lo,hi,step=numeric_bounds(s)[k]
    return type(v) is int and lo<=v<=hi and (v-lo)%step==0

def refine_numeric(s,history,rng):
    # Add a global sample, an uncovered interval midpoint, and local neighbors
    # from both high and low observations. Retain all previous levels.
    for k,(lo,hi,step) in numeric_bounds(s).items():
        levels=sorted(set(s[k])|{lo,hi})
        candidates={lo+step*rng.randrange((hi-lo)//step+1)}
        gaps=[(b-a,a,b) for a,b in zip(levels,levels[1:]) if b-a>step]
        if gaps:
            _,a,b=max(gaps); candidates.add(a+step*((b-a)//step//2))
        observations=[h['config'].get(k) for h in history if h.get('metrics')]
        for v in (observations[:2]+observations[-2:]):
            if type(v) is int:
                candidates.update((v-step,v+step))
        s[k]=sorted(set(levels)|{v for v in candidates if numeric_contains(s,k,v)})

def draw_value(s,k,rng,global_numeric=False):
    if global_numeric and k in numeric_bounds(s):
        lo,hi,step=numeric_bounds(s)[k]; return lo+step*rng.randrange((hi-lo)//step+1)
    return rng.choice(s[k])

def vram_budget(gpu):
    # Retain the former absolute 2 GiB allocation reserve and the independent
    # watchdog's 15% physical reserve; no fixed fraction of total allocation.
    if not gpu or type(gpu.get('vram_total')) is not int or type(gpu.get('vram_used')) is not int:
        return 0
    total,used=gpu['vram_total'],gpu['vram_used']
    if total<=0 or not 0<=used<=total: return 0
    return max(0,total-used-max(2*G,math.ceil(.15*total)))

def space(helptext,topo,model,estimate,cap,gpu,ctx):
    n=len(topo['affinity']['all']); p=len(topo['affinity']['physical'])
    sizes={len(v) for v in topo['affinity'].values()}; threads=sorted(sizes|{max(1,p//2),max(1,p),max(1,n//2),n}); d={'affinity':list(topo['affinity']),'threads':threads,'threads_batch':threads[:],'batch':[128,256,512],'ubatch':[32,64,128]}
    if has(helptext,'--poll'): d['poll']=[0,25,50]
    if has(helptext,'--poll-batch'): d['poll_batch']=[0,25,50]
    if supports_value(helptext,'--flash-attn','on'): d['flash']=[v for v in ('on','off','auto') if supports_value(helptext,'--flash-attn',v)] if estimate.get('kv_type')=='f16' else ['on']
    else: raise RuntimeError('Expliciete flash-attention on/off/auto-syntax niet herkend; veiligheidsraming niet betrouwbaar.')
    if has(helptext,'--no-repack') and has(helptext,'--repack'): d['repack']=[False,True]
    else: raise RuntimeError('Repack kan niet expliciet begrensd worden door deze build.')
    precision=estimate.get('kv_type','q8_0')
    if not all(cache_precision_supported(helptext,f,precision) for f in ('--cache-type-k','--cache-type-v')): raise RuntimeError('Requested cache precision not supported by declared options')
    d['kv_cache']=[precision]
    d['gpu_layers']=[0]; d['kv_offload']=[False]
    if gpu and first(helptext,['--n-gpu-layers','--gpu-layers']):
        # Do not reject CPU-MoE combinations based on full expert layer mass. Preflight each actual combination.
        layers=model['layers']; d['gpu_layers']=sorted(set([0,1,2,min(4,layers),min(8,layers),max(1,layers//4),max(1,layers//2),layers,layers+1]))
        if has(helptext,'--no-kv-offload'): d['kv_offload']=[False,True] # default on when no positive flag exists; clean environment and log verification
    # The presence of these conditional fields is a runtime/model capability,
    # not a claim that a GPU is currently admissible. CPU semantics stay fixed.
    offload=bool(first(helptext,['--n-gpu-layers','--gpu-layers']))
    if offload:
        layers=model['layers']
        if model.get('expert_bytes') and has(helptext,'--cpu-moe'): d['cpu_moe']=[False,True] if gpu else [False]
        if model.get('expert_bytes') and has(helptext,'--n-cpu-moe'): d['n_cpu_moe']=sorted(set([0,max(1,layers//2),max(1,layers-2),layers])) if gpu else [0]
        if 'cpu_moe' in d and has(helptext,'--moe-cache-mib'): d['moe_cache']=[0,128,256] if gpu else [0]
        if has(helptext,'--no-host'): d['host_buffer']=[True,False] if gpu else [True]
    if has(helptext,'--no-op-offload'): d['op_offload']=[True,False]
    d['load_mode']=loading_modes(helptext)
    if 'mmap' not in d['load_mode']: raise RuntimeError('Explicit supported mmap loading mode not found')
    modes=lazy_modes(helptext)
    if modes:
        if 'off' not in modes: d['load_mode']=['mmap']
        d['lazy_mode']=modes
    if mtp_capable(helptext,model):
        d['speculative']=['none','draft-mtp']; d['draft_max']=[1,2,3,5]
        if has(helptext,'--spec-draft-n-ubatch'): d['draft_ubatch']=[32,64]
        if first(helptext,['--spec-draft-threads','--threads-draft']): d['draft_threads']=d['threads'][:]
    if estimate.get('architecture')=='qwen4exp':
        if not supports_value(helptext,'--fit','off'):
            raise RuntimeError('Qwen4Exp requires verified explicit --fit off')
        # The reviewed cache/graph calculation assumes explicitly enabled Flash
        # Attention. The F16 non-flash layout is not yet a reviewed variant.
        d['flash']=['on']
        if 'lazy_mode' in d and estimate.get('ple_table_bytes'):
            # Explicit, source-backed CPU file mapping is a distinct reference.
            # The full-residency case remains in the search domain.
            d['lazy_mode']=[v for v in ('on','auto','off') if v in d['lazy_mode']]
    # Bounds are conservative engineering domains, not claims about engine maxima.
    # Every proposed value still undergoes current-telemetry allocation preflight.
    bounds={}
    limits={'gpu_layers':(0,model['layers']+1,1) if gpu else (0,0,1),
            'n_cpu_moe':(0,model['layers'],1),
            'batch':(32,max(512,min(ctx,cap//(2*1024**2))),32),
            'ubatch':(32,max(128,min(ctx,cap//(16*1024**2))),32),
            'moe_cache':(0,max(256,vram_budget(dict(gpu,vram_used=0))//1024**2 if gpu else 0),32),
            'draft_max':(1,32,1),
            'draft_ubatch':(32,max(64,min(ctx,cap//(16*1024**2))),32)}
    for k,(lo,hi,step) in limits.items():
        if k not in d or len(d[k])<=1: continue
        hi=lo+((max(hi,max(d[k]))-lo)//step)*step
        bounds[k]=(lo,hi,step)
    return NumericSpace(d,bounds)

def annotate_catalog(helptext,s,model,est,gpu):
    entries=register(helptext)
    conditions={
        'lazy_mode':'Explicit on/auto/off value labels required; lazy access is admitted only with mmap and no repack.',
        'load_mode':'Only explicitly supported mmap, none and dio are admitted; auto, mlock and mmap+mlock are excluded.',
        'flash':'Q8_0 and reviewed Qwen4Exp require explicit on.',
        'kv_cache':'Only the fixed requested K/V precision is allowed in one protocol.',
        'gpu_layers':'Requires safely mapped dedicated GPU and GPU layer option.',
        'kv_offload':'Requires safely mapped GPU and explicit negative option.',
        'cpu_moe':'Requires dedicated GPU, recognized routed expert tensors and supported option.',
        'n_cpu_moe':'Requires dedicated GPU and recognized routed expert tensors.',
        'moe_cache':'Requires CPU-MoE support and dedicated GPU budget.',
        'host_buffer':'Requires dedicated GPU and supported no-host option.',
        'speculative':'Requires matching model MTP metadata and declared none/draft-mtp values plus draft length option.',
        'draft_max':'Requires verified bundled MTP capability.',
        'draft_ubatch':'Requires verified bundled MTP capability and draft microbatch option.',
        'draft_threads':'Requires verified bundled MTP capability and draft thread option.',
    }
    for item in entries:
        name=item['name']; declared=sorted({v for b in item['help_blocks'] for v in b['declared_values']})
        if name in s:
            item['values']=s[name]; item['numeric_domain']=numeric_bounds(s).get(name)
            item['status']='enabled_in_search' if len(s[name])>1 else 'fixed'
            if declared:
                item['excluded_values']=[{'value':v,'reason':conditions.get(name,'Outside the approved protocol or semantic whitelist')} for v in declared if v not in s[name]]
            if len(s[name])==1:
                item['exclusion_reason']=conditions.get(name,'Fixed by current capability or protocol')
        else:
            item['exclusion_reason']=conditions.get(name,item['requirements'])
            if not item['detected'] and item['flags']: item['exclusion_reason']='Option declaration absent from local help. '+item['exclusion_reason']
            if item['status']=='candidate': item['status']='detected_not_admitted'
    return entries


# Only these fields have a reviewed no-op representation in build_command
# when the target is entirely CPU-resident. No draft or active field is removed.
CONFIG_COMPATIBILITY='inactive-gpu-fields-v1'
CPU_NEUTRAL_GPU_FIELDS={'cpu_moe':False,'host_buffer':True,'moe_cache':0,'n_cpu_moe':0}

def cpu_configuration(c):
    return (isinstance(c,dict) and type(c.get('gpu_layers')) is int
            and c['gpu_layers']==0 and c.get('kv_offload') is False)

def project_configuration(obj,space,topo):
    """Validate an explicit configuration; return a separate auditable view."""
    if not isinstance(obj,dict):
        raise RuntimeError('Configuration must be a JSON object')
    missing=sorted(set(space)-set(obj)); additional=sorted(set(obj)-set(space))
    c=dict(obj); inactive=[]; changes=[]; incompatible={}
    cpu=cpu_configuration(obj)
    for k in CPU_NEUTRAL_GPU_FIELDS:
        neutral=CPU_NEUTRAL_GPU_FIELDS[k]
        if cpu and k in obj:
            if type(obj[k]) is not type(neutral) or obj[k]!=neutral:
                incompatible[k]='active or non-neutral value in CPU-only configuration'
            else:
                inactive.append(k)
        if k in additional and cpu and k in inactive:
            del c[k]; changes.append({'parameter':k,'action':'omit_inactive','value':neutral})
        if k in missing and cpu and numeric_contains(space,k,neutral):
            c[k]=neutral; inactive.append(k)
            changes.append({'parameter':k,'action':'restore_inactive_default','value':neutral})
    for k in sorted(set(space)&set(c)):
        v=c[k]
        if k in ('threads','threads_batch','draft_threads'):
            if type(v) is not int or v<(0 if k=='draft_threads' else 1) or v>len(topo['affinity']['all']):
                incompatible[k]='thread count outside current CPU domain'
        elif not numeric_contains(space,k,v):
            incompatible[k]='value outside current capability domain'
    remaining_missing=sorted(set(space)-set(c))
    remaining_additional=sorted(set(c)-set(space))
    if not remaining_missing and not remaining_additional and not incompatible:
        try:
            canonical=norm(c,topo)
            for k,v in c.items():
                if type(canonical[k]) is not type(v) or canonical[k]!=v:
                    incompatible[k]='not canonical under current conditional semantics'
        except (KeyError,TypeError,ValueError):
            incompatible['configuration']='invalid affinity or conditional semantics'
    audit={'schema':CONFIG_COMPATIBILITY,'missing':missing,'additional':additional,
           'conditionally_inactive':sorted(set(inactive)),'incompatible':incompatible,
           'unresolved_missing':remaining_missing,'unresolved_additional':remaining_additional,
           'changes':changes,'original_key':key(obj),'effective_key':key(c)}
    if remaining_missing or remaining_additional or incompatible:
        raise RuntimeError('Configuration compatibility rejected: '+json.dumps(audit,sort_keys=True))
    return c,audit

def learning_config(row):
    return row.get('learning_config',row['config'])

def learning_key(row):
    return row.get('learning_key',row['key'])

def baseline(space,topo):
    c={k:v[0] for k,v in space.items()}; c.update({'affinity':'all','threads':len(topo['affinity']['physical']),'threads_batch':len(topo['affinity']['all']),'batch':256,'ubatch':64,'gpu_layers':0,'flash':'on','repack':False})
    if 'poll' in c: c['poll']=25
    if 'poll_batch' in c: c['poll_batch']=25
    return c

def norm(c,topo):
    x=dict(c); n=len(topo['affinity'][x['affinity']]); x['threads']=min(n,x['threads']); x['threads_batch']=min(n,x['threads_batch']); x['ubatch']=min(x['batch'],x['ubatch'])
    if not x['gpu_layers']:
        for k,v in [('cpu_moe',False),('n_cpu_moe',0),('kv_offload',False),('moe_cache',0),('host_buffer',True)]:
            if k in x: x[k]=v
    if x.get('cpu_moe') and 'n_cpu_moe' in x: x['n_cpu_moe']=0
    if not x.get('cpu_moe') and 'moe_cache' in x: x['moe_cache']=0
    if x.get('load_mode','mmap')!='mmap' and 'lazy_mode' in x: x['lazy_mode']='off'
    if x.get('speculative','none')!='draft-mtp':
        for k,v in [('draft_max',1),('draft_ubatch',32),('draft_threads',0),('draft_device','cpu')]:
            if k in x: x[k]=v
    else:
        if 'draft_ubatch' in x: x['draft_ubatch']=min(x['ubatch'],x['draft_ubatch'])
        if 'draft_threads' in x: x['draft_threads']=min(n,x['draft_threads'] or x['threads'])
        if not x['gpu_layers'] and 'draft_device' in x: x['draft_device']='cpu'
    return x

def key(c): return json.dumps(c,sort_keys=True,separators=(',',':'))

def layer_value(values,i,default=0): return values.get(i,values.get(str(i),default))

def global_gpu_bound(model,est,c):
    total=model.get('output_bytes_bound',model.get('max_layer_bytes',model['bytes']))
    names=model.get('global_tensor_bytes',{})
    # The reviewed runtime keeps input tensors on CPU. Only an explicit output
    # weight rules out a tied input/output matrix, and MTP may reuse the input.
    # Unknown globals remain counted in full.
    if (est.get('reviewed_runtime_revision') and model.get('arch') in ('qwen3next','qwen35','qwen35moe')
            and names.get('output.weight',0)>0 and c.get('speculative')!='draft-mtp'):
        total-=names.get('token_embd.weight',0)
    if est.get('architecture')=='qwen4exp':
        # The reviewed source classifies the PLE table as input-layer storage;
        # that layer is CPU-resident even when output and repeating layers offload.
        total-=names.get('per_layer_token_embd.weight',0)
        if names.get('output.weight',0)>0 and c.get('speculative')!='draft-mtp':
            total-=names.get('token_embd.weight',0)
    return max(0,total)

def qwen4exp_graph_workspace(est,ubatch,draft=False):
    """Estimate dominant materialized QSA tensors for one context's full reserve graph.

    A scheduler can reuse the workspace across consecutive layers. Include
    unfused masks. The reviewed lightning-indexer kernels accumulate heads
    into one output tensor; they do not allocate a full per-head score matrix.
    This is an engineering estimate, not a measured backend allocation.
    """
    ids=est['draft_qsa_layer_ids'] if draft else est['target_qsa_layer_ids']
    ratio=est['indexer_pool_ratio']
    if not ids or not ratio: return {'total_bytes':0}
    cells=est['padded_context']; dim=est['indexer_head_size']; heads=est['indexer_query_heads']
    # Full-context reservation explicitly treats every pool as new.
    pools=max(64,((cells//ratio+1+63)//64)*64); new=max(1,cells//ratio)
    sel=ratio*min(pools,est['indexer_top_k']//ratio)+ratio-1
    parts={
        'pool_input_bytes':4*(pools*(1+ratio)+(ratio-1)*ubatch+(ratio+4)*new)+8*new+2*pools*ubatch,
        'raw_and_pooled_gather_bytes':4*dim*(ratio*new+pools),
        'pool_reduction_norm_rotation_bytes':4*dim*new*(ratio+6),
        'projection_and_query_bytes':4*dim*ubatch*(4*heads+4),
        'score_output_and_copy_bytes':4*pools*ubatch*2,
        # CPU work buffer is one F32 converted key row per worker plus cache
        # line; 512 is the existing service task ceiling, not a head count.
        'indexer_cpu_key_conversion_bytes':512*(4*dim+64),
        'unfused_full_mask_bytes':4*(cells+sel)*ubatch*4,
        'selection_intermediate_bytes':4*sel*ubatch*16,
    }
    return dict(parts,total_bytes=sum(parts.values()),pool_count_padded=pools,new_pool_count=new,selection_width=sel,per_head_score_matrix_allocated=False)

def ple_active_page_span(table_bytes,row_bytes,page_bytes,lookup_heads,batch):
    """Two complete logical batches; worst page alignment, capped by file size."""
    if any(type(x) is not int or x<=0 for x in (table_bytes,row_bytes,page_bytes,lookup_heads,batch)):
        raise ValueError('Missing PLE working-set geometry')
    row_span=((row_bytes+2*page_bytes-2)//page_bytes)*page_bytes
    return min(table_bytes,2*batch*lookup_heads*row_span)

def qwen4exp_candidate(c,model,est,ctx,cap,gpu,details=False):
    if c.get('kv_cache',est['kv_type'])!=est['kv_type']: return None,'KV-protocol mismatch'
    if c.get('flash')!='on': return None,'Qwen4Exp requires the reviewed explicit Flash Attention cache layout'
    if ctx>est['padded_context'] or ctx<=est['padded_context']-256: return None,'Qwen4Exp context estimate mismatch'
    b=c.get('batch',512); u=c['ubatch']; n=c['gpu_layers']; layers=model['layers']
    if type(b) is not int or type(u) is not int or not 1<=u<=b<=ctx: return None,'Invalid batch geometry'
    if type(n) is not int or not 0<=n<=layers+1: return None,'Invalid GPU layer count'
    if n and not gpu: return None,'No safely mapped GPU'
    mtp=c.get('speculative')=='draft-mtp'
    if mtp and not est.get('mtp_tail_only'): return None,'No verified bundled Qwen4Exp MTP head'
    draft_max=c.get('draft_max',1) if mtp else 0
    if mtp and (type(draft_max) is not int or not 1<=draft_max<=32 or draft_max+1>u):
        return None,'Qwen4Exp MTP rollback requires a microbatch containing the draft and next token'
    du=max(u,c.get('draft_ubatch',u)) if mtp else 0
    if mtp and (type(du) is not int or du>b): return None,'Invalid Qwen4Exp draft microbatch'
    # Existing base scratch allowance remains. QSA reserves additional
    # context-dependent workspace; it is not represented by KV bytes.
    generic_scratch=max(3*G,int(u/64*G))+max(0,b-512)*512*1024
    graph=qwen4exp_graph_workspace(est,u)
    scratch=generic_scratch+graph['total_bytes']
    regular=est['kv_bytes']; indexer=est['indexer_bytes']; rec=est['recurrent_allow']
    rollback_by={i:x*(draft_max+1) for i,x in est['rollback_per_pending_layer_bytes'].items()} if mtp else {}
    rollback=sum(rollback_by.values())
    draft_kv=sum(est['draft_kv_layer_bytes'].values()) if mtp else 0
    draft_idx=est['draft_indexer_bytes'] if mtp else 0
    draft_graph=qwen4exp_graph_workspace(est,du,draft=True) if mtp else {'total_bytes':0}
    draft_generic=max(2*G,int(du/64*G)) if mtp else 0
    draft_work=draft_generic+draft_graph['total_bytes']
    book=est['cache_bookkeeping_bytes']+(est['draft_cache_bookkeeping_bytes'] if mtp else 0)
    # The reviewed Qwen4Exp PLE table is an input tensor. With explicit lazy
    # mmap, CPU buffer_from_host_ptr maps clean, reclaimable file pages rather
    # than allocating a second anonymous table. Charge the worst page span of
    # two complete logical batches (prefetch plus gather), and retain the full
    # table residency scenario as a separate reported bound. No credit for
    # unknown/non-lazy/repacked/direct-loading variants. Kernel readahead and
    # accumulated clean pages may exceed the active working-set estimate.
    ple=est['ple_table_bytes']; page=est['page_size']; row=est['ple_row_bytes']
    lazy=bool(ple and c.get('load_mode','mmap')=='mmap' and not c.get('repack')
              and (c.get('lazy_mode')=='on' or (c.get('lazy_mode')=='auto' and ple>4*G)))
    ple_active=ple
    if lazy:
        ple_active=ple_active_page_span(ple,row,page,est['ple_lookup_heads'],b)
    names=model.get('global_tensor_bytes',{})
    tied=names.get('token_embd.weight',0) if not names.get('output.weight',0) else 0
    weights_file=model['bytes']+tied
    full_weights=math.ceil(weights_file*1.12)
    model_host=math.ceil((weights_file-ple+ple_active)*1.12)
    extra_weights=0
    if c.get('repack'): extra_weights+=model['bytes']
    if c.get('load_mode','mmap')!='mmap': extra_weights+=model['bytes']
    host=(model_host+extra_weights+math.ceil((regular+indexer+rec+rollback+draft_kv+draft_idx)*1.12)
          +scratch+draft_work+book+2*G)
    vram=weights=global_bytes=gpu_kv=gpu_idx=gpu_rec=gpu_rollback=gpu_draft_kv=gpu_draft_idx=gpu_work=0
    gpu_exact={k:0 for k in ('regular','indexer','recurrent','rollback','draft_regular','draft_indexer')}
    host_gpu_extra=host_gpu_fallback=staging=transfer=shared=0
    pinned_host_compute_bound=0
    device_local=False
    if n:
        # Keep the existing conservative union of modern and legacy placement.
        ids=list(range(max(0,layers-n),layers))
        by=model.get('layer_bytes',{}); ex=model.get('expert_bytes',{})
        for i in ids:
            gross=layer_value(by,i,model.get('max_layer_bytes',model['bytes']))
            cpu_experts=c.get('cpu_moe') or i<c.get('n_cpu_moe',0)
            weights+=max(0,gross-(layer_value(ex,i) if cpu_experts else 0))
            if c.get('kv_offload'):
                gpu_kv+=layer_value(est['kv_layer_bytes'],i)
                gpu_idx+=layer_value(est['indexer_layer_bytes'],i)
                gpu_rec+=layer_value(est['recurrent_layer_bytes'],i)
                gpu_rollback+=layer_value(rollback_by,i)
                if mtp:
                    gpu_draft_kv+=layer_value(est['draft_kv_layer_bytes'],i)
                    gpu_draft_idx+=layer_value(est['draft_indexer_layer_bytes'],i)
        global_bytes=global_gpu_bound(model,est,c); weights+=global_bytes
        gpu_work=max(int(1.5*G),int(u/64*G*.5))
        if c.get('op_offload',True) or set(ids)&set(est['target_qsa_layer_ids']):
            gpu_work+=graph['total_bytes']
        if mtp:
            gpu_work+=max(G,draft_generic//2)
            if c.get('op_offload',True) or set(ids)&set(est['draft_qsa_layer_ids']):
                gpu_work+=draft_graph['total_bytes']
        vram=(math.ceil(weights*1.3+(gpu_kv+gpu_idx+gpu_rec+gpu_rollback+gpu_draft_kv+gpu_draft_idx)*1.12)
              +gpu_work+c.get('moe_cache',0)*1024**2)
        # The reviewed runtime has a device-local-only allocation path for
        # non-UMA Vulkan devices when the environment overrides are absent.
        # exec_checked constructs a clean environment. A name/VRAM match
        # alone does not establish non-UMA semantics.
        device_local=bool(gpu.get('device_local_verified') is True
            and est.get('reviewed_runtime_revision')=='aace1f59402c58ada651eb08b736b2edaac597d0'
            and c.get('load_mode','mmap')=='mmap' and not c.get('repack'))
        if device_local:
            # The exact reviewed layer assignment uses n-1 repeating layers
            # plus the output layer. The VRAM admission bound above remains
            # the wider legacy/modern union; only proven cache placement is
            # credited against host memory. No weight residency credit:
            # mmap source pages and CPU weight fallbacks remain budgeted.
            exact_ids=range(max(0,layers+1-n),layers)
            if c.get('kv_offload'):
                for label,table in (('regular',est['kv_layer_bytes']),('indexer',est['indexer_layer_bytes']),
                    ('recurrent',est['recurrent_layer_bytes']),('rollback',rollback_by),
                    ('draft_regular',est['draft_kv_layer_bytes'] if mtp else {}),
                    ('draft_indexer',est['draft_indexer_layer_bytes'] if mtp else {})):
                    gpu_exact[label]=sum(layer_value(table,i) for i in exact_ids)
            host-=math.ceil((regular+indexer+rec+rollback+draft_kv+draft_idx)*1.12)
            host+=math.ceil((regular+indexer+rec+rollback+draft_kv+draft_idx-sum(gpu_exact.values()))*1.12)
            # mmap uploads use synchronous tensor copies; Vulkan retains a
            # device-level host staging buffer, resized to the largest transfer.
            # Batched transfers can use up to the reviewed 1 GiB default
            # suballocation block, or the largest region if bigger.
            largest=0
            for i in ids:
                cpu_experts=c.get('cpu_moe') or i<c.get('n_cpu_moe',0)
                table=model.get('largest_nonexpert_tensor_bytes_by_layer')
                largest=max(largest,layer_value(table or {},i,layer_value(by,i,model['bytes'])))
                if not cpu_experts:
                    largest=max(largest,layer_value(model.get('largest_expert_tensor_bytes_by_layer',{}),i,layer_value(ex,i)))
            for name,size in names.items():
                if name=='per_layer_token_embd.weight': continue
                if name=='token_embd.weight' and names.get('output.weight',0)>0 and not mtp: continue
                largest=max(largest,size)
            # Include full individual cache tensor sizes (the aggregate per
            # layer is an upper bound). Retain a graph-sized transfer reserve
            # for context-level sync staging, independent of the host graph.
            largest_cache=max((layer_value(t,i) for t in (est['kv_layer_bytes'],est['indexer_layer_bytes'],
                est['recurrent_layer_bytes'],rollback_by,est['draft_kv_layer_bytes'] if mtp else {},
                est['draft_indexer_layer_bytes'] if mtp else {}) for i in exact_ids),default=0)
            staging=math.ceil(max(G,largest,largest_cache)*1.12)
            transfer=gpu_work
            shared=G
            pinned_host_compute_bound=scratch+draft_work  # subset of host scratch, not additional
            # GTT growth is monitored independently; its allowance overlaps
            # host staging, rather than being an additional device-memory copy.
            host_gpu_extra=max(shared,staging+transfer+c.get('moe_cache',0)*1024**2)
            host+=host_gpu_extra
        else:
            # Unreviewed device/loader placement retains the previous full
            # conservative host duplication. No deduction based on labels.
            host_gpu_fallback=vram; host_gpu_extra=vram; host+=vram
    host_limit=int(cap*.91); device_limit=vram_budget(gpu); violations=[]
    if n and vram>device_limit: violations.append(f'VRAM estimate {vram} bytes exceeds budget {device_limit} bytes (physical reserve retained)')
    if host>host_limit: violations.append(f'RAM peak estimate {host} bytes exceeds budget {host_limit} bytes (cgroup reserve retained)')
    alloc={'architecture':'qwen4exp','host_bytes':host,'host_budget_bytes':host_limit,
           'host_full_residency_upper_bytes':host+full_weights-model_host,
           'required_cgroup_cap_bytes':math.ceil(host/.91),
           'host_working_set_components':{'file_or_cpu_model_weights_bound':model_host,
               'clean_mapped_ple_active_page_span':ple_active if lazy else 0,
               'additional_clean_ple_pages_full_residency':ple-ple_active if lazy else 0,
               'other_model_file_pages_or_cpu_allocation_bound':model_host-(math.ceil(ple_active*1.12) if lazy else 0),
               'anonymous_cache_payload_with_margin':math.ceil((regular+indexer+rec+rollback+draft_kv+draft_idx-sum(gpu_exact.values()))*1.12),
               'anonymous_graph_scratch_bound':scratch+draft_work,'cache_bookkeeping':book,
               'extra_model_loading_or_repack':extra_weights,'general_host_margin':2*G,
               'gpu_host_extra_bound':host_gpu_extra},
           'host_pinned_graph_subset_bytes_bound':pinned_host_compute_bound,
           'gpu_device_staging_bytes_bound':staging,'gpu_context_transfer_bytes_bound':transfer,
           'gtt_growth_guard_bytes':G,'gtt_overlap_allowance_bytes':shared,
           'unverified_gpu_host_duplication_bytes':host_gpu_fallback,
           'device_local_accounting_verified':device_local,'gpu_exact_cache_payload_bytes':gpu_exact,
           'gpu_host_accounting_reason':'Reviewed non-UMA Vulkan allocation; weights still charged to host; separate staging' if device_local else ('Unknown placement or loading path: retain full GPU host duplication' if n else 'CPU-only'),
           'model_file_bytes':model['bytes'],'host_model_weight_bytes_bound':model_host,
           'host_full_model_weight_bytes_bound':full_weights,'extra_weight_load_bytes':extra_weights,
           'ple_lazy_mapping_required':lazy,'ple_mapped_file_bytes':ple if lazy else 0,
           'ple_active_page_bytes_estimate':ple_active,'ple_full_table_bytes':ple,
           'regular_kv_bytes':regular,'indexer_cache_bytes':indexer,'recurrent_state_bytes':rec,
           'cache_bookkeeping_bytes':book,'draft_rollback_bytes':rollback,
           'draft_kv_bytes_bound':draft_kv,'draft_indexer_bytes_bound':draft_idx,
           'draft_weight_bytes_bound':0,'mtp_tail_only':mtp,'draft_work_bytes':draft_work,
           'scratch_bytes':scratch,'base_scratch_bytes':generic_scratch,'qsa_workspace':graph,
           'draft_qsa_workspace':draft_graph,'vram_bytes':vram,'vram_budget_bytes':device_limit,
           'gpu_weight_bytes_bound':weights,'gpu_global_bytes_bound':global_bytes,
           'gpu_kv_bytes_bound':gpu_kv,'gpu_indexer_bytes_bound':gpu_idx,
           'gpu_recurrent_bytes_bound':gpu_rec,'gpu_rollback_bytes_bound':gpu_rollback,
           'gpu_draft_kv_bytes_bound':gpu_draft_kv,'gpu_draft_indexer_bytes_bound':gpu_draft_idx,
           'gpu_scratch_bytes':gpu_work,'padded_context':est['padded_context'],
           'admission_basis':'Required working set plus existing margins; clean file pages remain cgroup-accounted; full residency scenario reported; independent watchdog unchanged'}
    return (alloc if details or not violations else None),('; '.join(violations) if violations else None)

def estimate_candidate(c,model,est,ctx,cap,gpu,details=False):
    if est.get('architecture')=='qwen4exp': return qwen4exp_candidate(c,model,est,ctx,cap,gpu,details)
    if c.get('kv_cache',est.get('kv_type'))!=est.get('kv_type',c.get('kv_cache')): return None,'KV-protocol mismatch'
    scratch=max(3*G, int(c['ubatch']/64*G))+max(0,c.get('batch',512)-512)*512*1024
    attention_scratch=ctx*c['ubatch']*est['max_heads']*4 if c['flash']!='on' else 0
    scratch+=attention_scratch
    host=int(model['bytes']*1.12+est['kv_bytes']*1.12+est['recurrent_allow']+scratch+2*G)
    if c.get('repack'): host+=model['bytes']
    if c.get('load_mode','mmap')!='mmap': host+=model['bytes']
    n=c['gpu_layers']; layers=model.get('layers',0)
    by=model.get('layer_bytes',{}); ex=model.get('expert_bytes',{}); kv=est.get('kv_layer_bytes',{})
    vram=weights=kv_gpu=global_bytes=0; violations=[]
    draft_kv=draft_weights=draft_work=draft_rollback=0
    mtp=c.get('speculative')=='draft-mtp'
    if mtp:
        tail=model['meta'].get(model['arch']+'.nextn_predict_layers',0)
        if type(tail) is not int or not 0<tail<layers or not model.get('nextn_tensors'):
            return None,'No verified bundled MTP head'
        # One separate full-context draft cache, conservatively F16 regardless
        # of target precision. Only the reviewed runtime can use a tail-only
        # allocation bound; unknown builds retain the full-model bound.
        f16=est.get('f16_kv_layer_bytes',{})
        draft_ids=range(layers-tail,layers) if est.get('mtp_tail_only') else range(layers)
        if f16: draft_kv=sum(layer_value(f16,i) for i in draft_ids)
        else: draft_kv=est['kv_bytes']*(2 if est.get('kv_type')!='f16' else 1)
        # Shared model weights are proven by the reviewed upstream revision.
        # For unknown builds keep the additional head-weight allowance.
        if not est.get('reviewed_runtime_revision'):
            draft_weights=sum(layer_value(by,i,model['bytes']) for i in range(layers-tail,layers))
        draft_work=max(2*G,int(c.get('draft_ubatch',c['ubatch'])/64*G))
        draft_rollback=est['recurrent_allow']*max(1,math.ceil(c.get('draft_max',1)/5))
        host+=int(draft_kv*1.12+draft_weights*1.3+draft_work+draft_rollback)
    if n:
        if not gpu: return None,'No safely mapped GPU'
        if not 0<n<=layers+1: return None,'Invalid GPU layer count'
        # Union of legacy N repeating and modern output + N-1 repeating
        # placements. Unknown global tensors are never discarded.
        ids=range(max(0,layers-n),layers)
        for i in ids:
            gross=layer_value(by,i,model.get('max_layer_bytes',model['bytes']))
            cpu_experts=c.get('cpu_moe') or i<c.get('n_cpu_moe',0)
            weights+=max(0,gross-(layer_value(ex,i) if cpu_experts else 0))
            if c.get('kv_offload'): kv_gpu+=layer_value(kv,i,est['kv_bytes'] if not kv else 0)
        global_bytes=global_gpu_bound(model,est,c); weights+=global_bytes
        recurrent_gpu=est['recurrent_allow'] if c.get('kv_offload') else 0
        gpu_scratch=max(int(1.5*G),int(c['ubatch']/64*G*.5))+attention_scratch
        vram=int(weights*1.3+kv_gpu*1.12+recurrent_gpu+gpu_scratch+c.get('moe_cache',0)*1024**2)
        if mtp:
            # Unknown draft placement stays fully budgeted on both devices.
            # For the reviewed runtime the cache follows the target offload policy.
            draft_gpu_kv=draft_kv if (c.get('kv_offload') or not est.get('reviewed_runtime_revision')) else 0
            vram+=int(draft_weights*1.3+draft_gpu_kv*1.12+max(G,draft_work//2)+draft_rollback)
        host+=vram  # conservative host staging / possible residency; no GTT credit
        limit=vram_budget(gpu)
        if vram>limit: violations.append(f'VRAM estimate {vram} bytes exceeds budget {limit} bytes (physical reserve retained)')
    limit=int(cap*.91)
    if host>limit: violations.append(f'RAM peak estimate {host} bytes exceeds budget {limit} bytes (cgroup reserve retained)')
    allocation={'host_bytes':host,'vram_bytes':vram,'gpu_weight_bytes_bound':weights,'gpu_global_bytes_bound':global_bytes,
            'gpu_kv_bytes_bound':kv_gpu,'scratch_bytes':scratch,'host_budget_bytes':limit,
            'vram_budget_bytes':vram_budget(gpu),'draft_kv_bytes_bound':draft_kv,'draft_weight_bytes_bound':draft_weights,
            'draft_work_bytes':draft_work,'draft_rollback_bytes':draft_rollback,
            'mtp_tail_only':bool(est.get('mtp_tail_only'))}
    return (allocation if details or not violations else None),('; '.join(violations) if violations else None)

def metrics(rows):
    import statistics
    return {k:statistics.median([r[k] for r in rows]) for k in ('gen','prefill','ttft','wall')}

def score(m,ref):
    if not m or not ref: return 0
    return math.sqrt(max(.00001,m['gen']/ref['gen'])*max(.00001,m['prefill']/ref['prefill']))

def pareto(rows):
    return [r for r in rows if not any((o['gen']>=r['gen'] and o['prefill']>=r['prefill'] and (o['gen']>r['gen'] or o['prefill']>r['prefill']) ) for o in rows)]

def bounded_model_view(history,limit,rng):
    # History is already sorted by the measured objective. Retain the best
    # quartile, recent quartile and a uniform sample of other configurations.
    # This is a cost control for fitting, not deletion or scientific pruning.
    groups={}
    for h in history: groups.setdefault(h['key'],[]).append(h)
    ids=list(groups)
    if limit<1: raise ValueError('Model view limit must be positive')
    if len(ids)<=limit:
        keep=ids
    else:
        best=ids[:limit//4]
        recent=sorted(ids,key=lambda k:max((r.get('id') or 0) for r in groups[k]),reverse=True)[:limit//4]
        keep=list(dict.fromkeys(best+recent)); chosen=set(keep)
        others=[k for k in ids if k not in chosen]
        keep+=rng.sample(others,min(len(others),limit-len(keep)))
    # Bound repeated observations too, even if the number of unique keys is
    # small. Sample across chronology rather than retaining only fast repeats.
    view=[]
    for k in keep:
        rows=sorted(groups[k],key=lambda r:r.get('id') or 0)
        if len(rows)>4:
            rows=[rows[i*(len(rows)-1)//3] for i in range(4)]
        view.extend(rows)
    return view

class Search:
    # Protected 20-slot initial mix; every block includes exploration.
    def __init__(self,space,topo,base,rng,seed=74123,backend='auto',hypotheses=None):
        from optimizer import ModelSearch
        self.space=space; self.topo=topo; self.base=base; self.rng=rng; self.policy=[]; self.interactions=set(); self.model=ModelSearch(space,seed,backend); self.hypotheses=list(hypotheses or []); self.last_strategy=None; self.seeded=0; self.exploit_count=0; self.independent_rng=random.Random(seed ^ 0xA17E); self.last_diagnostics={}; self.interaction_seen=set(); self.interaction_keys=()
    def mode(self):
        if not self.policy:
            blocks=[['exploit','interaction','novelty','random','exploit'],['verify','exploit','novelty','interaction','random'],['exploit','interaction','exploit','novelty','random'],['exploit','novelty','verify','interaction','exploit']]
            for block in blocks: self.rng.shuffle(block)
            self.policy=list(reversed([mode for block in blocks for mode in block]))
        return self.policy.pop()
    def pairs(self,c,keys):
        from optimizer import active
        return {(a,str(c[a]),b,str(c[b])) for i,a in enumerate(keys) for b in keys[i+1:] if active(a,c) and active(b,c)}
    def choose(self,history,excluded,valid,ref,feasible=(),deadline=None,plateau=False,strategy_override=None):
        """One bounded proposal round; there is no session-wide attempt cap.

        Random proposals use only the declared domain and an independently
        admitted static design, never measured performance or good/bad ranks.
        """
        from optimizer import Surrogate,distance
        import time
        if strategy_override not in (None,'random','novelty'): raise ValueError('Invalid protected retry strategy')
        mode=strategy_override or self.mode(); self.last_strategy=None
        counts=collections.Counter()
        reasons=collections.Counter()
        self.last_diagnostics={'requested_strategy':mode,'counts':counts,'rejected_by_reason':reasons,'plateau_guidance':bool(plateau),'protected_retry':strategy_override is not None}
        seen=set()
        def out_of_time(): return deadline is not None and time.monotonic()>=deadline
        def admit(c,exclusions):
            counts['proposed']+=1
            if out_of_time(): counts['deadline_rejected']+=1; return False
            ck=key(c)
            if ck in exclusions: counts['duplicate_previous']+=1; return False
            if ck in seen: counts['duplicate_round']+=1; return False
            seen.add(ck)
            result=valid(c)
            accepted,reason=result if isinstance(result,tuple) else (bool(result),'static_admission')
            if not accepted:
                counts['rejected']+=1; reasons[str(reason or 'static_admission')]+=1
                return False
            counts['admitted']+=1; return True
        def pick(c,strategy):
            self.last_strategy=strategy; self.last_diagnostics['proposal_strategy']=strategy
            return c,mode
        if mode=='random':
            # Independent unconditional draws first, then randomized feasible
            # design/anchor mutations (not uniform over the entire domain).
            # All candidates are normalized and live-admitted independently.
            for _ in range(160):
                if out_of_time(): break
                c=norm({k:draw_value(self.space,k,self.independent_rng,True) for k in self.space},self.topo)
                if admit(c,excluded['screen']): return pick(c,'independent_global')
            anchors=list(feasible)
            self.independent_rng.shuffle(anchors)
            for anchor in anchors:
                if out_of_time(): break
                c=norm(anchor,self.topo)
                if admit(c,excluded['screen']): return pick(c,'independent_static_design')
            keys=[k for k,v in self.space.items() if len(v)>1]
            for _ in range(160):
                if not anchors or not keys or out_of_time(): break
                c=dict(self.independent_rng.choice(anchors))
                for k in self.independent_rng.sample(keys,min(len(keys),self.independent_rng.choice([1,2,3]))):
                    c[k]=draw_value(self.space,k,self.independent_rng,True)
                c=norm(c,self.topo)
                if admit(c,excluded['screen']): return pick(c,'independent_static_anchor_mutation')
            return None,mode
        good=[x for x in history if x.get('metrics')]
        good.sort(key=lambda x:score(x['metrics'],ref),reverse=True)
        if mode=='verify':
            for x in good:
                if out_of_time(): break
                if x.get('phase')=='screen' and x.get('repeats',1)==1 and admit(x['config'],excluded.get('verify',set())):
                    return pick(x['config'],'independent_reload')
            # Do not silently relabel a failed verification as novelty.
            return None,mode
        refine_numeric(self.space,good,self.rng)
        keys=[k for k,v in self.space.items() if len(v)>1]; pool=[]
        if tuple(keys)!=self.interaction_keys:
            self.interaction_keys=tuple(keys); self.interaction_seen.clear(); self.interactions.clear()
        for h in good:
            if h['key'] not in self.interaction_seen:
                self.interactions.update(self.pairs(h['config'],keys)); self.interaction_seen.add(h['key'])
        # Bounded deterministic model view for multi-day runs. Every valid
        # observation remains in SQLite, coverage and duplicate exclusion.
        model_rows=bounded_model_view(good,512,self.rng)
        surrogate=Surrogate(self.space,model_rows)
        def add(c,strategy):
            c=norm(c,self.topo)
            if not admit(c,excluded['screen']): return False
            _,sigma,cost,dist=surrogate.predict(c)
            if mode=='novelty': utility=(dist+.25*sigma)/max(1,cost)+.001*self.rng.random()
            elif mode=='interaction': utility=(len(self.pairs(c,keys)-self.interactions)+.1*self.rng.random())/max(1,cost)
            else: utility=surrogate.utility(c)
            pool.append((utility,c,strategy,sigma,dist,cost)); return True
        # The static pool is independent of performance; use it for novelty
        # and pair coverage too, particularly when the live feasible region is narrow.
        if mode in ('novelty','interaction') or (mode=='exploit' and plateau):
            anchors=list(feasible); self.rng.shuffle(anchors)
            for c in anchors[:160]:
                if out_of_time(): break
                add(c,'static_design_'+mode)
            for _ in range(80):
                if not anchors or not keys or out_of_time(): break
                c=dict(self.rng.choice(anchors))
                for k in self.rng.sample(keys,min(len(keys),self.rng.choice([1,2,3,4]))):
                    c[k]=draw_value(self.space,k,self.rng,True)
                add(c,'static_anchor_'+mode)
        def best():
            _,c,strategy,sigma,dist,cost=max(pool,key=lambda x:x[0])
            self.last_diagnostics['selected_heuristics']={'uncertainty_log_objective':sigma,'nearest_distance':dist,'predicted_elapsed_seconds':cost,
                'scope':'uncalibrated surrogate heuristics, not scientific confidence'}
            return pick(c,strategy)
        if mode=='exploit':
            # User's existing data and old protocol configurations are hypotheses only.
            self.exploit_count+=1
            while self.hypotheses and self.seeded<2:
                c=self.hypotheses.pop(0)
                if add(c,'legacy_hypothesis'): self.seeded+=1; return pick(pool[-1][1],'legacy_hypothesis')
            unique=len({h['key'] for h in good})
            for c in self.model.proposals(model_rows,self.base,deadline=deadline) if not out_of_time() else []:
                if out_of_time(): break
                add(c,'optuna_tpe' if unique>=4 else 'optuna_startup')
            if pool and unique>=4 and self.exploit_count%2==1 and not plateau:
                return best()
            for c in self.hypotheses[:40]: add(c,'legacy_hypothesis')
            if 'gpu_layers' in self.space and len(self.space['gpu_layers'])>1:
                for n in self.space['gpu_layers'][1:]:
                    if out_of_time(): break
                    for kv in self.space.get('kv_offload',[False]):
                        for moe in self.space.get('cpu_moe',[False]):
                            for op in self.space.get('op_offload',[True]):
                                c=dict(self.base,gpu_layers=n,kv_offload=kv)
                                if 'cpu_moe' in self.space: c['cpu_moe']=moe
                                if 'op_offload' in self.space: c['op_offload']=op
                                add(c,'systematic_offload_interaction')
            if 'draft-mtp' in self.space.get('speculative',[]):
                for n in self.space['draft_max']: add(dict(self.base,speculative='draft-mtp',draft_max=n),'mtp_seed')
        # Generate systematic pair-covering and fractional two-level factor designs,
        # then mutations/crossover. No parameter is removed due to a weak main effect.
        for i in range(160):
            if out_of_time(): break
            c=dict(self.base); strategy=mode
            if mode=='interaction' and i<32 and keys:
                # 2^(k-p) fractional factorial: factors are nonzero Walsh contrasts of 5 bits.
                # Multi-level factors rotate their endpoints in subsequent cycles; full candidate space remains.
                row=i^(i>>1)
                for j,k in enumerate(keys):
                    contrast=(j%31)+1; levels=self.space[k]; c[k]=levels[-1] if (row&contrast).bit_count()%2 else levels[0]
                strategy='fractional_factorial'
            elif mode=='interaction' and good and i%3==0:
                p1=self.rng.choice(good)['config']; p2=self.rng.choice(good)['config']; c={k:self.rng.choice([p1.get(k,self.base[k]),p2.get(k,self.base[k])]) for k in self.base}
                for k in self.rng.sample(keys,min(len(keys),2)): c[k]=self.rng.choice(self.space[k])
                strategy='evolution_crossover'
            elif mode=='interaction':
                if good and self.rng.random()<.5: c=dict(self.rng.choice(good)['config'])
                for k in self.rng.sample(keys,min(len(keys),self.rng.choice([2,3,4]))): c[k]=self.rng.choice(self.space[k])
                strategy='pair_covering'
            elif mode=='exploit' and good and i%2==0:
                c=dict(self.rng.choice(good[:min(5,len(good))])['config'])
                for k in self.rng.sample(keys,min(len(keys),self.rng.choice([1,2,3]))): c[k]=self.rng.choice(self.space[k])
                strategy='surrogate_mutation'
            else:
                for k in keys: c[k]=draw_value(self.space,k,self.rng,global_numeric=(mode=='random'))
                strategy='surrogate_global' if mode=='exploit' else mode
            add(c,strategy)
        if not pool: return None,mode
        return best()
