"""Bounded read-only GGUF v2/v3 inventory. Unknown formats fail closed."""
import pathlib, struct, math, re, hashlib, time, collections
from hardware import G
P=pathlib.Path
# GGML block geometry (elements, bytes), common types only.
QUANT={0:(1,4),1:(1,2),2:(32,18),3:(32,20),6:(32,22),7:(32,24),8:(32,34),9:(32,36),10:(256,84),11:(256,110),12:(256,144),13:(256,176),14:(256,210),15:(256,292),16:(256,66),17:(256,74),18:(256,98),19:(256,50),20:(32,18),21:(256,110),22:(256,82),23:(256,136),24:(1,1),25:(1,2),26:(1,4),27:(1,8),28:(1,8),29:(256,56),30:(1,2)}
TYPES={0:'B',1:'b',2:'H',3:'h',4:'I',5:'i',6:'f',7:'?',10:'Q',11:'q',12:'d'}
KEYS=('block_count','context_length','embedding_length','attention.head_count','attention.head_count_kv','attention.key_length','attention.value_length','attention.recurrent_layers','full_attention_interval','expert_count','expert_used_count','ssm.inner_size','ssm.state_size','ssm.conv_kernel','ssm.time_step_rank','ssm.group_count','nextn_predict_layers')
class Reader:
    def __init__(self,f,deadline): self.f=f; self.end=f.seek(0,2); f.seek(0); self.deadline=deadline
    def check(self):
        if time.monotonic()>self.deadline: raise TimeoutError('GGUF-scan tijd verstreken')
    def b(self,n):
        if n<0 or self.f.tell()+n>self.end: raise ValueError('GGUF afgekapt')
        a=self.f.read(n)
        if len(a)!=n: raise ValueError('GGUF afgekapt')
        return a
    def skip(self,n):
        if n<0 or self.f.tell()+n>self.end: raise ValueError('GGUF afgekapt')
        self.f.seek(n,1)
    def u(self,t): return struct.unpack('<'+t,self.b(struct.calcsize('<'+t)))[0]
    def string(self,keep=True):
        n=self.u('Q')
        if n>64*1024*1024: raise ValueError('Onredelijk lange GGUF string')
        if not keep: self.skip(n); return None
        if n>1024*1024: raise ValueError('GGUF string te groot')
        return self.b(n).decode('utf-8',errors='strict')
    def value(self,t,keep,depth=0):
        if t in TYPES:
            if keep: return self.u(TYPES[t])
            self.skip(struct.calcsize('<'+TYPES[t])); return None
        if t==8: return self.string(keep)
        if t==9 and depth==0:
            et=self.u('I'); n=self.u('Q')
            if n>10_000_000: raise ValueError('GGUF array te groot')
            if not keep and et in TYPES: self.skip(n*struct.calcsize('<'+TYPES[et])); return None
            if keep and n>4096: raise ValueError('Metadata-array te groot')
            vals=[]
            for i in range(n):
                if i%1024==0: self.check()
                x=self.value(et,keep,1)
                if keep: vals.append(x)
            return vals if keep else None
        raise ValueError(f'Onbekend GGUF metadata type {t}')

def inspect_file(path,deadline):
    with open(path,'rb') as f:
        r=Reader(f,deadline)
        if r.b(4)!=b'GGUF' or r.u('I') not in (2,3): raise ValueError('Geen little-endian GGUF v2/v3')
        nt,nm=r.u('Q'),r.u('Q')
        if not 0<nt<200000 or nm>200000: raise ValueError('Onredelijke GGUF header')
        meta={}
        for i in range(nm):
            if i%128==0: r.check()
            k=r.string(); t=r.u('I'); keep=k in ('general.architecture','general.name','general.alignment','general.file_type','split.no','split.count','split.tensors.count') or any(k.endswith('.'+s) for s in KEYS)
            v=r.value(t,keep)
            if keep: meta[k]=v
        tensors=[]
        for i in range(nt):
            if i%128==0: r.check()
            name=r.string(); nd=r.u('I')
            if not 1<=nd<=4: raise ValueError('Ongeldige tensor-rank')
            dims=[r.u('Q') for _ in range(nd)]; ty=r.u('I'); offset=r.u('Q')
            if not all(0<x<2**32 for x in dims) or ty not in QUANT: raise ValueError(f'Onbekende/ongeldige tensor {name}, type {ty}')
            block,bs=QUANT[ty]
            if dims[0]%block: raise ValueError(f'Ongeldige tensorblokgrootte {name}')
            size=math.prod(dims)//block*bs
            tensors.append((name,offset,size,ty))
        align=meta.get('general.alignment',32)
        if not isinstance(align,int) or align<=0 or align>4096 or align&(align-1): raise ValueError('Ongeldige GGUF alignment')
        start=(f.tell()+align-1)//align*align; end=0
        for name,offset,size,ty in sorted(tensors,key=lambda t:t[1]):
            if offset%align or offset<end or start+offset+size>r.end: raise ValueError(f'Onvolledige/overlappende tensor: {name}')
            end=offset+size
        return meta,tensors

