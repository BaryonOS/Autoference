"""Curated semantics + dynamic local help discovery, never execute unknown options."""
import re, json, random, math, collections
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
def has(helptext,flag): return bool(re.search(r'(?<![\w-])'+re.escape(flag)+r'(?![\w-])',helptext))
def first(helptext,flags): return next((f for f in flags if has(helptext,f)),None)
def register(helptext):
    entries=[]; matched=set()
    for key,(flags,desc,quality,req) in KNOWN.items():
        available=[f for f in flags if has(helptext,f)]; matched.update(available)
        entries.append({'name':key,'meaning':desc,'flags':flags,'detected':available,'quality_class':quality,'requirements':req,'conflicts':'Zie runtime constraint solver','safety':'Preflight + afzonderlijke supervisor' if key in ACTIVE else req,'estimated_test_seconds':'afgeleid uit eerdere duur' if key in ACTIVE else None,'source':SOURCE,'status':'candidate' if key in ACTIVE and (available or not flags) else 'deferred_or_unavailable'})
    # Record every unknown long flag with original local help line. Not executable.
    for line in helptext.splitlines():
        if not line.lstrip().startswith('-'): continue
        for f in re.findall(r'(?<![\w-])--[a-z][a-z0-9-]+',line):
            if f not in matched:
                matched.add(f); entries.append({'name':f,'meaning':line.strip()[:500],'flags':[f],'detected':[f],'quality_class':'unknown','requirements':'handmatige semantische verificatie','conflicts':'onbekend','safety':'niet uitvoeren','estimated_test_seconds':None,'source':'local llama-server --help','status':'discovered_unverified'})
    return entries

