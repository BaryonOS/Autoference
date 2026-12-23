"""Bounded read-only GGUF v2/v3 inventory. Unknown formats fail closed."""
import pathlib, struct, math, re, hashlib, time, collections, os
import dashboard as ui
from hardware import G
P=pathlib.Path
# GGML block geometry (elements, bytes), common types only.
QUANT={0:(1,4),1:(1,2),2:(32,18),3:(32,20),6:(32,22),7:(32,24),8:(32,34),9:(32,36),10:(256,84),11:(256,110),12:(256,144),13:(256,176),14:(256,210),15:(256,292),16:(256,66),17:(256,74),18:(256,98),19:(256,50),20:(32,18),21:(256,110),22:(256,82),23:(256,136),24:(1,1),25:(1,2),26:(1,4),27:(1,8),28:(1,8),29:(256,56),30:(1,2),39:(32,17)}
TYPES={0:'B',1:'b',2:'H',3:'h',4:'I',5:'i',6:'f',7:'?',10:'Q',11:'q',12:'d'}
KEYS=('block_count','context_length','embedding_length','attention.head_count','attention.head_count_kv','attention.key_length','attention.value_length','attention.recurrent_layers','full_attention_interval','expert_count','expert_used_count','ssm.inner_size','ssm.state_size','ssm.conv_kernel','ssm.time_step_rank','ssm.group_count','nextn_predict_layers',
      'attention.indexer.head_count','attention.indexer.key_length','attention.indexer.top_k',
      'attention.compress_ratios','attention.sliding_window','attention.sliding_window_pattern',
      'attention.key_length_mla','attention.value_length_mla','attention.kv_source_layers','attention.shared_kv_layers',
      'hyper_connection.count','hyper_connection.low_rank','ple.layers','ple.ngram_size',
      'ple.heads_per_ngram','ple.conv_kernel','embedding_length_per_layer_input')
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

def inspect_file(path,deadline,with_dims=False):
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
            tensors.append((name,offset,size,ty,tuple(dims)) if with_dims else (name,offset,size,ty))
        align=meta.get('general.alignment',32)
        if not isinstance(align,int) or align<=0 or align>4096 or align&(align-1): raise ValueError('Ongeldige GGUF alignment')
        start=(f.tell()+align-1)//align*align; end=0
        for tensor in sorted(tensors,key=lambda t:t[1]):
            name,offset,size,ty=tensor[:4]
            if offset%align or offset<end or start+offset+size>r.end: raise ValueError(f'Onvolledige/overlappende tensor: {name}')
            end=offset+size
        return meta,tensors

def parts(path):
    p=P(path).expanduser().absolute(); m=re.match(r'(.*)-(\d{5})-of-(\d{5})\.gguf$',p.name,re.I)
    if not m: return [p]
    n=int(m[3]);
    if not 1<=n<=128: raise ValueError('Ongeldig shard-aantal')
    return [p.with_name(f'{m[1]}-{i:05d}-of-{n:05d}.gguf') for i in range(1,n+1)]

def snapshot_location(path):
    """Report a snapshot's logical identity without treating equal sizes as equal content."""
    p=P(path).absolute(); parts=p.parts
    for i,part in enumerate(parts):
        if part=='snapshots' and i>0 and i+2<len(parts) and parts[i-1].startswith('models--'):
            return {'repository':parts[i-1].removeprefix('models--').replace('--','/',1),
                    'revision':parts[i+1],'relative_path':'/'.join(parts[i+2:])}
    return None

def tensor_header(path):
    with open(path,'rb') as f: header=f.read(24)
    if len(header)!=24 or header[:4]!=b'GGUF': raise ValueError('Not a complete GGUF header')
    version,nt,nm=struct.unpack('<IQQ',header[4:])
    if version not in (2,3) or nm>200000 or nt>=200000: raise ValueError('Unsupported GGUF header')
    if nt==0: raise ValueError('Tokenizer-only GGUF (zero weight tensors)')
    return nt