def parts(path):
    p=P(path).expanduser().absolute(); m=re.match(r'(.*)-(\d{5})-of-(\d{5})\.gguf$',p.name,re.I)
    if not m: return [p]
    n=int(m[3]);
    if not 1<=n<=128: raise ValueError('Ongeldig shard-aantal')
    return [p.with_name(f'{m[1]}-{i:05d}-of-{n:05d}.gguf') for i in range(1,n+1)]

def discover(roots,deadline):
    found=[]; seen=set(); excluded=[]
    for root in roots:
        root=P(root).expanduser()
        if not root.is_dir(): continue
        for f in root.rglob('*.gguf'):
            if time.monotonic()>deadline: raise TimeoutError('Modelinventarisatie tijd verstreken')
            low=f.name.lower(); parent=str(f.parent).lower()
            if any(x in low for x in ('mmproj','adapter','draft','mtp-','-mtp.gguf','incomplete','partial')): continue
            pp=parts(f)[0]
            if str(pp) in seen: continue
            seen.add(str(pp))
            try:
                ps=parts(pp)
                if not all(x.is_file() for x in ps): excluded.append({'path':str(pp),'reason':'ontbrekende shard'}); continue
                score=0
                text=(str(f)).lower()
                if re.search(r'qwen[-_. ]?4',text): score+=100
                if re.search(r'35b[-_. ]?a3b',text): score+=40
                if 'q4_k_m' in text: score+=20
                if 'abliterat' in text: score-=30
                if 'q4_k_xl' in text: score+=10
                found.append({'path':str(pp),'bytes':sum(x.stat().st_size for x in ps),'preference':score})
            except OSError as e: excluded.append({'path':str(pp),'reason':str(e)})
    return sorted(found,key=lambda d:(-d['preference'],d['path'])),excluded

def model_info(path,deadline,hash_files=True):
    ps=parts(path); meta=None; tensors=[]; hashes=[]; stamps=[]
    for i,p in enumerate(ps):
        st=p.stat(); m,ts=inspect_file(p,deadline)
        if len(ps)>1 and (m.get('split.count')!=len(ps) or m.get('split.no')!=i): raise ValueError('GGUF shardmetadata inconsistent')
        if len(ps)==1 and m.get('split.count',1)>1: raise ValueError('GGUF shard ontbreekt')
        if meta is None: meta=m
        tensors+=ts; h=hashlib.sha256()
        if hash_files:
            with open(p,'rb') as f:
                while True:
                    if time.monotonic()>deadline: raise TimeoutError('Modelhash tijd verstreken')
                    b=f.read(8*1024*1024)
                    if not b: break
                    h.update(b)
            hashes.append(h.hexdigest())
        if p.stat().st_size!=st.st_size or p.stat().st_mtime_ns!=st.st_mtime_ns: raise ValueError('Model gewijzigd tijdens scan')
        stamps.append({'path':str(p),'size':st.st_size,'mtime_ns':st.st_mtime_ns,'inode':st.st_ino})
    if len(set(t[0] for t in tensors))!=len(tensors): raise ValueError('Dubbele tensornamen')
    if meta.get('split.tensors.count',len(tensors))!=len(tensors): raise ValueError('Ontbrekende tensors')
    arch=meta.get('general.architecture'); layers=meta.get(f'{arch}.block_count');
    if not isinstance(layers,int) or not 0<layers<=512: raise ValueError('Onbekend modelblok-aantal')
    bylayer=collections.Counter(); experts=collections.Counter(); types=collections.Counter(); output_bytes=0; globals_by_name={}; nextn_names=[]
    for name,_,size,ty in tensors:
        types[ty]+=1; mm=re.match(r'blk\.(\d+)\.',name)
        if mm:
            i=int(mm[1]); bylayer[i]+=size
            # Only known routed expert tensors, never shared experts or routers.
            if re.fullmatch(r'blk\.\d+\.ffn_(?:gate|up|down|gate_up)_exps\.weight',name): experts[i]+=size
        else:
            output_bytes+=size
            globals_by_name[name]=size  # distinguish known input/output tensors from unknown globals
        if re.search(r'(?:^|\.)(?:nextn|mtp)(?:[._]|$)',name,re.I): nextn_names.append(name)
    if set(bylayer)!=set(range(layers)): raise ValueError('Model-tensortopologie niet volledig herkenbaar')
    return {'path':str(ps[0]),'stamps':stamps,'hashes':hashes,'sha256':hashlib.sha256(''.join(hashes).encode()).hexdigest() if hash_files else None,'meta':meta,'arch':arch,'layers':layers,'layer_bytes':dict(bylayer),'expert_bytes':dict(experts),'output_bytes_bound':output_bytes,'global_tensor_bytes':globals_by_name,'nextn_tensors':nextn_names,'max_layer_bytes':max(bylayer.values()),'bytes':sum(x['size'] for x in stamps),'types':dict(types)}

