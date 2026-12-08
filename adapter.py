"""Local llama.cpp adapter; native completion timings plus separate chat smoke tests."""
import os, pathlib, re, subprocess, time, socket, secrets, json, urllib.request, urllib.error, sys, signal, statistics
from catalog import has,first,metrics,supports_value,option_values,loading_modes,lazy_modes,cache_precision_supported
from guard import atomic,identity,stop_unit
import dashboard as ui
P=pathlib.Path; ROOT=P(__file__).resolve().parent

def probe(binary,arg,timeout=12):
    env={'HOME':os.path.expanduser('~'),'PATH':'/usr/local/bin:/usr/bin:/bin','LANG':'C','LC_ALL':'C'}
    p=subprocess.Popen([str(binary)]+([arg] if isinstance(arg,str) else list(arg)),stdout=subprocess.PIPE,stderr=subprocess.STDOUT,env=env,start_new_session=True)
    try: out,_=p.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        os.killpg(p.pid,signal.SIGKILL); p.communicate(); raise TimeoutError(f'{arg} timeout')
    if p.returncode: raise RuntimeError(f'{arg} exit {p.returncode}: {out[-2000:].decode(errors="replace")}')
    return out.decode(errors='replace')

def discover_device(listtext,snap):
    """Discover an unambiguous runtime mapping without granting admission."""
    cards=[]; rejected=[]
    for g in snap['gpus']:
        why=[]
        if g.get('vendor')!='0x1002' or g.get('driver')!='amdgpu': why.append('unreviewed vendor/driver')
        if type(g.get('vram_total')) is not int or g['vram_total']<4*1024**3:
            why.append('missing or insufficient dedicated VRAM capacity')
        if not g.get('pci'): why.append('missing PCI identity')
        if why: rejected.append({'pci':g.get('pci'),'reasons':why})
        else: cards.append(g)
    diagnostics={'schema':'gpu-discovery-v1','inventory_rejections':rejected,
                 'candidate_pci':[g['pci'] for g in cards]}
    # Match exact Vulkan device identifier with reported total memory and AMD/Radeon name.
    candidates=[]
    for line in listtext.splitlines():
        m=re.match(r'\s*(Vulkan\d+)\s*:\s*(.+)',line)
        if not m or not re.search(r'AMD|Radeon',m[2],re.I): continue
        total=re.search(r'(\d+(?:\.\d+)?)\s*(MiB|GiB|MB|GB)\b',m[2],re.I)
        if not total: continue
        unit=total[2].lower(); val=float(total[1])*(1024**3 if unit=='gib' else 1024**2 if unit=='mib' else 10**9 if unit=='gb' else 10**6)
        match=[g for g in cards if abs(val-g['vram_total'])<g['vram_total']*.12]
        if len(match)==1: candidates.append(dict(match[0],engine_device=m[1],engine_description=m[2]))
    # Never infer device identity from index or a single unlabelled GPU.
    diagnostics['matching_runtime_devices']=[{'pci':g['pci'],'engine_device':g['engine_device']} for g in candidates]
    if len(candidates)!=1:
        diagnostics['reason']='no unique reviewed Vulkan/PCI mapping' if not candidates else 'ambiguous reviewed Vulkan/PCI mapping'
        return None,diagnostics
    result=candidates[0]
    idx=result['engine_device'].removeprefix('Vulkan')
    # The reviewed backend emits this line for physical-device enumeration.
    # Require the matching Vulkan index AND the reported description's name.
    matches=re.findall(r'ggml_vulkan:\s*'+re.escape(idx)+r'\s*=\s*(.*?)\s*\|\s*uma:\s*([01])\s*\|',listtext,re.I)
    result['device_local_verified']=len(matches)==1 and matches[0][1]=='0' and matches[0][0].split(' (')[0].strip().lower() in result['engine_description'].lower()
    result['device_local_evidence']=matches[0][0]+' | uma: '+matches[0][1] if result['device_local_verified'] else 'No matching non-UMA enumeration evidence; retain full host duplication'
    diagnostics['reason']='mapped'
    return result,diagnostics

def detect_device(listtext,snap):
    """Legacy helper: retain the existing resource-telemetry restrictions."""
    result,_=discover_device(listtext,snap)
    if (result is None or result.get('connectors') or
            any(result.get(k) is None for k in ('vram_used','gtt_used','gtt_total'))):
        return None
    return result

def require_flags(helptext):
    needed=['--model','--host','--port','--ctx-size','--parallel','--threads','--threads-batch','--batch-size','--ubatch-size','--device','--no-kv-offload','--cache-type-k','--cache-type-v','--no-context-shift','--no-repack']
    missing=[f for f in needed if not has(helptext,f)]
    if not first(helptext,['--n-gpu-layers','--gpu-layers']): missing.append('--n-gpu-layers / --gpu-layers')
    if 'mmap' not in loading_modes(helptext): missing.append('explicit mmap loading mode')
    if not has(helptext,'--cache-ram'): missing.append('--cache-ram (cache duplicatie expliciet beperken)')
    if not first(helptext,['--ctx-checkpoints','--swa-checkpoints']): missing.append('--ctx-checkpoints / --swa-checkpoints')
    if missing: raise RuntimeError('Build mist vereiste expliciete opties: '+', '.join(missing))