def mtp_capable(helptext,model):
    tail=model['meta'].get(model['arch']+'.nextn_predict_layers',0)
    return (type(tail) is int and 0<tail<model['layers'] and bool(model.get('nextn_tensors'))
        and has(helptext,'--spec-type') and bool(re.search(r'\bdraft-mtp\b',helptext))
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
    if has(helptext,'--flash-attn') and re.search(r'--flash-attn[^\n]*(?:on\|off\|auto|on/off/auto|on.*off.*auto)',helptext): d['flash']=['on','off','auto'] if estimate.get('kv_type')=='f16' else ['on']
    else: raise RuntimeError('Expliciete flash-attention on/off/auto-syntax niet herkend; veiligheidsraming niet betrouwbaar.')
    if has(helptext,'--no-repack') and has(helptext,'--repack'): d['repack']=[False,True]
    else: raise RuntimeError('Repack kan niet expliciet begrensd worden door deze build.')
    d['kv_cache']=[estimate.get('kv_type','q8_0')]
    d['gpu_layers']=[0]; d['kv_offload']=[False]
    if gpu and first(helptext,['--n-gpu-layers','--gpu-layers']):
        # Do not reject CPU-MoE combinations based on full expert layer mass. Preflight each actual combination.
        layers=model['layers']; d['gpu_layers']=sorted(set([0,1,2,min(4,layers),min(8,layers),max(1,layers//4),max(1,layers//2),layers,layers+1]))
        if has(helptext,'--no-kv-offload'): d['kv_offload']=[False,True] # default on when no positive flag exists; clean environment and log verification
        if model.get('expert_bytes') and has(helptext,'--cpu-moe'): d['cpu_moe']=[False,True]
        if model.get('expert_bytes') and has(helptext,'--n-cpu-moe'): d['n_cpu_moe']=sorted(set([0,max(1,layers//2),max(1,layers-2),layers]))
        if 'cpu_moe' in d and has(helptext,'--moe-cache-mib'): d['moe_cache']=[0,128,256]
        if has(helptext,'--no-host'): d['host_buffer']=[True,False]
    if has(helptext,'--no-op-offload'): d['op_offload']=[True,False]
    d['load_mode']=['mmap']
    if has(helptext,'--load-mode') and re.search(r'--load-mode[^\n]*(?:mmap.*none.*dio|none.*mmap.*dio|mmap.*dio.*none|dio.*mmap.*none|none.*dio.*mmap|dio.*none.*mmap)',helptext): d['load_mode']+=['none','dio']
    elif has(helptext,'--no-mmap'): d['load_mode']+=['none']
    if has(helptext,'--lazy-mode') and re.search(r'--lazy-mode[^\n]*(?:off.*auto.*on|on.*off.*auto|auto.*on.*off|off.*on.*auto|auto.*off.*on|on.*auto.*off)',helptext): d['lazy_mode']=['off','auto','on']
    if mtp_capable(helptext,model):
        d['speculative']=['none','draft-mtp']; d['draft_max']=[1,2,3,5]
        if has(helptext,'--spec-draft-n-ubatch'): d['draft_ubatch']=[32,64]
        if first(helptext,['--spec-draft-threads','--threads-draft']): d['draft_threads']=d['threads'][:]
    # Bounds are conservative engineering domains, not claims about engine maxima.
    # Every proposed value still undergoes current-telemetry allocation preflight.
    bounds={}
    limits={'gpu_layers':(0,model['layers']+1,1) if gpu else (0,0,1),
            'n_cpu_moe':(0,model['layers'],1),
            'batch':(32,max(512,min(ctx,cap//(2*1024**2))),32),
            'ubatch':(32,max(128,min(ctx,cap//(16*1024**2))),32),
            'moe_cache':(0,max(256,vram_budget(gpu)//1024**2),32),
            'draft_max':(1,32,1),
            'draft_ubatch':(32,max(64,min(ctx,cap//(16*1024**2))),32)}
    for k,(lo,hi,step) in limits.items():
        if k not in d or len(d[k])<=1: continue
        hi=lo+((max(hi,max(d[k]))-lo)//step)*step
        bounds[k]=(lo,hi,step)
    return NumericSpace(d,bounds)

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
    return max(0,total)

def estimate_candidate(c,model,est,ctx,cap,gpu):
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
    if violations: return None,'; '.join(violations)
    return {'host_bytes':host,'vram_bytes':vram,'gpu_weight_bytes_bound':weights,'gpu_global_bytes_bound':global_bytes,
            'gpu_kv_bytes_bound':kv_gpu,'scratch_bytes':scratch,'host_budget_bytes':limit,
            'vram_budget_bytes':vram_budget(gpu),'draft_kv_bytes_bound':draft_kv,'draft_weight_bytes_bound':draft_weights,
            'draft_work_bytes':draft_work,'draft_rollback_bytes':draft_rollback,
            'mtp_tail_only':bool(est.get('mtp_tail_only'))},None

def metrics(rows):
    import statistics
    return {k:statistics.median([r[k] for r in rows]) for k in ('gen','prefill','ttft','wall')}

def score(m,ref):
    if not m or not ref: return 0
    return math.sqrt(max(.00001,m['gen']/ref['gen'])*max(.00001,m['prefill']/ref['prefill']))

def pareto(rows):
    return [r for r in rows if not any((o['gen']>=r['gen'] and o['prefill']>=r['prefill'] and (o['gen']>r['gen'] or o['prefill']>r['prefill']) ) for o in rows)]

class Search:
    # Protected 20-slot initial mix; every block includes exploration.
    def __init__(self,space,topo,base,rng,seed=74123,backend='auto',hypotheses=None):
        from optimizer import ModelSearch
        self.space=space; self.topo=topo; self.base=base; self.rng=rng; self.policy=[]; self.interactions=set(); self.model=ModelSearch(space,seed,backend); self.hypotheses=list(hypotheses or []); self.last_strategy=None; self.seeded=0; self.exploit_count=0
    def mode(self):
        if not self.policy:
            blocks=[['exploit','interaction','novelty','random','exploit'],['verify','exploit','novelty','interaction','random'],['exploit','interaction','exploit','novelty','random'],['exploit','novelty','verify','interaction','exploit']]
            for block in blocks: self.rng.shuffle(block)
            self.policy=list(reversed([mode for block in blocks for mode in block]))
        return self.policy.pop()
    def pairs(self,c,keys):
        from optimizer import active
        return {(a,str(c[a]),b,str(c[b])) for i,a in enumerate(keys) for b in keys[i+1:] if active(a,c) and active(b,c)}
    def choose(self,history,excluded,valid,ref):
        from optimizer import Surrogate,distance
        mode=self.mode(); good=[x for x in history if x.get('metrics')]; good.sort(key=lambda x:score(x['metrics'],ref),reverse=True)
        if mode=='verify' and good:
            candidates=[x for x in good if x.get('phase')=='screen' and x.get('repeats',1)==1 and x.get('key') not in excluded.get('verify',set()) and valid(x['config'])]
            if candidates: self.last_strategy='independent_reload'; return candidates[0]['config'],'verify'
            mode='novelty'
        refine_numeric(self.space,good,self.rng)
        keys=[k for k,v in self.space.items() if len(v)>1]; pool=[]; seen=set(); surrogate=Surrogate(self.space,good)
        for h in good: self.interactions.update(self.pairs(h['config'],keys))
        def add(c,strategy):
            c=norm(c,self.topo); ck=key(c)
            if ck in excluded['screen'] or ck in seen or not valid(c): return False
            seen.add(ck); _,sigma,cost,dist=surrogate.predict(c)
            if mode=='random': utility=0 # first valid unbiased draw; no predicted performance gate
            elif mode=='novelty': utility=(min(distance(c,o['config'],self.space) for o in good) if good else distance(c,self.base,self.space))+.001*self.rng.random()
            elif mode=='interaction': utility=(len(self.pairs(c,keys)-self.interactions)+.1*self.rng.random())/max(1,cost)
            else: utility=surrogate.utility(c)
            pool.append((utility,c,strategy)); return True
        if mode=='exploit':
            # User's existing data and old protocol configurations are hypotheses only.
            self.exploit_count+=1
            while self.hypotheses and self.seeded<2:
                c=self.hypotheses.pop(0)
                if add(c,'legacy_hypothesis'): self.seeded+=1; self.last_strategy='legacy_hypothesis'; return pool[-1][1],mode
            unique=len({h['key'] for h in good})
            for c in self.model.proposals(good,self.base): add(c,'optuna_tpe' if unique>=4 else 'optuna_startup')
            if pool and unique>=4 and self.exploit_count%2==1:
                _,c,strategy=max(pool,key=lambda x:x[0]); self.last_strategy=strategy; return c,mode
            for c in self.hypotheses[:40]: add(c,'legacy_hypothesis')
            if 'gpu_layers' in self.space and len(self.space['gpu_layers'])>1:
                for n in self.space['gpu_layers'][1:]:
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
            if add(c,strategy) and mode=='random': self.last_strategy=strategy; return pool[-1][1],mode
        if not pool: return None,mode
        _,c,strategy=max(pool,key=lambda x:x[0]); self.last_strategy=strategy; return c,mode