def discover(roots,deadline):
    found=[]; seen=set(); excluded=[]; physical={}
    visited=0; display=ui.enabled()
    for root in roots:
        root=P(root).expanduser()
        if display: ui.emit('work',label='Scanning local GGUF roots',done=visited,total=None,unit='files visited')
        if not root.is_dir(): continue
        for f in root.rglob('*.gguf'):
            if display:
                visited+=1
                if visited%16==0: ui.emit('work',label='Scanning local GGUF roots',done=visited,total=None,unit='files visited')
            if time.monotonic()>deadline: raise TimeoutError('Model inventory deadline')
            low=f.name.lower()
            if any(x in low for x in ('mmproj','adapter','draft','mtp-','-mtp.gguf','incomplete','partial')): continue
            pp=parts(f)[0]
            if str(pp) in seen: continue
            seen.add(str(pp))
            if low.startswith('ggml-vocab-'):
                excluded.append({'path':str(pp),'reason':'Tokenizer vocabulary, not inference weights'}); continue
            try:
                ps=parts(pp)
                if not all(x.is_file() for x in ps):
                    excluded.append({'path':str(pp),'reason':'Missing shard'}); continue
                stats=[x.stat() for x in ps]
                # All shard identities must match. Symlinked HF snapshots and hardlinks
                # may share the same underlying files; equal size alone proves nothing.
                identity=tuple((s.st_dev,s.st_ino,s.st_size,s.st_mtime_ns) for s in stats)
                location=snapshot_location(pp)
                if identity in physical:
                    item=physical[identity]
                    item['alias_paths'].append(str(pp))
                    if location and location not in item['snapshots']: item['snapshots'].append(location)
                    continue
                nt=sum(tensor_header(x) for x in ps)
                score=0; label=str(pp).lower()
                if re.search(r'qwen[-_. ]?4',label): score+=100
                if re.search(r'35b[-_. ]?a3b',label): score+=40
                if 'q4_k_m' in label: score+=20
                if 'abliterat' in label: score-=30
                if 'q4_k_xl' in label: score+=10
                item={'path':str(pp),'bytes':sum(s.st_size for s in stats),'preference':score,
                      'tensor_count_from_headers':nt,'shards':len(ps),'alias_paths':[],
                      'snapshots':[location] if location else [],
                      'inventory_status':'Header and shard presence checked; full validation pending',
                      'identity_basis':'All shard device/inode/size/mtime identities at inventory; not a content hash'}
                found.append(item); physical[identity]=item
            except (OSError,ValueError) as e: excluded.append({'path':str(pp),'reason':str(e)})
    groups={}
    for item in found:
        for loc in item['snapshots']:
            group=(loc['repository'],loc['relative_path'])
            groups.setdefault(group,[]).append((item,loc))
    for group,entries in groups.items():
        for item,loc in entries:
            alternatives=sorted({other['path'] for other,_ in entries if other is not item})
            if alternatives:
                item['distinct_snapshot_candidates']=sorted(set(item.get('distinct_snapshot_candidates',[])+alternatives))
    for item in found:
        item['alias_paths'].sort()
        item['snapshots'].sort(key=lambda s:(s['repository'],s['revision'],s['relative_path']))
    if display: ui.emit('work',label='Local GGUF scan complete',done=visited,total=None,unit='files visited')
    return sorted(found,key=lambda d:(-d['preference'],d['path'])),excluded