EVIDENCE_LOG_LEVEL=4
EVIDENCE_LOG_FLAGS=('--verbosity','--log-verbosity','-lv')

def runtime_evidence_logging(helptext,model,runtime_version=''):
    """The reviewed runtime maps internal INFO to TRACE (4), not INFO (3)."""
    from gguf import revision_matches,QWEN4EXP_REVIEWED
    if model.get('arch')!='qwen4exp' and not revision_matches(runtime_version or '',QWEN4EXP_REVIEWED):
        return None
    flag=first(helptext,EVIDENCE_LOG_FLAGS)
    if flag is None:
        raise RuntimeError('Reviewed runtime requires an explicit numeric evidence logging option (-lv/--verbosity/--log-verbosity)')
    values=option_values(helptext,flag)
    if values and str(EVIDENCE_LOG_LEVEL) not in values:
        raise RuntimeError('Required evidence verbosity 4 is not declared in the local numeric domain')
    return {'flag':flag,'level':EVIDENCE_LOG_LEVEL,'scope':'fixed protocol instrumentation'}

def verify_evidence_verbosity(path,setting):
    """Confirm effective level, not just command-line intent, before warm-up."""
    with open(path,'rb') as f: content=f.read(16*1024**2).decode(errors='replace')
    reported=re.findall(r'common_params_print_info:\s*verbosity\s*=\s*(\d+)\b',content)
    if not reported or any(int(v)!=setting['level'] for v in reported):
        raise RuntimeError('Effective runtime evidence verbosity not confirmed at '+str(setting['level']))
    return {'requested':setting['level'],'reported':int(reported[0]),'verified':True}

def build_command(binary,helptext,model,c,ctx,gpu,port,key,runtime_version=''):
    require_flags(helptext)
    precision=c.get('kv_cache','q8_0')
    if precision not in ('q8_0','f16') or not all(cache_precision_supported(helptext,f,precision) for f in ('--cache-type-k','--cache-type-v')): raise ValueError('KV precision not approved or supported')
    if not supports_value(helptext,'--flash-attn',c['flash']): raise ValueError('Unsupported explicit Flash Attention value')
    cmd=[str(binary),'--model',model['path'],'--host','127.0.0.1','--port',str(port),'--ctx-size',str(ctx),'--parallel','1','--threads',str(c['threads']),'--threads-batch',str(c['threads_batch']),'--batch-size',str(c['batch']),'--ubatch-size',str(c['ubatch']),'--device',gpu['engine_device'] if c['gpu_layers'] else 'none',first(helptext,['--n-gpu-layers','--gpu-layers']),str(c['gpu_layers']),'--cache-type-k',precision,'--cache-type-v',precision,'--no-context-shift','--flash-attn',c['flash'],'--repack' if c.get('repack') else '--no-repack','--cache-ram','0',first(helptext,['--ctx-checkpoints','--swa-checkpoints']),'0']
    logging=runtime_evidence_logging(helptext,model,runtime_version)
    if logging: cmd+=[logging['flag'],str(logging['level'])]
    if not c.get('kv_offload'): cmd+=['--no-kv-offload']
    elif has(helptext,'--kv-offload'): cmd+=['--kv-offload']
    # Older builds default to KV offload on. exec_checked removes env overrides.
    load=c.get('load_mode','mmap')
    if load not in loading_modes(helptext): raise ValueError('Unsupported or unsafe load mode')
    if has(helptext,'--load-mode'): cmd+=['--load-mode',load]
    elif load=='none': cmd+=['--no-mmap']
    elif load=='mmap': cmd+=['--mmap']
    else: raise ValueError('direct IO not exposed')
    fit_explicit=supports_value(helptext,'--fit','off')
    if model.get('arch')=='qwen4exp' and not fit_explicit:
        raise RuntimeError('Qwen4Exp requires verified explicit --fit off')
    if fit_explicit: cmd+=['--fit','off']
    if has(helptext,'--slots'): cmd+=['--slots']
    if has(helptext,'--no-webui'): cmd+=['--no-webui']
    if has(helptext,'--api-key'): cmd+=['--api-key',key]
    if has(helptext,'--op-offload') and c.get('op_offload',True): cmd+=['--op-offload']
    elif not c.get('op_offload',True): cmd+=['--no-op-offload']
    if c.get('cpu_moe'): cmd+=['--cpu-moe']
    elif c.get('n_cpu_moe'): cmd+=['--n-cpu-moe',str(c['n_cpu_moe'])]
    if c.get('moe_cache'): cmd+=['--moe-cache-mib',str(c['moe_cache'])]
    if c.get('host_buffer') is False: cmd+=['--no-host']
    if 'lazy_mode' in c:
        if c['lazy_mode'] not in lazy_modes(helptext) or (load!='mmap' and c['lazy_mode']!='off'): raise ValueError('Unsupported or incompatible lazy mode')
        cmd+=['--lazy-mode',c['lazy_mode']]
    if 'poll' in c: cmd+=['--poll',str(c['poll'])]
    if 'poll_batch' in c: cmd+=['--poll-batch',str(c['poll_batch'])]
    spec=c.get('speculative','none')
    if spec not in ('none','draft-mtp'): raise ValueError('unknown speculative mode')
    if supports_value(helptext,'--spec-type',spec): cmd+=['--spec-type',spec]
    elif spec!='none': raise RuntimeError('Speculative mode not declared in local help')
    if spec=='draft-mtp':
        from catalog import mtp_capable
        if not mtp_capable(helptext,model): raise RuntimeError('No verified bundled MTP capability')
        cmd+=['--spec-draft-n-max',str(c['draft_max'])]
        if has(helptext,'--spec-draft-n-min'): cmd+=['--spec-draft-n-min','1']
        if supports_value(helptext,'--spec-draft-sampling','greedy'): cmd+=['--spec-draft-sampling','greedy']
        if 'draft_ubatch' in c: cmd+=['--spec-draft-n-ubatch',str(c['draft_ubatch'])]
        if 'draft_threads' in c: cmd +=[first(helptext,['--spec-draft-threads','--threads-draft']),str(c['draft_threads'])]
        # Draft precision can affect acceptance, but target KV stays fixed. Use reference precision
        # where exposed. Memory preflight reserves the more expensive F16 draft if not exposed.
        for flags in (['--spec-draft-type-k','--cache-type-k-draft'],['--spec-draft-type-v','--cache-type-v-draft']):
            f=first(helptext,flags)
            if f and cache_precision_supported(helptext,f,precision): cmd += [f,precision]
    return cmd