def unchanged(info):
    for x in info['stamps']:
        s=P(x['path']).stat()
        if (s.st_size,s.st_mtime_ns,s.st_ino)!=(x['size'],x['mtime_ns'],x['inode']): raise RuntimeError('Modelbestand sinds hashmeting gewijzigd')

def memory_estimate(info,ctx,kv_type="q8_0",runtime_version=""):
    m=info['meta']; a=info['arch']; n=info['layers']; get=lambda k:m.get(f'{a}.{k}')
    if a=='qwen4exp': raise ValueError('Extra Qwen4Exp indexer-cache nog niet veilig begroot; geen inference')
    def seq(v,k):
        if isinstance(v,int) and not isinstance(v,bool) and v>=0: return [v]*n
        if isinstance(v,list) and len(v)==n and all(isinstance(x,int) and x>=0 for x in v): return v
        raise ValueError('Onbekende GGUF '+k)
    h=seq(get('attention.head_count'),'attention.head_count'); kv=seq(get('attention.head_count_kv') or get('attention.head_count'),'attention.head_count_kv')
    emb=get('embedding_length')
    kd=get('attention.key_length'); vd=get('attention.value_length')
    if kd is None or vd is None:
        if not isinstance(emb,int) or any(x<=0 or emb%x for x in h): raise ValueError('Onbekende head-dimensie')
        d=[emb//x for x in h]
    else: d=None
    k=seq(kd,'key_length') if kd is not None else d; v=seq(vd,'value_length') if vd is not None else d
    rec=get('attention.recurrent_layers'); interval=get('full_attention_interval')
    if isinstance(rec,list) and len(rec)==n and all(x in (True,False) for x in rec): recurrent=[bool(x) for x in rec]
    elif a in ('qwen35','qwen35moe','qwen3next','qwen4','qwen4moe') and isinstance(interval,int) and interval>=2:
        # MTP tail layers are dense; count them conservatively.
        tail=get('nextn_predict_layers') or 0
        recurrent=[i<n-tail and (i+1)%interval!=0 for i in range(n)]
    else: recurrent=[False]*n
    if any((not recurrent[i]) and (kv[i]<=0 or k[i]<=0 or v[i]<=0) for i in range(n)): raise ValueError('Onbekende dichte KV-afmetingen')
    if kv_type not in ('q8_0','f16'): raise ValueError('Niet-ondersteunde KV-precisie')
    # Block rounding per row; f16=2 bytes/element, q8_0=34 bytes/32 elements.
    def row(elements): return 2*elements if kv_type=='f16' else ((elements+31)//32)*34
    bylayer={i:(0 if recurrent[i] else ctx*(row(kv[i]*k[i])+row(kv[i]*v[i]))) for i in range(n)}
    recurrent_allow=2*G if any(recurrent) else 0
    f16_by_layer={i:(0 if recurrent[i] else ctx*2*kv[i]*(k[i]+v[i])) for i in range(n)}
    # Reviewed upstream implementation: the bundled draft uses the existing model,
    # and these hybrid architectures allocate a tail-only draft KV cache.
    # Require the reported revision for the narrower estimate, not merely a flag.
    reviewed='c0bdc415ba4e845d6d26dc952148a2be50bd4201'
    known_revision=bool(re.search(r'(?<![0-9a-f])'+reviewed[:7]+r'[0-9a-f]{0,33}(?![0-9a-f])',runtime_version.lower()))
    # Reject unrelated hash suffixes sharing the prefix.
    hashes=re.findall(r'(?<![0-9a-f])[0-9a-f]{7,40}(?![0-9a-f])',runtime_version.lower())
    known_revision=known_revision and any(reviewed.startswith(x) for x in hashes if x.startswith(reviewed[:7]))
    tail=get('nextn_predict_layers') or 0
    tail_only=(known_revision and a in ('qwen3next','qwen35','qwen35moe') and type(tail) is int
               and 0<tail<n and bool(info.get('nextn_tensors')) and not any(recurrent[n-tail:]))
    return {'reviewed_runtime_revision':reviewed if known_revision else None,'mtp_tail_only':tail_only,
            'f16_kv_layer_bytes':f16_by_layer,'kv_bytes':sum(bylayer.values()),'kv_type':kv_type,'kv_layer_bytes':bylayer,'recurrent_allow':recurrent_allow,'max_heads':max(h),'dense_layers':n-sum(recurrent),'recurrent_layers':sum(recurrent),'train_context':get('context_length'),'basis':kv_type+' full-context dense KV, per-layer block rounding; recurrent reserve heuristic'}