def model_info(path,deadline,hash_files=True):
    ps=parts(path); meta=None; tensors=[]; hashes=[]; stamps=[]; display=ui.enabled()
    for i,p in enumerate(ps):
        if display:
            ui.phase('metadata',detail=f'Inspecting shard {i+1}/{len(ps)} metadata')
        st=p.stat(); m,ts=inspect_file(p,deadline,with_dims=True)
        if len(ps)>1 and (m.get('split.count')!=len(ps) or m.get('split.no')!=i): raise ValueError('GGUF shardmetadata inconsistent')
        if len(ps)==1 and m.get('split.count',1)>1: raise ValueError('GGUF shard ontbreekt')
        if meta is None: meta=m
        elif any(k in meta and k in m and meta[k]!=m[k] for k in m if k.startswith(str(meta.get('general.architecture'))+'.') or k=='general.architecture'):
            raise ValueError('Inconsistent architecture metadata across GGUF shards')
        tensors+=ts; h=hashlib.sha256()
        if hash_files:
            if display:
                ui.phase('metadata','partial',f'Shard {i+1} header read; final metadata validation pending')
                ui.phase('hashing',detail=f'Hashing model shard {i+1}/{len(ps)}'); done=0; last=0.
                ui.emit('work',label=f'Model shard {i+1}/{len(ps)} SHA-256',done=0,total=st.st_size,unit='bytes')
            with open(p,'rb') as f:
                while True:
                    if time.monotonic()>deadline: raise TimeoutError('Modelhash tijd verstreken')
                    b=f.read(8*1024*1024)
                    if not b: break
                    h.update(b)
                    if display:
                        done+=len(b); now=time.monotonic()
                        if now-last>=ui.INTERVAL:
                            ui.emit('work',label=f'Model shard {i+1}/{len(ps)} SHA-256',done=done,total=st.st_size,unit='bytes'); last=now
            hashes.append(h.hexdigest())
            if display:
                ui.emit('work',label=f'Model shard {i+1}/{len(ps)} SHA-256',done=done,total=st.st_size,unit='bytes')
                ui.phase('hashing','complete' if i+1==len(ps) else 'partial',f'{i+1}/{len(ps)} shard hashes computed')
        if p.stat().st_size!=st.st_size or p.stat().st_mtime_ns!=st.st_mtime_ns: raise ValueError('Model gewijzigd tijdens scan')
        stamps.append({'path':str(p),'size':st.st_size,'mtime_ns':st.st_mtime_ns,'inode':st.st_ino})
    if display: ui.phase('metadata',detail='Checking complete tensor topology and metadata')
    if len(set(t[0] for t in tensors))!=len(tensors): raise ValueError('Dubbele tensornamen')
    if meta.get('split.tensors.count',len(tensors))!=len(tensors): raise ValueError('Ontbrekende tensors')
    arch=meta.get('general.architecture'); layers=meta.get(f'{arch}.block_count');
    if not isinstance(layers,int) or not 0<layers<=512: raise ValueError('Onbekend modelblok-aantal')
    bylayer=collections.Counter(); experts=collections.Counter(); largest_nonexpert=collections.Counter(); largest_expert=collections.Counter(); types=collections.Counter(); output_bytes=0; globals_by_name={}; nextn_names=[]; ple_table=None
    for name,_,size,ty,dims in tensors:
        if name=='per_layer_token_embd.weight' and arch=='qwen4exp':
            if len(dims)!=2: raise ValueError('Unexpected PLE embedding table rank')
            ple_table={'shape':list(dims),'bytes':size,'row_bytes':size//dims[1],'tensor_type':ty}
        types[ty]+=1; mm=re.match(r'blk\.(\d+)\.',name)
        if mm:
            i=int(mm[1]); bylayer[i]+=size
            # Only known routed expert tensors, never shared experts or routers.
            if re.fullmatch(r'blk\.\d+\.ffn_(?:gate|up|down|gate_up)_exps\.weight',name):
                experts[i]+=size; largest_expert[i]=max(largest_expert[i],size)
            else: largest_nonexpert[i]=max(largest_nonexpert[i],size)
        else:
            output_bytes+=size
            globals_by_name[name]=size  # distinguish known input/output tensors from unknown globals
        if re.search(r'(?:^|\.)(?:nextn|mtp)(?:[._]|$)',name,re.I): nextn_names.append(name)
    if set(bylayer)!=set(range(layers)): raise ValueError('Model-tensortopologie niet volledig herkenbaar')
    if display: ui.phase('metadata','complete','Model metadata and tensor topology checked')
    return {'path':str(ps[0]),'stamps':stamps,'hashes':hashes,'sha256':hashlib.sha256(''.join(hashes).encode()).hexdigest() if hash_files else None,'meta':meta,'arch':arch,'layers':layers,'layer_bytes':dict(bylayer),'expert_bytes':dict(experts),'largest_nonexpert_tensor_bytes_by_layer':dict(largest_nonexpert),'largest_expert_tensor_bytes_by_layer':dict(largest_expert),'output_bytes_bound':output_bytes,'global_tensor_bytes':globals_by_name,'ple_table':ple_table,'nextn_tensors':nextn_names,'max_layer_bytes':max(bylayer.values()),'bytes':sum(x['size'] for x in stamps),'types':dict(types)}

def unchanged(info):
    for x in info['stamps']:
        s=P(x['path']).stat()
        if (s.st_size,s.st_mtime_ns,s.st_ino)!=(x['size'],x['mtime_ns'],x['inode']): raise RuntimeError('Modelbestand sinds hashmeting gewijzigd')

QWEN4EXP_REVIEWED='aace1f59402c58ada651eb08b736b2edaac597d0'

def revision_matches(version,sha,min_length=9):
    return any(sha.startswith(x) for x in re.findall(r'(?<![0-9a-f])[0-9a-f]{'+str(min_length)+r',40}(?![0-9a-f])',version.lower()))

def qwen4exp_memory_estimate(info,ctx,kv_type,runtime_version,runtime_help=''):
    """Source-specific cache geometry for the reviewed Qwen4Exp hybrid runtime.

    All persistent tensor sizes are derived from GGUF metadata. Workspace and
    host container bookkeeping are separately identified engineering bounds.
    Unknown runtime revisions and unrepresented memory layouts fail closed.
    """
    if not revision_matches(runtime_version,QWEN4EXP_REVIEWED):
        raise ValueError('Qwen4Exp allocation layout not reviewed for this llama.cpp revision; no inference. Reviewed: '+QWEN4EXP_REVIEWED)
    m=info['meta']; n=info['layers']; get=lambda k,default=None:m.get('qwen4exp.'+k,default)
    def pos(k):
        v=get(k)
        if type(v) is not int or v<=0: raise ValueError('Qwen4Exp missing or invalid '+k)
        return v
    def seq(v,k):
        if type(v) is int and v>=0: return [v]*n
        if isinstance(v,list) and len(v)==n and all(type(x) is int and x>=0 for x in v): return v
        raise ValueError('Qwen4Exp missing or invalid '+k)
    def pad(x,a): return ((x+a-1)//a)*a
    if type(ctx) is not int or ctx<=0 or kv_type not in ('q8_0','f16'): raise ValueError('Invalid Qwen4Exp context or KV precision')
    if type(n) is not int or not 1<=n<=512: raise ValueError('Invalid Qwen4Exp layer count')
    tail=get('nextn_predict_layers',0)
    if type(tail) is not int or not 0<=tail<n: raise ValueError('Invalid Qwen4Exp MTP tail')
    trunk=n-tail
    for k in ('attention.sliding_window','attention.sliding_window_pattern','attention.key_length_mla','attention.value_length_mla','attention.shared_kv_layers'):
        v=get(k)
        if any(v) if isinstance(v,list) else bool(v):
            raise ValueError('Unreviewed Qwen4Exp memory layout: '+k)
    sources=get('attention.kv_source_layers')
    if sources is not None and sources!=list(range(n)): raise ValueError('Unreviewed Qwen4Exp KV sharing')
    h=seq(get('attention.head_count'),'attention.head_count')
    kv=seq(get('attention.head_count_kv',get('attention.head_count')),'attention.head_count_kv')
    emb=pos('embedding_length'); kd=pos('attention.key_length'); vd=pos('attention.value_length')
    if kd!=vd: raise ValueError('Qwen4Exp K/V head sizes disagree')
    rec=get('attention.recurrent_layers')
    if rec is None:
        interval=get('full_attention_interval',4)
        if type(interval) is not int or interval<=0: raise ValueError('Invalid Qwen4Exp full attention interval')
        recurrent=[i<trunk and (i+1)%interval!=0 for i in range(n)]
        recurrent_source='Runtime interval rule'
    elif isinstance(rec,list) and len(rec)==n and all(type(x) in (bool,int) and x in (0,1) for x in rec):
        recurrent=[bool(x) for x in rec]; recurrent_source='GGUF explicit layer map'
    elif type(rec) in (bool,int) and rec in (0,1):
        recurrent=[bool(rec)]*n; recurrent_source='GGUF scalar layer map'
    else: raise ValueError('Invalid Qwen4Exp recurrent layer map')
    if any(recurrent[trunk:]): raise ValueError('Unreviewed recurrent MTP layer')
    dense=[i for i in range(trunk) if not recurrent[i]]; draft=list(range(trunk,n))
    if not dense or any(h[i]<=0 or kv[i]<=0 or h[i]%kv[i] for i in dense+draft):
        raise ValueError('Invalid Qwen4Exp dense attention dimensions')
    idx_dim=pos('attention.indexer.key_length'); idx_heads=pos('attention.indexer.head_count'); top=pos('attention.indexer.top_k')
    # The reviewed loader zero-initializes absent compression ratios.
    ratios=seq(get('attention.compress_ratios',0),'attention.compress_ratios')
    nonzero={r for r in ratios if r}
    if len(nonzero)>1: raise ValueError('Mixed Qwen4Exp indexer compression ratios')
    pool=next(iter(nonzero),0)
    if pool==1 or (pool and top%pool): raise ValueError('Invalid Qwen4Exp indexer pooling geometry')
    if any(ratios[i] and recurrent[i] for i in range(trunk)): raise ValueError('Unexpected indexer compression on recurrent layer')
    # The indexer uses one shared K head, with raw and pooled key side by side
    # whenever any layer has a nonzero compression ratio. No V tensor.
    idx_width=idx_dim*(2 if pool else 1); cells=pad(ctx,256)
    def row(elements,precision):
        if precision=='f16': return 2*elements
        if precision=='q8_0' and elements%32==0: return (elements//32)*34
        raise ValueError('Unsupported Qwen4Exp quantized cache row geometry')
    if kv_type=='q8_0' and pool and idx_dim%32: raise ValueError('Unaligned pooled Q8_0 indexer subrow')
    from catalog import first,cache_precision_supported
    def draft_precision(names):
        flag=first(runtime_help,names)
        return kv_type if flag and cache_precision_supported(runtime_help,flag,kv_type) else 'f16'
    dtk=draft_precision(('--spec-draft-type-k','--cache-type-k-draft'))
    dtv=draft_precision(('--spec-draft-type-v','--cache-type-v-draft'))
    if dtk=='q8_0' and pool and idx_dim%32: raise ValueError('Unaligned pooled draft indexer subrow')
    def cache_maps(ids,tk,tv):
        k={i:cells*row(kv[i]*kd,tk) for i in ids}
        v={i:cells*row(kv[i]*vd,tv) for i in ids}
        idx={i:cells*row(idx_width,tk) for i in ids}
        return k,v,idx
    tk,tv,ti=cache_maps(dense,kv_type,kv_type); dk,dv,di=cache_maps(draft,dtk,dtv)
    target_kv={i:tk.get(i,0)+tv.get(i,0) for i in range(n)}
    draft_kv={i:dk.get(i,0)+dv.get(i,0) for i in range(n)}
    # Exact F32 recurrent tensor dimensions from llama_hparams and recurrent memory.
    conv=pos('ssm.conv_kernel'); inner=pos('ssm.inner_size'); state=pos('ssm.state_size')
    rank=pos('ssm.time_step_rank'); group=pos('ssm.group_count')
    if inner!=state*rank or conv<2 or rank%group: raise ValueError('Inconsistent Qwen4Exp recurrent dimensions')
    channels=inner+2*group*state; rs_elems=state*inner
    hc=pos('hyper_connection.count'); pos('hyper_connection.low_rank')
    if hc<=1: raise ValueError('Invalid Qwen4Exp hyper-connection count')
    ple=get('ple.layers',[]); table=info.get('ple_table')
    ple_heads=ple_history=ple_channels=0
    if not isinstance(ple,list) or len(ple)>1 or any(type(i) is not int or not 0<=i<trunk or not recurrent[i] for i in ple):
        raise ValueError('Unreviewed Qwen4Exp PLE layer map')
    if ple:
        ng=pos('ple.ngram_size'); heads=pos('ple.heads_per_ngram'); pc=pos('ple.conv_kernel')
        pd=pos('embedding_length_per_layer_input')
        ple_heads=(ng-1)*heads; ple_history=(pc-1)*ng; ple_channels=hc*emb
        if ng<2 or pc<2 or ple_heads<=0 or not isinstance(table,dict) or table.get('shape',[None])[0]!=pd or type(table.get('row_bytes')) is not int or table['row_bytes']<=0 or type(table.get('bytes')) is not int or not 0<table['bytes']<=info['bytes']:
            raise ValueError('Qwen4Exp PLE table metadata missing or inconsistent')
    elif table: raise ValueError('Qwen4Exp PLE table lacks its layer metadata')
    rec_bytes={i:4*((conv-1)*channels+rs_elems+(ple_history*ple_channels if i in ple else 0)) for i in range(trunk) if recurrent[i]}
    # Replay adds pending convolution columns and per-token k/v/gate/beta
    # tensors; n_pend = n_rs_seq + 1 in the reviewed source.
    rollback_per_pending={i:4*(channels+state*group+inner+2*rank+(ple_channels if i in ple else 0)) for i in rec_bytes}
    # Two independent cell arrays, each with pos/shift, three extended int32
    # fields, 256-bit sequence mask, two ordered-set nodes and bitset space.
    # Node sizes are a conservative libstdc++/allocator estimate, not a C ABI.
    cell_bookkeeping=cells*(8+12+32+2*64+8)*2
    layout_bookkeeping=cells*16 if pool else 0
    try: page=os.sysconf('SC_PAGE_SIZE')
    except (OSError,ValueError): raise ValueError('Cannot determine local mmap page size')
    if type(page) is not int or page<=0: raise ValueError('Invalid local page size')
    return {'architecture':'qwen4exp','reviewed_runtime_revision':QWEN4EXP_REVIEWED,
            'mtp_tail_only':bool(tail and info.get('nextn_tensors')),
            'padded_context':cells,'context_padding_multiple':256,'streams':1,
            'target_dense_layer_ids':dense,'draft_dense_layer_ids':draft,
            'target_qsa_layer_ids':[i for i in dense if ratios[i]],
            'draft_qsa_layer_ids':[i for i in draft if ratios[i]],
            'recurrent_layer_ids':list(rec_bytes),'recurrent_layout_source':recurrent_source,
            'kv_bytes':sum(target_kv.values()),'kv_type':kv_type,'kv_layer_bytes':target_kv,
            'target_k_bytes':sum(tk.values()),'target_v_bytes':sum(tv.values()),
            'indexer_bytes':sum(ti.values()),'indexer_layer_bytes':ti,'indexer_type':kv_type,
            'indexer_key_head_width':idx_width,'indexer_head_size':idx_dim,'indexer_query_heads':idx_heads,
            'indexer_key_heads':1,'indexer_value_bytes':0,'indexer_top_k':top,'indexer_pool_ratio':pool,
            'compression_ratios':ratios,'draft_cache_type_k':dtk,'draft_cache_type_v':dtv,
            'draft_kv_layer_bytes':draft_kv,'draft_k_bytes':sum(dk.values()),'draft_v_bytes':sum(dv.values()),
            'draft_indexer_layer_bytes':di,'draft_indexer_bytes':sum(di.values()),
            'draft_indexer_type':dtk,'recurrent_allow':sum(rec_bytes.values()),'recurrent_layer_bytes':rec_bytes,
            'rollback_per_pending_layer_bytes':rollback_per_pending,'recurrent_type':'f32',
            'cache_bookkeeping_bytes':cell_bookkeeping+layout_bookkeeping,
            'draft_cache_bookkeeping_bytes':cell_bookkeeping+layout_bookkeeping if tail else 0,
            'ple_table_bytes':table['bytes'] if table else 0,'ple_row_bytes':table['row_bytes'] if table else 0,
            'ple_lookup_heads':ple_heads,'page_size':page,
            'max_heads':max(h),'dense_layers':len(dense),'recurrent_layers':len(rec_bytes),
            'train_context':get('context_length'),
            'basis':'Reviewed Qwen4Exp: full padded trunk GQA K/V + K-only raw/pooled indexer, F32 recurrent/PLE state, separate tail-only MTP context'}

def memory_estimate(info,ctx,kv_type="q8_0",runtime_version="",runtime_help=""):
    m=info['meta']; a=info['arch']; n=info['layers']; get=lambda k:m.get(f'{a}.{k}')
    if a=='qwen4exp': return qwen4exp_memory_estimate(info,ctx,kv_type,runtime_version,runtime_help)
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