def free_port():
    with socket.socket() as s: s.bind(('127.0.0.1',0)); return s.getsockname()[1]

def guard_measurement_valid(status):
    return (isinstance(status,dict) and status.get('state')=='stopped'
            and status.get('supervisor_valid') is True
            and status.get('cleanup_confirmed') is True
            and status.get('watchdog_returncode')==0)

class GuardClient:
    def __init__(self,directory,command,cpus,cap,deadline,wall,gpu_pci=None,minimum_ram=0):
        self.dir=P(directory); self.dir.mkdir(mode=0o700,parents=True,exist_ok=False)
        self.cfg={'unit':'inference-autotuner-'+secrets.token_hex(10)+'.service','command':command,'cpus':cpus,'memory_max':cap,'cpu_quota':len(cpus)*100,'deadline_mono':deadline,'deadline_wall':wall,'gpu_pci':gpu_pci,'minimum_ram':minimum_ram,'parent_pid':os.getpid(),'parent_identity':identity(os.getpid())}
        for k,name in [('config_file','guard-config.json'),('status_file','guard-status.json'),('log_file','server.log'),('telemetry_file','telemetry.jsonl'),('stop_file','STOP'),('cgroup_file','cgroup-path.txt')]: self.cfg[k]=str(self.dir/name)
        atomic(self.cfg['config_file'],self.cfg); self.proc=None; self.started=None; self.fault=None; self.ready=False
    def start(self):
        self.started=time.monotonic(); self.proc=subprocess.Popen([sys.executable,str(ROOT/'guard.py'),self.cfg['config_file']],start_new_session=True)
    def state(self):
        try:
            s=json.loads(P(self.cfg['status_file']).read_text())
            return s if isinstance(s,dict) else {}
        except (OSError,ValueError): return {}
    def assert_running(self):
        s=self.state(); state=s.get('state')
        if self.proc is None:
            self.fault='Watchdog not started'; raise RuntimeError(self.fault)
        if self.proc.poll() is not None:
            if (state in ('timeout','unsafe') and self.proc.returncode==0
                    and s.get('unit')==self.cfg['unit'] and s.get('cleanup_confirmed') is True):
                raise RuntimeError('Watchdog/engine stopped: '+str(s))
            self.fault='Watchdog exited unexpectedly'; raise RuntimeError(self.fault)
        if state in ('unsafe','timeout','interrupted','stopped','exited'):
            if state in ('interrupted','stopped','exited'): self.fault='Unexpected terminal supervisor state: '+state
            raise RuntimeError('Watchdog/engine stopped: '+str(s))
        if state=='error':
            self.fault='Watchdog reported error'; raise RuntimeError(self.fault)
        if state=='running' and s.get('unit')==self.cfg['unit'] and type(s.get('updated')) in (int,float) and 0<=time.time()-s['updated']<=8:
            self.ready=True
        elif not self.ready and state in (None,'starting') and self.started is not None and time.monotonic()-self.started<8:
            pass  # bounded startup grace; no valid measurement until running
        else:
            self.fault='Missing, stale or invalid watchdog heartbeat'; raise RuntimeError(self.fault)
        if time.monotonic()>=self.cfg['deadline_mono'] or time.time()>=self.cfg['deadline_wall']:
            raise TimeoutError('Experimentdeadline')
    def close(self):
        if self.proc is None:
            return {'state':'not_started','cleanup_confirmed':True,'supervisor_valid':False,'reason':'Watchdog not started'}
        fault=self.fault
        try:
            if self.ready:
                prior=self.state()
                if ((self.proc.poll() is not None and prior.get('state') not in ('timeout','unsafe'))
                        or P(self.cfg['stop_file']).exists()):
                    fault=fault or 'Watchdog stopped before owned shutdown request'
            P(self.cfg['stop_file']).touch()
            self.proc.wait(timeout=18)
        except subprocess.TimeoutExpired:
            fault='Watchdog did not complete normal cleanup'
            try:
                self.proc.terminate(); self.proc.wait(timeout=7)
            except (OSError,subprocess.TimeoutExpired): pass
        except OSError as exc:
            fault='Watchdog shutdown communication failed: '+str(exc)
        s=self.state(); rc=self.proc.poll()
        valid=(not fault and rc==0 and s.get('unit')==self.cfg['unit']
               and s.get('state') in ('stopped','exited','timeout','unsafe','interrupted')
               and s.get('cleanup_confirmed') is True
               and type(s.get('updated')) in (int,float)
               and 0<=time.time()-s['updated']<=30)
        if not valid:
            # Owned unit only. Independent RuntimeMaxSec remains the fallback.
            try: cleaned=bool(stop_unit(self.cfg['unit']))
            except Exception: cleaned=False
            return dict(s,state='error',supervisor_valid=False,watchdog_returncode=rc,
                        cleanup_confirmed=cleaned,reason=fault or s.get('reason') or 'Invalid watchdog terminal record')
        return dict(s,supervisor_valid=True,watchdog_returncode=rc)

class Server:
    def __init__(self,port,secret,guard,ctx,speculative=False):
        self.url=f'http://127.0.0.1:{port}'; self.secret=secret; self.guard=guard; self.ctx=ctx; self.speculative=speculative; self.opener=urllib.request.build_opener(urllib.request.ProxyHandler({}))
    def request(self,path,payload=None,stream=False,limit=120):
        self.guard.assert_running(); remaining=min(self.guard.cfg['deadline_mono']-time.monotonic(),
            self.guard.cfg.get('deadline_wall',float('inf'))-time.time())
        if remaining<=0: raise TimeoutError('Experimentdeadline')
        req=urllib.request.Request(self.url+path,data=None if payload is None else json.dumps(payload).encode(),headers={'Content-Type':'application/json','Authorization':'Bearer '+self.secret})
        res=self.opener.open(req,timeout=max(.2,min(remaining,limit)))
        if stream: return res
        with res:
            data=res.read(16*1024**2+1)
            if len(data)>16*1024**2: raise RuntimeError('Onredelijk grote API-response')
            return json.loads(data)
    def wait(self):
        while True:
            self.guard.assert_running()
            if not P(self.guard.cfg['cgroup_file']).exists(): time.sleep(.25); continue
            try:
                h=self.request('/health',limit=2)
                if h.get('status')=='ok': break
            except (OSError,ValueError,urllib.error.URLError): pass
            time.sleep(.3)
        slots=self.request('/slots',limit=5)
        self.guard.assert_running()
        if isinstance(self.guard,GuardClient) and not self.guard.ready: raise RuntimeError('Watchdog not ready')
        if not isinstance(slots,list) or len(slots)!=1 or slots[0].get('n_ctx')!=self.ctx: raise RuntimeError(f'Exacte contextcapaciteit niet bevestigd via /slots: {slots}')
        return {'slots':slots,'context_verified':True}
    def tokens(self,prompt,add_special=True):
        result=self.request('/tokenize',{'content':prompt,'add_special':add_special}); t=result.get('tokens')
        if not isinstance(t,list) or not t or not all(isinstance(x,int) for x in t): raise RuntimeError('Tokenizer-resultaat ongeldig')
        return t
    def bench_prompt(self,n):
        # Same deterministic text and token prefix across configs; exact token count.
        text='A structured technical archive follows. Each record describes a different observation.\n'+''.join(f'Record {i:05d}: an instrument measures temperature, pressure, throughput, memory usage and elapsed time. The observation is independent of the previous record.\n' for i in range(max(32,n//17+20)))
        ids=self.tokens(text)
        if len(ids)<n: raise RuntimeError('Benchmarkprompt niet lang genoeg')
        return ids[:n]
    def completion(self,ids,n=64,warm=False,measure=True):
        payload={'prompt':ids,'n_predict':n,'temperature':0.0,'seed':74123,'top_k':1,'top_p':1.0,'min_p':0.0,'repeat_penalty':1.0,'ignore_eos':True,'cache_prompt':warm,'stream':True,'return_tokens':True}
        display=ui.enabled(); last_display=0.; first_token_time=None; first_token_count=0
        if display:
            ui.emit('request',state='prefill',prompt_total=len(ids),generation_target=n,generated=0,
                    label='Warm-cache request' if warm else 'Warm-up request' if n<64 else 'Cold request',
                    log_offset=ui.offset(self.guard.cfg.get('log_file')),reviewed_log=getattr(self,'dashboard_reviewed_log',False))
        start=time.monotonic(); first_chunk=None; final=None; chunks=0; token_ids=[]
        with self.request('/completion',payload,stream=True,limit=150) as res:
            while True:
                raw=res.readline(1024*1024+1)
                if not raw: break
                self.guard.assert_running()
                if len(raw)>1024*1024: raise RuntimeError('SSE-regel te groot')
                if not raw.startswith(b'data:'): continue
                v=raw[5:].strip()
                if v==b'[DONE]': break
                j=json.loads(v)
                if j.get('error'): raise RuntimeError(str(j['error']))
                if not j.get('stop'):
                    ids_chunk=j.get('tokens') or []
                    if not isinstance(ids_chunk,list) or any(type(t) is not int or t<0 for t in ids_chunk): raise RuntimeError('Ongeldige ruwe outputtoken-ID')
                    token_ids.extend(ids_chunk)
                if j.get('content') or j.get('tokens'):
                    chunks+=1
                    if first_chunk is None: first_chunk=time.monotonic()-start
                if display and (j.get('content') or j.get('tokens')) and not j.get('stop'):
                    now=time.monotonic(); count=len(token_ids)
                    if count and first_token_time is None: first_token_time=now; first_token_count=count
                    if now-last_display>=ui.INTERVAL:
                        stream_tps=(count-first_token_count)/(now-first_token_time) if first_token_time is not None and now>first_token_time and count>first_token_count else None
                        ui.emit('request_progress',state='generating',generated=count,ttft=first_chunk,stream_tps=stream_tps); last_display=now
                if j.get('stop') or 'timings' in j: final=j
        wall=time.monotonic()-start
        if final is None or not isinstance(final.get('timings'),dict): raise RuntimeError('Geen native eindtimings')
        t=final['timings']; p=t.get('prompt_n'); g=t.get('predicted_n'); cache=t.get('cache_n',0)
        if final.get('truncated') is not False: raise RuntimeError('Geen expliciete bevestiging dat truncatie afwezig was')
        if type(p) is not int or type(g) is not int or type(cache) is not int or p<0 or cache<0 or p+cache!=len(ids) or (not warm and cache!=0) or g!=n or len(token_ids)!=g: raise RuntimeError(f'Tokenboekhouding wijkt af: prompt={p}, cache={cache}, output={g}, verwacht={len(ids)}/{n}')
        if final.get('tokens_predicted',g)!=g: raise RuntimeError('Outputteller wijkt af van native timings')
        usage=final.get('usage') or {}
        if usage.get('completion_tokens',g)!=g or usage.get('prompt_tokens',len(ids))!=len(ids): raise RuntimeError('API-usage wijkt af van native timings')
        dn=t.get('draft_n',0); da=t.get('draft_n_accepted',0)
        if type(dn) is not int or type(da) is not int or not 0<=da<=min(dn,g): raise RuntimeError('Ongeldige speculative acceptance-tellers')
        if self.speculative and measure and n>=64 and dn<=0: raise RuntimeError('MTP niet actief: geen echte drafttokens gemeten')
        if not self.speculative and (dn or da): raise RuntimeError('Onverwacht speculative decoding actief')
        if warm and measure and cache==0: raise RuntimeError('Geen aantoonbaar prefix-cachehergebruik')
        pm=t.get('prompt_ms'); gm=t.get('predicted_ms')
        if not isinstance(pm,(float,int)) or not isinstance(gm,(float,int)) or pm<=0 or gm<=0 or first_chunk is None: raise RuntimeError('Ongeldige timing')
        if not all(__import__('math').isfinite(x) for x in (pm,gm,wall,first_chunk)): raise RuntimeError('Niet-eindige timing')
        if display: ui.emit('request_progress',state='complete',generated=g,evaluated_prompt=p,cached_prompt=cache,ttft=first_chunk,native={'gen':g*1000/gm,'prefill':p*1000/pm,'ttft':first_chunk})
        return {'gen':g*1000/gm,'prefill':p*1000/pm,'ttft':first_chunk,'wall':wall,'prompt_tokens':p,'cached_tokens':cache,'total_prompt_tokens':p+cache,'generated_tokens':g,'stream_chunks':chunks,'stream_token_count':len(token_ids),'token_ids_sha256':__import__('hashlib').sha256(json.dumps(token_ids).encode()).hexdigest(),'draft_n':dn,'draft_n_accepted':da,'acceptance_rate':da/dn if dn else None,'timings':t}
    def quality(self,deadline):
        tests=[('arithmetic','Calculate 137 * 19. Return only the integer, no explanation.','2603'),('instruction','Return exactly this string, with no punctuation or quotes: QUARTZ-739','QUARTZ-739'),('rust','Return only a Rust function named twice that takes x: i32 and returns i32, with body x * 2. No Markdown.','rust'),('logic','All Daxes are Mips. No Mips are Rols. Can any Dax be a Rol? Return only NO or YES.','NO'),('refactor','Refactor the Rust function fn positive(x: i32) -> bool { if x > 0 { true } else { false } } into a function with one Boolean expression. Return only the Rust function.','refactor')]
        filler=' '.join(f'Entry {i} records a normal observation of a weather instrument.' for i in range(160))
        tests.append(('recall','The access code for this archive is NEBULA-4831. '+filler+'\nWhat is the access code? Return only the exact code.','NEBULA-4831'))
        out=[]
        for name,p,expected in tests:
            if ui.enabled(): ui.emit('quality',done=len(out),passed=sum(x['status']=='pass' for x in out),label='Checking '+name)
            if time.monotonic()+12>deadline: out.append({'name':name,'status':'not_run','reason':'Insufficient remaining quality-stage allowance','remaining_seconds':max(0.,deadline-time.monotonic())}); continue
            qstart=time.monotonic(); qremaining=max(0.,deadline-qstart)
            try:
                j=self.request('/v1/chat/completions',{'messages':[{'role':'user','content':p}],'temperature':0,'seed':74123,'max_tokens':384,'stream':False},limit=min(100,max(1,deadline-time.monotonic())))
                c=j['choices'][0]; msg=c['message']; text=msg.get('content') or ''; clean=text.strip().strip('`').strip()
                if expected=='rust': passed=bool(re.fullmatch(r'(?:rust\s*)?fn\s+twice\s*\(\s*x\s*:\s*i32\s*\)\s*->\s*i32\s*\{\s*x\s*\*\s*2\s*\}',clean,re.S))
                elif expected=='refactor': passed=bool(re.fullmatch(r'(?:rust\s*)?fn\s+positive\s*\(\s*x\s*:\s*i32\s*\)\s*->\s*bool\s*\{\s*x\s*>\s*0\s*\}',clean,re.S))
                else: passed=clean==expected
                passed=passed and c.get('finish_reason')=='stop'
                if name=='recall': passed=passed and (j.get('usage') or {}).get('prompt_tokens',0)>=1000
                out.append({'name':name,'status':'pass' if passed else 'fail','finish_reason':c.get('finish_reason'),'usage':j.get('usage'),'output':text[:1000],'reasoning_present':bool(msg.get('reasoning_content'))})
            except Exception as e: out.append({'name':name,'status':'error','error':str(e)[:500]}); self.guard.assert_running()
            finally:
                if out and out[-1].get('name')==name: out[-1].update(elapsed_seconds=time.monotonic()-qstart,remaining_seconds_at_start=qremaining)
        # Tool use only inspected, never executed. Optional API support is reported separately.
        if ui.enabled(): ui.emit('quality',done=len(out),passed=sum(x['status']=='pass' for x in out),label='Checking tool-use response')
        if time.monotonic()+15<deadline:
            qstart=time.monotonic(); qremaining=max(0.,deadline-qstart)
            try:
                j=self.request('/v1/chat/completions',{'messages':[{'role':'user','content':'Call get_value with key alpha. Do not invent a result.'}],'tools':[{'type':'function','function':{'name':'get_value','description':'Get a value','parameters':{'type':'object','properties':{'key':{'type':'string'}},'required':['key']}}}],'tool_choice':'auto','temperature':0,'seed':74123,'max_tokens':384},limit=min(90,max(1,deadline-time.monotonic())))
                calls=j['choices'][0]['message'].get('tool_calls') or []; ok=any(x['function']['name']=='get_value' and json.loads(x['function']['arguments'])=={'key':'alpha'} for x in calls)
                ok=ok and j['choices'][0].get('finish_reason') in ('stop','tool_calls'); out.append({'name':'tool_use','status':'pass' if ok else 'fail','calls':calls})
            except Exception as e: out.append({'name':'tool_use','status':'error','error':str(e)[:500]}); self.guard.assert_running()
            finally:
                if out and out[-1].get('name')=='tool_use': out[-1].update(elapsed_seconds=time.monotonic()-qstart,remaining_seconds_at_start=qremaining)
        else: out.append({'name':'tool_use','status':'not_run','reason':'Insufficient remaining quality-stage allowance','remaining_seconds':max(0.,deadline-time.monotonic())})
        if ui.enabled(): ui.emit('quality',done=len(out),passed=sum(x['status']=='pass' for x in out),label='Smoke-check records complete; final qualification pending')
        return out

def log_evidence(path,config):
    # Initialization evidence is at the beginning; keep the end too for runtime errors.
    with open(path,'rb') as f:
        start=f.read(4*1024**2); f.seek(0,2); f.seek(max(0,f.tell()-250000)); end=f.read()
    text=(start+b'\n'+end).decode(errors='replace')
    off=re.findall(r'offloaded\s+(\d+)\s*/\s*(\d+)\s+layers',text,re.I)
    repeating=re.findall(r'offloading\s+(\d+)\s+repeating layers',text,re.I)
    output=bool(re.search(r'offloading output layer to GPU',text,re.I))
    precision=re.escape(config.get('kv_cache','q8_0'))
    # Actual cache allocation, not just requested CLI args. Require both types.
    kv=bool(re.search(r'K\s*\('+precision+r'\)',text,re.I) and re.search(r'V\s*\('+precision+r'\)',text,re.I)) or bool(re.search(r'type_k\s*=\s*[\'\"]?'+precision+r'\b',text,re.I) and re.search(r'type_v\s*=\s*[\'\"]?'+precision+r'\b',text,re.I))
    # Primary model is loaded first. Do not confuse a second (draft) model with target placement.
    primary=off[0] if off else None; rep=int(repeating[0]) if repeating else None; requested=config['gpu_layers']
    if requested:
        logged,total=map(int,primary) if primary else (-1,0)
        expected=min(requested,total)
        # Accept +/- one ONLY with matching repeating/output evidence, including legacy accounting.
        gpu_verified=bool(primary and (logged==expected or (output and rep is not None and logged==rep+1 and rep==requested) or (output and rep is not None and logged==rep and rep+1==requested)))
    else: gpu_verified=not primary or int(primary[0])==0
    gpu_kv=any(float(v)>0 for v in re.findall(r'\b(?:Vulkan\d+|CUDA\d+|ROCm\d+|HIP\d+)\s+KV buffer size\s*=\s*(\d+(?:\.\d+)?)',text,re.I))
    cpu_kv=bool(re.search(r'\bCPU(?:_Mapped)?\s+KV buffer size',text,re.I))
    # KV may have no dense attention in a GPU layer, so absence of GPU buffer is not by itself a mismatch.
    actual={}
    for k in ('n_batch','n_ubatch','n_threads','n_threads_batch'):
        matches=re.findall(r'(?<![\w])'+k+r'\s*=\s*(\d+)',text)
        if matches: actual[k]=int(matches[0])
    checks={'n_batch':'batch','n_ubatch':'ubatch','n_threads':'threads','n_threads_batch':'threads_batch'}
    mismatches={k:{'requested':config[v],'logged':actual[k]} for k,v in checks.items() if k in actual and actual[k]!=config[v]}
    if not config.get('kv_offload') and gpu_kv and config.get('speculative','none')=='none': mismatches['kv_offload']={'requested':False,'logged':'GPU KV buffer'}
    return {'offloaded_layers':primary,'repeating_layers':rep,'output_layer_offloaded':output,'gpu_placement_verified':gpu_verified,'kv_precision':config.get('kv_cache','q8_0'),'kv_precision_log_evidence':kv,'gpu_kv_buffer_logged':gpu_kv,'cpu_kv_buffer_logged':cpu_kv,'logged_runtime_values':actual,'runtime_mismatches':mismatches,'log_excerpt':'\n'.join(x for x in text.splitlines() if re.search(r'n_ctx\b|n_batch\b|n_ubatch\b|flash_attn|offload|KV buffer|K \(|V \(|type_k|type_v|repack|draft|lazy|mmap|moe.cache',x,re.I))[-8000:]}


def qwen4exp_allocation_evidence(path,config,estimate,allocation,gpu=None):
    """Verify target and optional draft cache records before measured warm-up.

    The reviewed source logs each regular K/V cache, then its K-only indexer.
    Do not infer the indexer allocation from a generic KV summary.
    """
    with open(path,'rb') as f: text=f.read(16*1024**2).decode(errors='replace')
    number=r'(\d+(?:\.\d+)?)'
    summary=re.compile(
        r'llama_kv_cache:\s*size\s*=\s*'+number+r'\s*MiB\s*\(\s*(\d+)\s*cells,\s*(\d+)\s*layers,\s*(\d+)\s*/\s*(\d+)\s*seqs\),\s*K\s*\(([^)]+)\):\s*'+number+r'\s*MiB,\s*V\s*\(([^)]+)\):\s*'+number+r'\s*MiB',re.I)
    markers=list(re.finditer(r'creating indexer KV cache,\s*size\s*=\s*(\d+)\s*cells',text,re.I))
    summaries=list(summary.finditer(text)); mtp=config.get('speculative')=='draft-mtp'
    contexts=2 if mtp else 1; cells=estimate['padded_context']; tol=0.025*1024**2
    if len(markers)!=contexts or len(summaries)!=2*contexts:
        raise RuntimeError('Qwen4Exp regular/indexer cache allocation logs missing or ambiguous')
    expected=[
        ('target_regular',estimate['target_k_bytes'],estimate['target_v_bytes'],estimate['kv_type'],estimate['kv_type'],len(estimate['target_dense_layer_ids']),allocation['gpu_kv_bytes_bound']),
        ('target_indexer',estimate['indexer_bytes'],0,estimate['indexer_type'],estimate['kv_type'],len(estimate['target_dense_layer_ids']),allocation['gpu_indexer_bytes_bound']),
    ]
    if mtp:
        expected.extend([
            ('draft_regular',estimate['draft_k_bytes'],estimate['draft_v_bytes'],estimate['draft_cache_type_k'],estimate['draft_cache_type_v'],len(estimate['draft_dense_layer_ids']),allocation['gpu_draft_kv_bytes_bound']),
            ('draft_indexer',estimate['draft_indexer_bytes'],0,estimate['draft_indexer_type'],estimate['draft_cache_type_v'],len(estimate['draft_dense_layer_ids']),allocation['gpu_draft_indexer_bytes_bound']),
        ])
    buffer_pattern=re.compile(r'llama_kv_cache:\s*(\S+)\s+KV buffer size\s*=\s*'+number+r'\s*MiB',re.I)
    rs_pattern=re.compile(r'llama_memory_recurrent:\s*(\S+)\s+RS buffer size\s*=\s*'+number+r'\s*MiB',re.I)
    def devices(matches):
        host=device=0.
        for m in matches:
            name=m.group(1); size=float(m.group(2))*1024**2
            if re.fullmatch(r'Vulkan\d+',name,re.I):
                if not gpu or name.lower()!=gpu['engine_device'].lower():
                    raise RuntimeError('Unexpected Qwen4Exp cache GPU device: '+name)
                device+=size
            elif name.lower() in ('cpu','cpu_mapped','vulkan_host'): host+=size
            else: raise RuntimeError('Unknown Qwen4Exp cache backend: '+name)
        return host,device
    result={}
    for i,(name,kb,vb,kt,vt,nlayers,device_bound) in enumerate(expected):
        m=summaries[i]; marker=markers[i//2]
        if int(marker.group(1))!=cells or not (summaries[2*(i//2)].end()<marker.start()<summaries[2*(i//2)+1].start()):
            raise RuntimeError('Unexpected Qwen4Exp indexer initialization order or context size')
        total,ncell,nlayer,nseq,nstream,k_type,k_mib,v_type,v_mib=m.groups()
        k=float(k_mib)*1024**2; v=float(v_mib)*1024**2; total_bytes=float(total)*1024**2
        if ((int(ncell),int(nlayer),int(nseq),int(nstream))!=(cells,nlayers,1,1)
                or k_type.lower()!=kt or v_type.lower()!=vt or abs(k-kb)>tol or abs(v-vb)>tol
                or abs(total_bytes-(kb+vb))>tol):
            raise RuntimeError('Qwen4Exp cache geometry or precision differs from preflight: '+name)
        start=marker.end() if i%2 else (summaries[i-1].end() if i else 0)
        buffers=list(buffer_pattern.finditer(text,start,m.start()))
        if not buffers: raise RuntimeError('Missing Qwen4Exp backend allocation log: '+name)
        host,device=devices(buffers); raw=kb+vb
        if host+device<raw-tol*len(buffers) or host+device>raw*1.12+tol*len(buffers):
            raise RuntimeError('Qwen4Exp cache buffer exceeds reviewed allocation envelope: '+name)
        if device>device_bound*1.12+tol*len(buffers) or (not device_bound and device>0):
            raise RuntimeError('Qwen4Exp cache placement exceeds approved VRAM allocation: '+name)
        if allocation.get('device_local_accounting_verified'):
            exact_key={'target_regular':'regular','target_indexer':'indexer','draft_regular':'draft_regular','draft_indexer':'draft_indexer'}[name]
            exact=allocation['gpu_exact_cache_payload_bytes'][exact_key]
            if device<exact-tol*len(buffers) or device>exact*1.12+tol*len(buffers):
                raise RuntimeError('Qwen4Exp cache placement differs from device-local admission: '+name)
        result[name]={'cells':cells,'layers':nlayers,'k_type':kt,'v_type':vt,'k_bytes':round(k),'v_bytes':round(v),
                      'host_buffer_bytes':round(host),'gpu_buffer_bytes':round(device)}
    rs=list(rs_pattern.finditer(text))
    rh,rg=devices(rs); rb=allocation['recurrent_state_bytes']+allocation['draft_rollback_bytes']
    rg_bound=allocation['gpu_recurrent_bytes_bound']+allocation['gpu_rollback_bytes_bound']
    if (rb and not rs) or rh+rg<rb-tol*max(1,len(rs)) or rh+rg>rb*1.12+tol*max(1,len(rs)):
        raise RuntimeError('Qwen4Exp recurrent state or rollback allocation differs from preflight')
    if rg>rg_bound*1.12+tol*max(1,len(rs)) or (not rg_bound and rg>0):
        raise RuntimeError('Qwen4Exp recurrent state exceeds approved VRAM placement')
    if allocation.get('device_local_accounting_verified'):
        exact=allocation['gpu_exact_cache_payload_bytes']['recurrent']+allocation['gpu_exact_cache_payload_bytes']['rollback']
        if rg<exact-tol*max(1,len(rs)) or rg>exact*1.12+tol*max(1,len(rs)):
            raise RuntimeError('Qwen4Exp recurrent placement differs from device-local admission')
    if allocation['ple_lazy_mapping_required']:
        logged_sizes=re.findall(r'tensor\s+per_layer_token_embd\.weight\s+\(size\s*=\s*(\d+)\s*MiB\)\s+lazy read enabled',text,re.I)
        if not logged_sizes or any(int(v)!=estimate['ple_table_bytes']//(1024**2) for v in logged_sizes):
            raise RuntimeError('Qwen4Exp PLE lazy mapping evidence missing')
        if re.search(r'POSIX_MADV_RANDOM.*failed|mmap failed',text,re.I):
            raise RuntimeError('Qwen4Exp lazy mapping or page-advice failure')
    # Compute arenas may be re-reserved; use per-backend maximum in each
    # context rather than summing repeated reports of the same arena.
    compute_pattern=re.compile(r'(?<!\S)(\S+)\s+compute buffer size\s*=\s*'+number+r'\s*MiB',re.I)
    compute_records=[]
    for i in range(contexts):
        start=summaries[2*i+1].end()
        end=summaries[2*i+2].start() if i+1<contexts else len(text)
        maxima={}
        for m in compute_pattern.finditer(text,start,end):
            name=m.group(1); maxima[name]=max(maxima.get(name,0.),float(m.group(2))*1024**2)
        host_compute=device_compute=0.
        for name,size in maxima.items():
            if re.fullmatch(r'Vulkan\d+',name,re.I):
                if not gpu or name.lower()!=gpu['engine_device'].lower(): raise RuntimeError('Unexpected compute GPU backend')
                device_compute+=size
            elif name.lower() in ('cpu','cpu_mapped','vulkan_host'): host_compute+=size
            else: raise RuntimeError('Unknown Qwen4Exp compute backend: '+name)
        if not maxima: raise RuntimeError('Missing Qwen4Exp compute allocation log')
        host_limit=allocation['scratch_bytes'] if i==0 else allocation['draft_work_bytes']
        if host_compute>host_limit+tol*len(maxima): raise RuntimeError('Qwen4Exp host compute allocation exceeds preflight')
        compute_records.append({'host_bytes':round(host_compute),'device_bytes':round(device_compute),'backends':maxima})
    if sum(x['device_bytes'] for x in compute_records)>allocation['gpu_scratch_bytes']+tol*len(compute_records):
        raise RuntimeError('Qwen4Exp device compute allocation exceeds preflight')
    return {'verified':True,'caches':result,'compute_allocations':compute_records,'recurrent_host_buffer_bytes':round(rh),
            'recurrent_gpu_buffer_bytes':round(rg),'ple_lazy_mapping_logged':allocation['ple_lazy_mapping_required'],
            'scope':'Initialization cache logs; not a measurement of peak backend compute allocations'}
