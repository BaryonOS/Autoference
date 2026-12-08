#!/usr/bin/env python3
"""Autoference v0.1.9 (persistent research sessions). Linux/llama.cpp; optional Optuna."""
import argparse, csv, datetime as dt, fcntl, hashlib, json, os, pathlib, random, re, secrets, shlex, shutil, signal, statistics, subprocess, sys, time, traceback
from zoneinfo import ZoneInfo
import dashboard as ui
import scheduling as sched
import research_session as research
import research_campaign as campaigns
import research_fidelity as fidelity
from hardware import G, M, topology, snapshot, preflight, reserve, active_processes, safety, platform_inventory
from gguf import discover, model_info, memory_estimate, unchanged
from catalog import register, space, baseline, norm, key, estimate_candidate, metrics, score, pareto, Search, numeric_bounds, numeric_contains, refine_numeric, draw_value, annotate_catalog
from adapter import probe, discover_device, require_flags, build_command, free_port, GuardClient, Server, log_evidence, guard_measurement_valid, qwen4exp_allocation_evidence, runtime_evidence_logging, verify_evidence_verbosity
from database import Database
from catalog import has,vram_budget,help_blocks
from research_campaign import gpu_execution_identity
from guard import atomic
from legacy import import_hypotheses,hypothesis
ROOT=pathlib.Path(__file__).resolve().parent; P=pathlib.Path; VERSION='0.1.9'; TZ=ZoneInfo('Europe/Amsterdam')
SCREEN_TOKENS=512; GEN=64; PROTOCOL='native-sse-cold512-gen64-v6-evidence-log4'; CLEANUP=55; INTERRUPTED=False
MIN_SESSION_SECONDS=CLEANUP+60+18  # minimum reference allowance + isolation-probe allowance + cleanup

def note(s): ui.note(s)
def handle(sig,frame):
    global INTERRUPTED
    INTERRUPTED=True
    raise KeyboardInterrupt

def parse():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('--version',action='version',version='Autoference '+VERSION)
    p.add_argument('mode',nargs='?',choices=['guided','quick','initial','adaptive','extended','long','custom','resume','plan-only'],default='guided',help='Guided setup (default), or an explicit benchmark/inspection mode')
    p.add_argument('--server',type=P,default=None,help='Path to existing llama-server')
    p.add_argument('--model',type=P,default=None,help='Existing GGUF or first shard; never download')
    p.add_argument('--model-root',type=P,action='append',default=[],help='Additional model search roots')
    p.add_argument('--output',type=P,default=P('~/ai/autotuner-results').expanduser())
    p.add_argument('--context',type=int,default=524288,help='Fixed context, never reduced automatically')
    p.add_argument('--minutes',type=float,default=None,help='Positive finite authorized wall budget in minutes, including setup and reporting; no fixed maximum')
    p.add_argument('--deadline',default=None,help='Optional absolute stop: HH:MM today (Europe/Amsterdam), or ISO 8601 date/time with UTC offset; never extends the session budget')
    sources=p.add_mutually_exclusive_group()
    sources.add_argument('--resume-run',default=None,metavar='RUN_ID',help='Use only compatible observations from this local run; requires resume mode')
    sources.add_argument('--resume-campaign',default=None,metavar='CAMPAIGN_ID',help='Resume observations from the selected compatible local campaign; requires resume mode')
    p.add_argument('--cpu-only',action='store_true',help='Do not probe or test GPU offloading')
    p.add_argument('--seed',type=int,default=74123)
    p.add_argument('--kv-cache',choices=['q8_0','f16'],default='q8_0',help='Reference K/V precision; F16 uses a separate protocol signature')
    p.add_argument('--optimizer',choices=['auto','fallback'],default='auto',help='Use local Optuna if installed; otherwise model-based kernel fallback')
    p.add_argument('--legacy-root',type=P,default=None,help='Explicit opt-in: read older benchmarks as unscored hypotheses only')
    p.add_argument('--primary-reference',default='auto',help='Named statically admissible reference: auto, cpu_only, cpu_low_memory, hybrid_gpu, admissible_static, or user_N')
    p.add_argument('--reference-config',type=P,action='append',default=[],help='Repeatable approved reference JSON; first supplied reference is primary (same model/context/KV)')
    p.add_argument('--retry-instrumentation',default=None,metavar='RUN_ID:EXPERIMENT_ID',help='Explicit one-run review of a prior v0.1.4 missing-evidence abort; original record stays unsafe')
    p.add_argument('--replay-config',type=P,default=None,help='Run a saved configuration through the same guarded final protocol; no indefinite serving')
    p.add_argument('--extra-reserve-gib',type=float,default=0,help='Increase host RAM reserve (never decrease)')
    p.add_argument('--dashboard',choices=('auto','rich','text','off'),default='auto',help='Local presentation only; auto uses Rich if installed and interactive, otherwise text')
    p.add_argument('--no-dashboard',dest='dashboard',action='store_const',const='off',help='Disable presentation events and renderer')
    p.add_argument('--list-models',action='store_true',help='Only list local candidates')
    args=p.parse_args()
    if (args.resume_run or args.resume_campaign) and args.mode not in ('resume','guided'): p.error('Resume source requires resume or guided mode')
    return args

def absolute_cutoff(value,wall):
    """Optional explicit cutoff. A past clock time never rolls over silently."""
    if value is None: return None
    if not isinstance(value,str): raise ValueError('Invalid absolute stop time')
    now=dt.datetime.fromtimestamp(wall,TZ)
    if re.fullmatch(r'\d{2}:\d{2}',value):
        try:
            h,m=map(int,value.split(':')); local=now.replace(hour=h,minute=m,second=0,microsecond=0,fold=0)
        except ValueError: raise ValueError('--deadline must be a valid HH:MM or ISO 8601 date/time with UTC offset')
        # At a clock change, require an unambiguous offset-bearing timestamp.
        alternative=local.replace(fold=1)
        if (alternative.utcoffset()!=local.utcoffset()
                or dt.datetime.fromtimestamp(local.timestamp(),TZ).replace(tzinfo=None)!=local.replace(tzinfo=None)):
            raise ValueError('Ambiguous or nonexistent local stop time; use ISO 8601 with explicit UTC offset')
        return local
    try:
        local=dt.datetime.fromisoformat(value)
        if local.tzinfo is None or local.utcoffset() is None: raise ValueError()
        return local.astimezone(TZ)
    except (ValueError,TypeError,OverflowError):
        raise ValueError('--deadline must be HH:MM today or ISO 8601 date/time with UTC offset')

def budget(a):
    start=time.monotonic(); wall=time.time()
    cutoff=absolute_cutoff(a.deadline,wall)
    minutes=research.session_minutes(a.mode,a.minutes,cutoff.timestamp()-wall if cutoff is not None else None)
    if not 524288<=a.context<=4_194_304: raise ValueError('Context buiten ondersteunde invoergrens')
    if not 0<=a.extra_reserve_gib<=1024: raise ValueError('Ongeldige RAM-reserve')
    seconds=minutes*60
    if cutoff is not None: seconds=max(0,min(seconds,cutoff.timestamp()-wall))
    try:
        dt.datetime.fromtimestamp(wall+seconds,TZ)
        if not __import__('math').isfinite(start+seconds): raise OverflowError()
    except (ValueError,OverflowError,OSError): raise ValueError('Session endpoint is outside the representable clock range')
    # Both absolute and monotonic endpoints remain binding; cleanup is still
    # subtracted from the deadline passed to each independent watchdog.
    return start,start+seconds,wall+seconds,cutoff.isoformat() if cutoff else None,minutes

def timing_args(minutes,deadline):
    args=[]
    if minutes is not None: args+=['--minutes',str(minutes)]
    if deadline is not None: args+=['--deadline',deadline]
    return args

def available_session(a,mode,minutes,deadline):
    settings=argparse.Namespace(**dict(vars(a),mode=mode,minutes=minutes,deadline=deadline))
    start,end,wall,_,_=budget(settings)
    return min(end-start,wall-time.time())

def guided_session_choice(a):
    """Selecting a preset explicitly authorizes its displayed relative budget."""
    deadline=a.deadline
    while True:
        options={'2':('quick',10),'3':('initial',45),'5':('extended',240),'6':('long',1440),'7':('resume',45)}
        eligible={}
        for k,(mode,default) in options.items():
            minutes=a.minutes if a.minutes is not None else default
            if available_session(a,mode,minutes,deadline)>=MIN_SESSION_SECONDS:
                eligible[k]=(mode,minutes)
        custom_available=available_session(a,'long',1440,deadline)>=MIN_SESSION_SECONDS
        note('Explicit session authorization; duration includes setup, cleanup and reporting.')
        note('Absolute stop: '+(deadline or 'none (relative budget only)'))
        note('  1. Finish without inference (default)')
        labels={'quick':'Quick functional validation','initial':'Initial exploratory research',
                'extended':'Extended adaptive research','long':'Long-duration investigation',
                'resume':'Resume compatible local research'}
        for k,(mode,minutes) in eligible.items():
            effective=max(0,available_session(a,mode,minutes,deadline))
            note(f'  {k}. {labels[mode]} (up to {minutes:g} min; currently {effective/60:.1f} min available)')
        if custom_available: note('  4. Custom duration (minutes, h or d; no fixed maximum)')
        else: note('  Insufficient execution time for any benchmark; no model will load.')
        note('  D. Set/change optional absolute stop time')
        choice=input('Choice [1]: ').strip().lower()
        if choice in ('','1','q'): return None
        if choice=='d':
            value=input('Stop today at HH:MM, ISO date/time with offset, or Enter for no absolute stop: ').strip()
            try: selected_cutoff=absolute_cutoff(value or None,time.time())
            except ValueError as exc: note(str(exc)); continue
            deadline=selected_cutoff.isoformat() if selected_cutoff is not None else None
            continue
        if choice=='4' and custom_available:
            try: minutes=research.parse_duration(input('Authorized duration (e.g. 30m, 4h, 2d): ').strip())
            except ValueError as exc: note(str(exc)); continue
            mode='custom'
        elif choice in eligible: mode,minutes=eligible[choice]
        else:
            note('Choose an available option.'); continue
        try: remaining=available_session(a,mode,minutes,deadline)
        except ValueError as exc: note(str(exc)); continue
        if remaining<MIN_SESSION_SECONDS:
            note('Insufficient time now for setup, a reference and cleanup; no benchmark started.')
            continue
        if mode=='resume':
            note('Resume uses only verified, compatible local Autoference observations; a fresh reference and all safety checks remain required.')
        if minutes>45:
            note(f'Authorize up to {minutes:g} minutes of local research (can finish sooner; never extends automatically).')
            if input('Type YES to authorize this duration: ').strip()!='YES': continue
            if available_session(a,mode,minutes,deadline)<MIN_SESSION_SECONDS:
                note('Insufficient time now; no benchmark started.'); continue
        return mode,minutes,deadline

def server_candidates():
    """Find existing executables in bounded conventional locations, without installation."""
    home=P.home()
    paths=[home / root / 'build/bin/llama-server' for root in
           ('ai/llama.cpp','llama.cpp','projects/llama.cpp','src/llama.cpp','Downloads/llama.cpp')]
    paths.append(home/'.local/bin/llama-server')
    hit=shutil.which('llama-server')
    if hit: paths.append(P(hit))
    out=[]; seen=set()
    for path in paths:
        try:
            path=path.resolve()
            if path.is_file() and os.access(path,os.X_OK) and path not in seen:
                seen.add(path); out.append(path)
        except OSError: continue
    return out

def path_server(a):
    choices=server_candidates() if a.server is None else [a.server]
    if not choices: raise RuntimeError('No local llama-server found. Run python3 autotune.py for guided setup.')
    path=choices[0].expanduser().resolve()
    if not path.is_file() or not os.access(path,os.X_OK):
        raise RuntimeError('No executable llama-server at '+str(path)+'. Run python3 autotune.py for guided setup.')
    return path

def model_roots(a):
    home=P.home()
    paths=list(a.model_root)+[home/'ai',home/'.cache/huggingface/hub',home/'.cache/llama.cpp',home/'models',home/'Downloads',home/'Documents']
    if os.environ.get('HF_HOME'): paths.append(P(os.environ['HF_HOME']).expanduser()/'hub')
    if os.environ.get('HF_HUB_CACHE'): paths.append(P(os.environ['HF_HUB_CACHE']).expanduser())
    if os.environ.get('XDG_CACHE_HOME'): paths.append(P(os.environ['XDG_CACHE_HOME']).expanduser()/'huggingface/hub')
    return list(dict.fromkeys(paths))

def choose_discovered(title, options, describe, pattern):
    """Explicit selection; a file picker is optional, never installed automatically."""
    note(title)
    for i,x in enumerate(options,1): note(f'  {i}. {describe(x)}')
    note('  P. Choose another file (file picker if available, or paste its path)')
    note('  Q. Cancel')
    while True:
        reply=input('Choice'+(' [1]' if len(options)==1 else '')+': ').strip().lower()
        if not reply and len(options)==1: reply='1'
        if reply=='q': return None
        if reply=='p':
            picker=shutil.which('zenity') if os.environ.get('DISPLAY') or os.environ.get('WAYLAND_DISPLAY') else None
            if picker:
                command=[picker,'--file-selection','--title='+title,'--filename='+str(P.home())+'/']
                if pattern=='*.gguf': command+=['--file-filter=GGUF models | *.gguf']
                try:
                    result=subprocess.run(command,capture_output=True,text=True,timeout=120)
                    if result.returncode==0 and result.stdout.strip(): return P(result.stdout.strip())
                except (OSError,subprocess.TimeoutExpired): pass
            value=input('Paste the complete file path (drag the file into the terminal if supported; Enter cancels): ').strip()
            if not value: return None
            # A terminal may shell-quote a dragged path. Do not execute it.
            try:
                tokens=shlex.split(value)
                if len(tokens)==1: value=tokens[0]
            except ValueError: pass
            return P(value).expanduser()
        if reply.isdecimal() and 1<=int(reply)<=len(options):
            item=options[int(reply)-1]
            return P(item['path']) if isinstance(item,dict) else P(item)
        note('Select one of the displayed choices.')

def guided_plan_blocker(manifest):
    if manifest.get('status')!='plan_only': return manifest.get('reason') or 'The plan did not complete.'
    if manifest.get('preflight_blocker'): return str(manifest['preflight_blocker'])
    if manifest.get('active_processes'): return 'Another inference, benchmark or download process is active.'
    if manifest.get('baseline_blocker'): return str(manifest['baseline_blocker'])
    if not manifest.get('baseline_allocation_estimate') or not manifest.get('allocation_plan',{}).get('admissible'):
        return 'No verified static allocation plan for the primary reference.'
    return None

def guided_start(a):
    if not sys.stdin.isatty():
        note('Guided setup requires an interactive terminal. For scripts, specify plan-only, quick or adaptive explicitly.')
        return 2
    if a.legacy_root or a.reference_config or a.replay_config:
        note('Advanced import/reference/replay options require an explicit mode. Guided setup does not import historical benchmarks.')
        return 2
    # Freeze a same-day clock choice at setup entry so midnight cannot silently
    # move an explicitly authorized stop to the next day.
    cutoff=absolute_cutoff(a.deadline,time.time())
    if cutoff is not None: a.deadline=cutoff.isoformat()
    budget(a)
    note('Autoference '+VERSION+' — guided local setup')
    note('No downloads or model loading during the plan. Context and precision stay fixed.')
    server=a.server or choose_discovered('Choose the local llama-server executable',server_candidates(),str,'llama-server')
    if server is None: return 0
    a.server=server; server=path_server(a)
    if a.model: model=a.model.expanduser()
    else:
        discovery_ui=ui.start(getattr(a,'dashboard','auto'),time.monotonic())
        try:
            ui.phase('discovery',detail='Discovering local model files; no downloads')
            models,_=discover(model_roots(a),time.monotonic()+90)
            ui.phase('discovery','complete',f'{len(models)} local model candidates')
        except BaseException:
            ui.emit('failure',status='interrupted' if INTERRUPTED else 'failed',reason='Model discovery did not complete'); raise
        finally: ui.stop(discovery_ui)
        def describe(x):
            p=P(x['path']); loc=x.get('snapshots',[])
            identity=('; snapshots: '+', '.join(z['revision'][:12] for z in loc)) if loc else ''
            aliases=f"; {len(x.get('alias_paths',[]))} additional paths to the same files"
            if x.get('distinct_snapshot_candidates'): aliases+='; other snapshot files are distinct, not verified identical'
            return f"{p.name} ({x['bytes']/G:.2f} GiB, {x['shards']} shard(s){identity}{aliases}) — {p.parent}"
        model=choose_discovered('Choose the GGUF model',models,describe,'*.gguf')
        if model is None: return 0
    model=model.expanduser().absolute()
    if not model.is_file(): raise RuntimeError('Model file does not exist: '+str(model))
    out=a.output.expanduser().resolve(); out.mkdir(mode=0o700,parents=True,exist_ok=True)
    plan_out=out/('guided-plan-'+secrets.token_hex(6)); plan_out.mkdir(mode=0o700)
    common=['--server',str(server),'--model',str(model),'--context',str(a.context),'--kv-cache',a.kv_cache,
            '--seed',str(a.seed),'--optimizer',a.optimizer,'--extra-reserve-gib',str(a.extra_reserve_gib)]
    common+=['--primary-reference',getattr(a,'primary_reference','auto'),'--dashboard',getattr(a,'dashboard','auto')]
    if a.cpu_only: common.append('--cpu-only')
    for root in a.model_root: common+=['--model-root',str(root)]
    command=[sys.executable,str(ROOT/'autotune.py')]
    note(f'Context: {a.context:,} tokens; K/V precision: {a.kv_cache}. Running inspection only.')
    completed=subprocess.run(command+['plan-only','--output',str(plan_out)]+common+timing_args(a.minutes,a.deadline))
    manifests=list(plan_out.glob('*/manifest.json'))
    if completed.returncode or len(manifests)!=1:
        note('Inspection did not complete successfully. No benchmark was started. Reports: '+str(plan_out))
        return 2
    manifest=json.loads(manifests[0].read_text())
    note('Plan report: '+str(manifests[0].with_name('report.md')))
    blocked=guided_plan_blocker(manifest)
    if blocked:
        note('STOP: '+blocked+' No benchmark started.')
        return 2
    primary=next((p for p in manifest.get('references',[]) if p.get('primary')),None)
    if primary:
        note('Primary reference: '+primary['id'])
        note('Other reference profiles are listed in the plan report. Use --primary-reference to explicitly choose one.')
        # Re-evaluate the exact named comparator rather than silently switching.
        # The adaptive child will repeat admission on live resource telemetry.
        common[common.index('--primary-reference')+1]=primary['id']
    note('Static plan passed. Runtime memory and isolation checks will run again before loading.')

    choice=guided_session_choice(a)
    if choice is None: return 0
    mode,minutes,deadline=choice
    if getattr(a,'retry_instrumentation',None): common+=['--retry-instrumentation',a.retry_instrumentation]
    if mode=='resume' and getattr(a,'resume_run',None): common+=['--resume-run',a.resume_run]
    if mode=='resume' and getattr(a,'resume_campaign',None): common+=['--resume-campaign',a.resume_campaign]
    return subprocess.run(command+[mode,'--output',str(out)]+common+timing_args(minutes,deadline)).returncode


def filehash(path,deadline):
    h=hashlib.sha256(); display=ui.enabled(); done=0; last=0.
    with open(path,'rb') as f:
        if display:
            total=os.fstat(f.fileno()).st_size
            ui.emit('work',label='Hashing runtime binary',done=0,total=total,unit='bytes')
        while True:
            if time.monotonic()>deadline: raise TimeoutError('Hashdeadline')
            b=f.read(4*M)
            if not b: break
            h.update(b)
            if display:
                done+=len(b); now=time.monotonic()
                if now-last>=ui.INTERVAL:
                    ui.emit('work',label='Hashing runtime binary',done=done,total=total,unit='bytes'); last=now
        if display: ui.emit('work',label='Hashing runtime binary',done=done,total=total,unit='bytes')
    return h.hexdigest()

def legacy_inventory(root,deadline):
    """Never silently mix legacy timings or model variants. Read-only bounded inspection."""
    result=[]
    if not root.is_dir(): return result
    wanted={'manifest.json','summary.csv','results.jsonl','selection.json','report.md'}
    for path in root.rglob('*'):
        if time.monotonic()>deadline or len(result)>=80: break
        if path.name not in wanted or not path.is_file(): continue
        try:
            with open(path,'r',encoding='utf-8',errors='replace') as f: data=f.read(65536)
            rec={'path':str(path),'bytes':path.stat().st_size,'used_for_ranking':False,'reason':'Geen gecontroleerde gelijkheid van modelhash, binaryhash, context, workload en meetprotocol.'}
            if path.suffix=='.csv': rec['columns']=next(csv.reader(data.splitlines()),[])
            elif path.suffix in ('.json','.jsonl'):
                sample=data.splitlines()[0] if path.suffix=='.jsonl' else data
                try:
                    obj=json.loads(sample); rec['keys']=list(obj)[:100] if isinstance(obj,dict) else ['array_or_scalar']
                except ValueError: rec['format']='partial/invalid JSON sample'
            result.append(rec)
        except OSError as e: result.append({'path':str(path),'error':str(e)})
    return result

def load_legacy_hypotheses(root,deadline,s,base,topo):
    if root is None: return [],[]
    return import_hypotheses(root.expanduser(),deadline,s,base,topo)

def validate_config(obj,space,topo,base):
    from catalog import project_configuration
    return project_configuration(obj,space,topo)[0]

def reference_profiles(a,s,topo,model,est,cap,gpu):
    """Fixed named comparators; explicit selection is never silently replaced."""
    cpu=norm(baseline(s,topo),topo); profiles=[]; display=ui.enabled(); checks=[0,0]
    def assess(cfg):
        result=estimate_candidate(cfg,model,est,a.context,cap,gpu,details=True)
        if display:
            checks[0]+=1; checks[1]+=result[1] is not None
            if checks[0]%32==0: ui.emit('reference_checks',evaluated=checks[0],admitted=checks[0]-checks[1],rejected=checks[1])
        return result
    for i,path in enumerate(a.reference_config):
        from catalog import project_configuration
        original=json.loads(path.expanduser().read_text())
        cfg,projection=project_configuration(original,s,topo)
        profiles.append({'id':f'user_{i+1}','kind':'user_approved','config':cfg,
                         'original_config':original,'configuration_projection':projection})
    profiles.append({'id':'cpu_only','kind':'conservative_cpu','config':cpu})
    low=cpu
    if est.get('architecture')=='qwen4exp':
        low=dict(cpu,batch=32,ubatch=32,repack=False,load_mode='mmap')
        if 'on' in s.get('lazy_mode',[]): low['lazy_mode']='on'
        low=norm(low,topo)
        if low!=cpu:
            profiles.append({'id':'cpu_low_memory','kind':'static_low_memory_cpu','config':low})
    if gpu and max(s['gpu_layers'])>0:
        best=None; best_blocked=None
        # Independently enumerate feasible hybrid profiles even when both CPU
        # references are blocked. No external timing or performance seed.
        anchors=[low] if low==cpu else [low,cpu]
        for anchor in anchors:
            for moe,kv in ((False,True),(True,True),(False,False),(True,False)):
                if moe and True not in s.get('cpu_moe',[]): continue
                if kv and True not in s.get('kv_offload',[]): continue
                for n in range(model['layers']+1,0,-1):
                    for op in s.get('op_offload',[True]):
                        cfg=dict(anchor,gpu_layers=n,kv_offload=kv)
                        if 'cpu_moe' in s: cfg['cpu_moe']=moe
                        if 'op_offload' in s: cfg['op_offload']=op
                        cfg=norm(cfg,topo)
                        allocation,why=assess(cfg)
                        if not why: best=cfg; break
                        if allocation and (best_blocked is None or
                            (max(0,allocation['host_bytes']-allocation['host_budget_bytes'])+
                             max(0,allocation['vram_bytes']-allocation['vram_budget_bytes']))<best_blocked[0]):
                            best_blocked=(max(0,allocation['host_bytes']-allocation['host_budget_bytes'])+
                                          max(0,allocation['vram_bytes']-allocation['vram_budget_bytes']),cfg)
                    if best: break
                if best: break
            if best: break
        profiles.append({'id':'hybrid_gpu','kind':'static_memory_feasible_gpu',
                         'config':best or (best_blocked[1] if best_blocked else None),
                         'blocker':None if best else 'No admissible GPU reference at fixed context and KV precision'})
    else:
        profiles.append({'id':'hybrid_gpu','kind':'static_memory_feasible_gpu','config':None,'blocker':'No safely mapped GPU (or CPU-only requested)'})
    for p in profiles:
        if p['config'] is not None:
            p['key']=key(p['config'])
            p['allocation_estimate'],p['blocker']=assess(p['config'])
    choice=getattr(a,'primary_reference','auto')
    if choice not in ('auto','admissible_static'):
        primary=next((p for p in profiles if p['id']==choice),None)
        if primary is None: raise RuntimeError('Unknown reference profile: '+choice)
        if primary['config'] is None: raise RuntimeError('Requested reference unavailable: '+choice+'; '+str(primary.get('blocker')))
    else:
        primary=next((p for p in profiles if p['config'] is not None and not p.get('blocker')),profiles[0])
    profiles=[primary]+[p for p in profiles if p is not primary]
    for i,p in enumerate(profiles): p['primary']=i==0
    if display: ui.emit('reference_checks',evaluated=checks[0],admitted=checks[0]-checks[1],rejected=checks[1])
    return profiles

def allocation_requirement(audit,reserve_bytes):
    """Required MemAvailable for candidates with an independently valid VRAM budget."""
    rows=[r for r in audit['candidates'] if r.get('allocation')]
    eligible=[r for r in rows if r['allocation']['vram_bytes']<=r['allocation']['vram_budget_bytes']]
    if not eligible: return {'status':'no_candidate_within_device_budget'}
    best=min(eligible,key=lambda r:r['allocation']['host_bytes'])
    al=best['allocation']; cap=al.get('required_cgroup_cap_bytes',__import__('math').ceil(al['host_bytes']/.91))
    return {'status':'static_estimate_not_measured','config':best['config'],'host_bytes':al['host_bytes'],
            'required_cgroup_cap_bytes':cap,'required_mem_available_bytes':cap+reserve_bytes,
            'current_host_budget_bytes':al['host_budget_bytes'],'additional_mem_available_bytes':
                max(0,cap-__import__('math').floor(al['host_budget_bytes']/.91)),
            'vram_bytes':al['vram_bytes'],'reason':best['reason']}

def plan_allocations(s,topo,profiles,model,est,ctx,cap,gpu,seed,deadline,limit=4096):
    """Bounded reproducible candidate audit, not the full Cartesian product."""
    rng=random.Random(seed); rows=[]; seen=set(); categories={}
    base=next(p['config'] for p in profiles if p['primary'])
    def inspect(c,source):
        if len(rows)>=limit or time.monotonic()>=deadline: return False
        c=norm(c,topo); ck=key(c)
        if ck in seen: return True
        seen.add(ck); alloc,reason=estimate_candidate(c,model,est,ctx,cap,gpu,details=True)
        rows.append({'config':c,'source':source,'admissible':reason is None,'reason':reason,'allocation':alloc})
        if reason:
            types=[]
            if 'VRAM estimate' in reason: types.append('VRAM')
            if 'RAM peak estimate' in reason: types.append('RAM')
            group='+'.join(types) if types else reason
            categories[group]=categories.get(group,0)+1
        if ui.enabled() and len(rows)%32==0:
            rejected=sum(categories.values()); ui.emit('plan',evaluated=len(rows),admitted=len(rows)-rejected,rejected=rejected,status='running')
        return True
    for p in profiles:
        if p['config'] is not None: inspect(p['config'],'reference:'+p['id'])
    anchors=[base]+[p['config'] for p in profiles if p['config'] is not None and not p['primary']]
    # Exhaust all GPU layer counts at the baseline batch, in each available
    # CPU-MoE/KV-placement combination; remaining dimensions get a bounded design.
    for n in range(1,max(s['gpu_layers'])+1):
        for moe in s.get('cpu_moe',[False]):
            for kv in s.get('kv_offload',[False]):
                cfg=dict(base,gpu_layers=n,kv_offload=kv)
                if 'cpu_moe' in s: cfg['cpu_moe']=moe
                if not inspect(cfg,'gpu_layer_sweep'): break
        if len(rows)>=limit or time.monotonic()>=deadline: break
    fields=[k for k in ('gpu_layers','cpu_moe','n_cpu_moe','kv_offload','batch','ubatch','repack','flash','load_mode','lazy_mode','moe_cache','host_buffer','speculative','draft_max','draft_ubatch','op_offload') if k in s and len(s[k])>1]
    levels={k:sorted(set(s[k])|set(numeric_bounds(s)[k][:2])) if k in numeric_bounds(s) else list(s[k]) for k in fields}
    for anchor in anchors:
        for i,k in enumerate(fields):
            for v in levels[k]:
                inspect(dict(anchor,**{k:v}),'one_factor')
            for j in fields[i+1:]:
                # Endpoints plus middle values cover representative interactions.
                for v in (levels[k][0],levels[k][len(levels[k])//2],levels[k][-1]):
                    for w in (levels[j][0],levels[j][len(levels[j])//2],levels[j][-1]):
                        cfg=dict(anchor,**{k:v,j:w})
                        if 'draft-mtp' in s.get('speculative',[]) and (k.startswith('draft_') or j.startswith('draft_')): cfg['speculative']='draft-mtp'
                        inspect(cfg,'pair_design')
            if len(rows)>=limit or time.monotonic()>=deadline: break
        if len(rows)>=limit or time.monotonic()>=deadline: break
    for _ in range(512):
        if not inspect({k:draw_value(s,k,rng,True) for k in s},'seeded_random'): break
    blocked=sum(not x['admissible'] for x in rows)
    ui.emit('plan',evaluated=len(rows),admitted=len(rows)-blocked,rejected=blocked,status='finished')
    return {'scope':'bounded candidate audit; not exhaustive Cartesian search','seed':seed,'limit':limit,
            'evaluated':len(rows),'admissible':len(rows)-blocked,'blocked':blocked,'blocked_by_reason':categories,
            'limit_or_deadline_reached':len(rows)>=limit or time.monotonic()>=deadline,'candidates':rows}

def final_metrics(data):
    """Fixed multi-context objective: 20% 512, 30% 2048, 50% 8192.
    Repeats at the same context are aggregated before weighting. Missing workload
    cannot be substituted with a short screen.
    """
    import math
    grouped={512:[],2048:[],8192:[]}
    for row in data.get('screen',[])+data.get('long',[]):
        n=row.get('total_prompt_tokens');
        if n in grouped: grouped[n].append(row)
    if len(grouped[512])<2 or not grouped[2048] or not grouped[8192]: return None
    ms={n:metrics(rs) for n,rs in grouped.items()}; w={512:.2,2048:.3,8192:.5}
    return {k:(math.exp(sum(w[n]*math.log(ms[n][k]) for n in w)) if k in ('gen','prefill') else sum(w[n]*ms[n][k] for n in w)) for k in ('gen','prefill','ttft','wall')}

def long_promotion_value(h,reference):
    # Used only for choosing who receives independent final validation, never as a final score.
    value=score(h['metrics'],reference)
    longer=h.get('long',[])
    if longer:
        # Compare long measurements only against other same-length results in finalist selection.
        return value
    return value

def history_rows(rows):
    out=[]
    for x in rows:
        if not campaigns.valid_screen_observation(x): continue
        out.append({'config':research.learning_config(x),'key':research.learning_key(x),'metrics':x['data']['metrics'],'phase':x['phase'],'repeats':len(x['data'].get('screen',[])),'duration':x['data'].get('screen_cost',x['data'].get('elapsed',0)) if x.get('resume_timing_eligible',True) else None,'long':[m for m in x['data'].get('long',[]) if any(campaigns.valid_cold_request(m,n) for n in fidelity.LEVELS)],'id':x.get('id')})
    return out

def quality_pass(x):
    try:
        q=x['data']['quality']
        return (len(q)==len(sched.QUALITY_NAMES) and {r['name'] for r in q}==set(sched.QUALITY_NAMES)
                and all(r['status']=='pass' for r in q))
    except (KeyError,TypeError): return False

def final_validation_pass(x,ref):
    """Independent complete v6 qualification; no missing or duplicate evidence."""
    import math
    try:
        if (ref is None or x['phase']!='final' or not quality_pass(ref) or not quality_pass(x)
                or not campaigns.valid_screen_observation(x)):
            return False
        d=x['data']; longer=d['long']
        if not all(any(campaigns.valid_cold_request(m,n) for m in longer) for n in (2048,8192)):
            return False
        if not all(any(campaigns.valid_cold_request(m,n) for n in (2048,8192)) for m in longer):
            return False
        computed=final_metrics(d); reported=d['final_metrics']
        if computed is None or not all(sched.finite_positive(reported.get(k))
                and math.isclose(reported[k],v,rel_tol=1e-9,abs_tol=1e-12) for k,v in computed.items()):
            return False
        for k in ('gen','prefill'):
            expected=[min(m[k] for m in d['screen']),max(m[k] for m in d['screen'])]
            spread=d['spread'][k]
            if (len(spread)!=2 or not all(math.isclose(a,b,rel_tol=1e-9,abs_tol=1e-12) for a,b in zip(spread,expected))
                    or (expected[1]-expected[0])/max(.001,d['metrics'][k])>.12):
                return False
        return True
    except (KeyError,TypeError,AttributeError,ValueError,OverflowError):
        return False

def measured_for_scheduling(rows):
    # Only verified executions and explicitly timing-compatible resume rows.
    return [x for x in rows if x.get('resume_timing_eligible',True)
            and campaigns.valid_screen_observation(x)]

def select_final_reference(final,refkey):
    matches=[x for x in final if x['key']==refkey]
    return next((x for x in matches if final_validation_pass(x,x)),matches[0] if matches else None)

def final_diagnostics(rows,refkey):
    final=[x for x in rows if x['phase']=='final']
    ref=select_final_reference(measured_for_scheduling(final),refkey)
    ref_ok=bool(ref and final_validation_pass(ref,ref))
    out=[]
    for x in final:
        item=sched.criteria(x,ref_ok,guard_measurement_valid(x['data'].get('guard')))
        qualified=x['status']=='ok' and ref_ok and final_validation_pass(x,ref)
        if not qualified and item['criteria'] and all(c['status']=='passed' for c in item['criteria']):
            item['criteria'].append({'criterion':'complete_scientific_evidence','status':'failed',
                'reason':'Token accounting, named quality tests, repeat spread or derived metrics did not satisfy the qualification gate'})
            item['counts']['failed']=item['counts'].get('failed',0)+1
        item.update(id=x['id'],key=x['key'],qualified=qualified,
                    status='qualified' if qualified else 'failed' if item['counts'].get('failed',0) else 'incomplete')
        out.append(item)
    return out

def record_schedule(manifest,run,entry):
    manifest.setdefault('scheduling_decisions',[]).append(entry)
    # Separate append-only event stream, so decisions survive subsequent aborts.
    with open(run/'scheduling.jsonl','a',encoding='utf-8') as f:
        f.write(json.dumps(entry,default=str)+'\n')

def execute_final(runner,c,current,manifest,run,purpose,reserve_seconds=0.):
    available=sched.remaining(runner.end,runner.wall,CLEANUP)
    plan=sched.decision(c,measured_for_scheduling(getattr(runner,'resume_observations',[])+current),available,reserve_seconds,purpose)
    record_schedule(manifest,run,plan)
    if plan['status']!='admitted':
        note(f"  Final not started: {purpose}; need {plan['estimate']['required_seconds']:.0f}s, available {available:.0f}s (reserve {reserve_seconds:.0f}s)")
        return None
    r=runner.execute(c,'final','final_validation',plan['allocated_seconds'],
                     display_reason=purpose,validation_schedule=plan)
    if r:
        current.append(r)
        record_schedule(manifest,run,{'purpose':purpose,'experiment_id':r['id'],'status':'execution_'+r['status'],
            'remaining_seconds':sched.remaining(runner.end,runner.wall,CLEANUP),
            'observed_stage_seconds':r['data'].get('stage_durations',{}),'qualification':r['data'].get('qualification')})
        display_validated(current,key(runner.manifest['baseline']))
    else:
        record_schedule(manifest,run,{'purpose':purpose,'status':'not_run','reason':'Launch-time budget or stop condition',
            'remaining_seconds':sched.remaining(runner.end,runner.wall,CLEANUP)})
    return r

def display_validated(rows,refkey):
    if not ui.enabled(): return
    try:
        # Use precisely the same qualification gate as the research report.
        final=[x for x in rows if x['phase']=='final' and x['status']=='ok' and guard_measurement_valid(x['data'].get('guard'))]
        ref=select_final_reference(final,refkey)
        qualified=[x for x in final if final_validation_pass(x,ref)] if ref and final_validation_pass(ref,ref) else []
        if not qualified: return
        rm=ref['data']['final_metrics']
        winners={}
        for label in ('gen','prefill','combined'):
            def rank(x):
                m=x['data']['final_metrics']; return score(m,rm) if label=='combined' else m[label]
            x=max(qualified,key=rank); winners[label]={'id':x['id'],'metrics':x['data']['final_metrics']}
        ui.emit('validated',winners=winners,reference={'id':ref['id'],'metrics':rm})
    except Exception:
        # A presentation-only error cannot invalidate an experiment.
        pass

def log_report(run,db,rid,manifest,status,reason,started,refkey):
    rows=db.rows(rid=rid) if db and rid else []; ok=[x for x in rows if x['status']=='ok' and guard_measurement_valid(x['data'].get('guard'))]; screens=[x for x in ok if campaigns.valid_screen_observation(x)]; final=[x for x in ok if x['phase']=='final'];
    ref=select_final_reference(final,refkey)
    reference=next((x for x in screens if x['phase']=='reference' and x['key']==refkey),None)
    def compact(x):
        d=x['data']; return {'id':x['id'],'key':x['key'],'config':x['config'],'phase':x['phase'],'category':x['category'],'metrics':d.get('metrics'),'final_metrics':d.get('final_metrics'),'screen':d.get('screen'),'long':d.get('long'),'prefix':d.get('prefix'),'quality':d.get('quality'),'spread':d.get('spread'),'evidence':d.get('evidence'),'safety':d.get('guard'),'allocation_estimate':d.get('allocation_estimate'),'command':d.get('command'),'replay_command':d.get('replay_command'),'elapsed':d.get('elapsed')}
    def final_pass(x): return final_validation_pass(x,ref)
    qualified=[x for x in final if final_pass(x)] if ref and final_pass(ref) else []; refm=ref['data'].get('final_metrics') if ref else None; screenref=reference['data']['metrics'] if reference else None
    def ranked(pool,mode,final_rank=False):
        if not pool: return None
        def f(x):
            m=x['data']['final_metrics'] if final_rank else x['data']['metrics']; return score(m,refm if final_rank else screenref) if mode=='combined' else m[mode]
        out=compact(max(pool,key=f))
        if final_rank: out['screen_metrics']=out['metrics']; out['metrics']=out['final_metrics']
        return out
    # Do not silently substitute screening candidates for a validated winner.
    chosen={k:ranked(qualified,k,True) for k in ('gen','prefill','combined')}; observed={k:ranked(screens,k) for k in ('gen','prefill','combined')}
    # Pareto front uses only same-session cold screen (not cached timing).
    fronts=pareto([dict(x['data']['metrics'],id=x['id'],config=x['config']) for x in screens])
    mode_counts={}
    for x in rows: mode_counts[x['category']]=mode_counts.get(x['category'],0)+1
    improvement={}
    if refm:
        for k,x in chosen.items():
            if x: improvement[k]={'generation_percent':100*(x['metrics']['gen']/refm['gen']-1),'prefill_percent':100*(x['metrics']['prefill']/refm['prefill']-1),'combined_percent':100*(score(x['metrics'],refm)-1),'same_as_reference':x['key']==refkey}
    reference_comparisons={}
    for p in manifest.get('references',[]):
        ck=p.get('key')
        f=next((x for x in qualified if x['key']==ck),None) if ck else None
        screen=next((x for x in screens if x['phase']=='reference' and x['key']==ck),None) if ck else None
        item={'kind':p['kind'],'primary':p['primary'],'config':p['config'],'blocker':p.get('blocker'),
              'screen':compact(screen) if screen else None,'final':compact(f) if f else None,
              'status':'final_validated' if f else 'screen_only' if screen else 'not_measured',
              'relative_final':{},'relative_screen':{}}
        for label,winner in chosen.items():
            if f and winner:
                m=winner['metrics']; r=f['data']['final_metrics']
                item['relative_final'][label]={'generation_percent':100*(m['gen']/r['gen']-1),'prefill_percent':100*(m['prefill']/r['prefill']-1),'combined_percent':100*(score(m,r)-1)}
        for label,winner in observed.items():
            if screen and winner:
                m=winner['metrics']; r=screen['data']['metrics']
                item['relative_screen'][label]={'generation_percent':100*(m['gen']/r['gen']-1),'prefill_percent':100*(m['prefill']/r['prefill']-1),'combined_percent':100*(score(m,r)-1)}
        reference_comparisons[p['id']]=item
    selected={'references':reference_comparisons,'relative_to_final_reference':improvement,'status':status,'reason':reason,'reference':compact(ref or reference) if ref or reference else None,'validated_smoke_winners':chosen,'best_observed_not_quality_certified':observed,'pareto_observed':fronts,'pareto_validated':pareto([dict(x['data']['final_metrics'],id=x['id'],config=x['config']) for x in qualified]),'final_objective_weights':{'512':.2,'2048':.3,'8192':.5},'optimizer':manifest.get('optimizer'),'experiment_count':len(rows),'elapsed_seconds':time.monotonic()-started,'categories':mode_counts,'validation_scope':'7 chat smoke tests (not general quality equivalence), 512/2048/8192 prompt tokens; 524288 capacity only if requested and confirmed via slots; no 524288 filled-context claim.'}
    diagnostics=final_diagnostics(rows,refkey)
    selected['qualification_diagnostics']=diagnostics
    selected['scheduling_decisions']=manifest.get('scheduling_decisions',[])
    selected['exploration_end_reason']=manifest.get('exploration_end_reason')
    selected['research_progress']=manifest.get('research_progress',{})
    selected['research_coverage']=manifest.get('research_coverage',{})
    selected['resume_sources']=manifest.get('resume_sources',[])
    selected['research_contract_schema']='research-progress-v1'
    for name in ('campaign_id','session_id','campaign_source_kind','measurement_identity','research_identity','resume_semantics'):
        selected[name]=manifest.get(name)
    selected['unused_budget_seconds']=max(0.,manifest.get('effective_budget_seconds',selected['elapsed_seconds'])-selected['elapsed_seconds'])
    atomic(run/'selection.json',selected)
    if ui.enabled():
        ui.emit('qualification_summary',qualified=sum(x['qualified'] for x in diagnostics),incomplete=sum(x['status']=='incomplete' for x in diagnostics),failed=sum(x['status']=='failed' for x in diagnostics),
                exploration_end_reason=selected['exploration_end_reason'],unused_budget_seconds=selected['unused_budget_seconds'])
    display_validated(rows,refkey)
    ui.stage('Writing structured results and summary')
    with open(run/'results.jsonl','w') as f:
        for x in rows: f.write(json.dumps(x,default=str)+'\n')
    with open(run/'summary.csv','w',newline='') as f:
        w=csv.writer(f); w.writerow(['id','phase','category','status','gen_tok_s','prefill_tok_s','ttft_s','wall_s','config','reason']);
        for x in rows:
            m=x['data'].get('metrics',{}); w.writerow([x['id'],x['phase'],x['category'],x['status'],m.get('gen'),m.get('prefill'),m.get('ttft'),m.get('wall'),x['key'],x['data'].get('reason','')])
    lines=['# Universal Inference Autotuner — eindrapport','',f'- Status: {status}',f'- Reden: {reason or "Normaal afgerond"}',f'- Duur: {selected["elapsed_seconds"]:.1f} s',f'- Experimenten: {len(rows)}; succesvol: {len(ok)}; eindvalidaties: {len(final)}',f'- Model: {manifest.get("model",{}).get("path","niet geselecteerd")}',f'- Modelhash (shardhashcombinatie): {manifest.get("model",{}).get("sha256")}',f'- Vereiste context: {manifest.get("context")} tokens (capaciteit apart gecontroleerd; geen volledig gevulde context geclaimd).',f'- KV-referentie: {manifest.get("kv_cache","q8_0")}, modelbestand ongewijzigd. MTP uitsluitend met echte acceptatietellers.', '- Eindscore: gewogen geometrisch gemiddelde van 512/2048/8192 tokens (20/30/50%); ontbrekende meting diskwalificeert.',f'- Kwaliteitscriteria: alle 7 smoke-tests moeten slagen bij referentie en kandidaat; geen bewijs van algemene numerieke/semantische equivalentie.', '', '## Beste eindgevalideerde configuraties']
    for k in ('gen','prefill','combined'):
        x=chosen[k]; lines.append(f'### {k}')
        if not x: lines.append('Geen kandidaat voldoet aan alle eindcriteria.'); continue
        m=x['metrics']; lines.extend([f'- Generatie {m["gen"]:.2f} tok/s; prefill {m["prefill"]:.2f} tok/s; TTFT (eerste zichtbare SSE-chunk) {m["ttft"]:.3f}s.',f'- Veiligheidspieken: `{json.dumps(x["safety"].get("peak",{}))}`',f'- Langere tests: `{json.dumps(x["long"],default=str)[:3000]}`',f'- Configuratie: `{json.dumps(x["config"])}`','- Ruw reproduceerbaar commando (NIET door de watchdog begrensd; gebruik bij voorkeur de veilige replay hieronder):','```bash',x['replay_command'],'```', '- Veilige herbenchmark: `python3 autotune.py adaptive --model '+shlex.quote(manifest['model']['path'])+' --server '+shlex.quote(manifest['server'])+' --context '+str(manifest['context'])+' --kv-cache '+manifest.get('kv_cache','q8_0')+' --replay-config '+shlex.quote(str(run/('best-'+k+'-config.json')))+'`'])
        atomic(run/('best-'+k+'-config.json'),x['config'])
    lines+=['','## Beste gemeten, nog niet algemeen kwaliteitsgevalideerde configuraties']
    for k,x in observed.items():
        if x: lines.append(f'- {k}: {x["metrics"]["gen"]:.2f} tok/s generatie; {x["metrics"]["prefill"]:.2f} tok/s prefill; experiment {x["id"]}; config `{json.dumps(x["config"])}`.')
    if not any(observed.values()): lines.append('Geen geldige benchmarkmetingen.')
    lines.extend(['','## Verandering tegenover de eindrefentie',json.dumps(improvement,ensure_ascii=False),'Kleine verschillen (circa <5%) en een meetspreiding tot 12% zijn geen overtuigend bewijs van versnelling; herhaal vóór productiegebruik.'])
    lines+=['','## Onderzoeksverdeling (aantallen, geen gegarandeerde tijdpercentages)',json.dumps(mode_counts,ensure_ascii=False),'','## Onverwachte resultaten (hypothesen, geen wetenschappelijke ontdekkingen)']
    if reference:
        rm=reference['data']['metrics']
        for x in screens:
            if x['category'] in ('interaction','novelty','random') and score(x['data']['metrics'],rm)>1.10: lines.append(f'- Experiment {x["id"]}: samengestelde score {score(x["data"]["metrics"],rm):.3f}× referentie; {x["category"]}; vereist onafhankelijke herhaling.')
    lines+=['','## Niet onderzocht / beperkingen','- Zie catalog.json voor alle ontdekte, toegestane en uitgestelde parameters.','- Geen universele acceleratorvalidatie, andere OS-adapters, compileronderzoek, volledige 128K/400K/524K-kwaliteitsmetingen, of andere modelgewichten. F16 is een afzonderlijk protocol.','- Geen volledige driver/kernel-crashgarantie. GPU VRAM/GTT wordt gemonitord, niet hard geïsoleerd.','- Geen energieclaim of langetermijnstabiliteitsclaim; ruwe telemetrie en logs per experiment.','- Een exacte instelling die niet in serverlog is bevestigd blijft onbewezen.','- Historical configuration import is opt-in only; external scores are never Autoference results.','- Exacte commando’s, model- en binary-identiteit, ruw bewijs: manifest.json, selection.json, experiments/*/guard-config.json, server.log en telemetry.jsonl.']
    lines+=['','## Research scheduling and compatible learning','- Observed coverage and convergence indicators (not global completion): '+json.dumps(selected['research_coverage']),'- Strategy proposal, rejection and execution counts: '+json.dumps(selected['research_progress']),'- Explicit compatible resume sources: '+json.dumps(selected['resume_sources']),'']
    lines+=['','## Final qualification diagnostics',f"- Exploration ended: {selected['exploration_end_reason'] or 'not reached'}; unused authorized budget: {selected['unused_budget_seconds']:.1f} s.",'- A successful experimental execution is not automatically a qualified finding.']
    for item in diagnostics:
        lines.append(f"- Experiment {item['id']}: {item['status']}; {json.dumps(item['counts'])}.")
        for criterion in item['criteria']:
            if criterion['status']!='passed': lines.append(f"  - {criterion['criterion']}: {criterion['status']} — {criterion['reason']}")
        lines.append('  - Observed stage durations (seconds): '+json.dumps(item['stage_durations_seconds']))
        if item['schedule']: lines.append('  - Scheduling decision: '+json.dumps(item['schedule']))
    lines+=['','## Named reference comparisons','Screen and final comparisons are separate; an unmeasured reference has no relative performance claim.']
    for name,p in reference_comparisons.items():
        lines.append(f"- {name} ({p['kind']}): {p['status']}; {p.get('blocker') or ''}")
        if p['relative_final']: lines.append('  - Final: '+json.dumps(p['relative_final']))
        if p['relative_screen']: lines.append('  - Screen only: '+json.dumps(p['relative_screen']))
    me=manifest.get('memory_estimate',{})
    if me.get('architecture')=='qwen4exp':
        def gib(v): return f'{v/G:.3f} GiB'
        lines+=['','## Qwen4Exp cache geometry (estimated, not measured)',
                f"- Padded capacity: {me['padded_context']:,} cells; one stream; target dense layers: {me['dense_layers']}.",
                f"- Target regular KV ({me['kv_type']}): {gib(me['kv_bytes'])}.",
                f"- Target K-only indexer ({me['indexer_type']}): {gib(me['indexer_bytes'])}; {me['indexer_key_head_width']} elements per cell; V: zero.",
                f"- Target F32 recurrent and PLE state before MTP rollback: {gib(me['recurrent_allow'])}.",
                f"- Additional bundled draft regular KV ({me['draft_cache_type_k']}/{me['draft_cache_type_v']}): {gib(me['draft_k_bytes']+me['draft_v_bytes'])}; draft indexer ({me['draft_indexer_type']}): {gib(me['draft_indexer_bytes'])}, only when MTP is active.",
                f"- PLE embedding table on disk: {gib(me['ple_table_bytes'])}."]
        for p in manifest.get('references',[]):
            al=p.get('allocation_estimate')
            if not al: continue
            lines.append(f"### {p['id']} — {'blocked: '+p['blocker'] if p.get('blocker') else 'statically admissible'}")
            for label,k in [('Host required working-set estimate','host_bytes'),('Host admission budget','host_budget_bytes'),('Full file-residency scenario','host_full_residency_upper_bytes'),('Host model weights','host_model_weight_bytes_bound'),('PLE active page span','ple_active_page_bytes_estimate'),('Target regular KV','regular_kv_bytes'),('Target indexer','indexer_cache_bytes'),('Recurrent state','recurrent_state_bytes'),('MTP rollback','draft_rollback_bytes'),('MTP regular KV','draft_kv_bytes_bound'),('MTP indexer','draft_indexer_bytes_bound'),('Cache bookkeeping','cache_bookkeeping_bytes'),('Target scratch','scratch_bytes'),('Draft scratch','draft_work_bytes'),('GPU estimated total','vram_bytes'),('GPU budget','vram_budget_bytes'),('GPU regular KV','gpu_kv_bytes_bound'),('GPU indexer','gpu_indexer_bytes_bound'),('GPU MTP indexer','gpu_draft_indexer_bytes_bound'),('Host GPU extra allowance','gpu_host_extra_bound'),('Vulkan staging','gpu_device_staging_bytes_bound'),('Context transfer reserve','gpu_context_transfer_bytes_bound'),('Pinned host graph subset','host_pinned_graph_subset_bytes_bound'),('Unverified GPU host duplication','unverified_gpu_host_duplication_bytes'),('GTT growth limit','gtt_growth_guard_bytes')]:
                if k in al: lines.append(f"- {label}: {gib(al[k])}.")
            if 'host_working_set_components' in al: lines.append('- Host accounting components (bytes; mapped/pinned subsets are not additional sums): '+json.dumps(al['host_working_set_components']))
            if 'gpu_host_accounting_reason' in al: lines.append('- '+al['gpu_host_accounting_reason'])
        lines.append('Clean lazy file pages may exceed the active working-set estimate; the independent cgroup and watchdog limits remain enforced. No measured peak is asserted.')
    if manifest.get('parameter_exclusions'):
        lines+=['','## Detected capabilities not admitted or fixed by this protocol']
        for entry in manifest['parameter_exclusions']:
            lines.append('- '+entry['name']+': '+entry.get('reason','')+'; excluded values: '+json.dumps(entry.get('excluded_values',[])))
    if 'allocation_requirement' in manifest:
        r=manifest['allocation_requirement']; lines+=['','## Lowest RAM requirement within current device budget']
        if 'required_mem_available_bytes' in r:
            for k in ('host_bytes','required_cgroup_cap_bytes','required_mem_available_bytes','additional_mem_available_bytes','vram_bytes'):
                lines.append(f'- {k}: {r[k]/G:.3f} GiB ({r[k]} bytes).')
            lines.append('- Configuration: '+json.dumps(r['config']))
        else: lines.append('- No evaluated allocation fits the independent VRAM budget.')
    if 'allocation_plan' in manifest:
        p=manifest['allocation_plan']
        lines+=['','## Allocation preflight audit',f"- Evaluated: {p['evaluated']}; admissible: {p['admissible']}; blocked: {p['blocked']}.",
                '- Blocked by reason: '+json.dumps(p['blocked_by_reason']),
                '- Full configurations, allocation estimates and explicit rejection reasons: allocation-plan.json.',
                '- Bounded deterministic design, not an exhaustive count of all possible combinations.']
    (run/'report.md').write_text('\n'.join(lines)+'\n'); return selected

def reviewed_unsafe_keys(rows,signature,searchspace,base,topo,output,manifest,request=None):
    """An explicit local, one-run exception for the identified logging defect.

    Never mutate the prior transaction, and never lift another record's veto.
    A retry requires the same model, binary, context, precision and canonical
    configuration, no measured tokens, a normal guard stop and original logs.
    """
    approved=None
    if request:
        from gguf import revision_matches,QWEN4EXP_REVIEWED
        match=re.fullmatch(r'(\d{8}-\d{6}-[0-9a-f]{8}):([1-9]\d*)',request)
        if not match: raise RuntimeError('Invalid instrumentation review identifier; expected RUN_ID:EXPERIMENT_ID')
        rid=match[1]; ident=int(match[2])
        found=[x for x in rows if x['run_id']==rid and x['id']==ident]
        if len(found)!=1: raise RuntimeError('Instrumentation review record not found uniquely in this database')
        old=found[0]; d=old['data']; prior=P(output)/rid
        prior_manifest=json.loads((prior/'manifest.json').read_text())
        old_protocol='native-sse-cold512-gen64-v5-admission-'+manifest['kv_cache']
        from catalog import project_configuration
        try: projected,projection=project_configuration(old['config'],searchspace,topo)
        except (RuntimeError,ValueError,TypeError,KeyError):
            projected=None; projection=None
        same=(prior_manifest.get('version')=='0.1.4' and prior_manifest.get('protocol')==old_protocol
              and prior_manifest.get('signature')==old['signature']
              and prior_manifest.get('model',{}).get('sha256') and prior_manifest['model']['sha256']==manifest['model']['sha256']
              and prior_manifest.get('server_sha256')==manifest.get('server_sha256')
              and prior_manifest.get('context')==manifest.get('context')
              and prior_manifest.get('kv_cache')==manifest.get('kv_cache')
              and revision_matches(prior_manifest.get('server_version',''),QWEN4EXP_REVIEWED)
              and revision_matches(manifest.get('server_version',''),QWEN4EXP_REVIEWED)
              and projected==base and d.get('config')==old['config'] and old['key']==key(old['config'])
              and manifest.get('runtime_evidence_logging',{}).get('level')==4)
        if not same: raise RuntimeError('Instrumentation review identity, protocol or primary configuration does not match')
        expected='Qwen4Exp initialization allocation evidence failed: Qwen4Exp regular/indexer cache allocation logs missing or ambiguous'
        gs=d.get('guard',{})
        if (old['status']!='unsafe' or old['phase']!='reference' or d.get('reason')!=expected
                or any(k in d for k in ('metrics','screen','long','final_metrics','quality'))
                or d.get('evidence',{}).get('context_verified') is not True
                or not guard_measurement_valid(gs) or gs.get('reason')!='Stopverzoek'):
            raise RuntimeError('Prior record is not a clean, pre-measurement missing-evidence abort')
        folder=prior/'experiments'/f'{ident:05d}'
        with (folder/'server.log').open('rb') as original_log:
            raw=original_log.read(16*1024**2+1)
        if len(raw)>16*1024**2: raise RuntimeError('Original log too large for narrow instrumentation review')
        log=raw.decode(errors='replace')
        guard_record=json.loads((folder/'guard-status.json').read_text())
        argv=json.loads((folder/'guard-config.json').read_text()).get('command')
        levels=re.findall(r'common_params_print_info:\s*verbosity\s*=\s*(\d+)\b',log)
        if (not levels or any(v!='3' for v in levels)
                or not re.search(r'\bserver_run_i:\s*model loaded\b',log)
                or re.search(r'llama_kv_cache:|creating indexer KV cache|RS buffer size|compute buffer size',log,re.I)
                or re.search(r'VK_ERROR_DEVICE_LOST|GPU reset|out of memory|VK_ERROR_OUT_OF_(?:DEVICE|HOST)_MEMORY|std::bad_alloc|oom-kill|(?:^|\s)E\s+',log,re.I|re.M)
                or guard_record.get('state')!='stopped' or guard_record.get('reason')!='Stopverzoek'
                or guard_record.get('cleanup_confirmed') is not True or guard_record.get('unit')!=gs.get('unit')
                or argv!=d.get('command') or not isinstance(argv,list)
                or any(v in argv for v in ('--verbosity','--log-verbosity','-lv','--verbose','--log-verbose','-v'))):
            raise RuntimeError('Original log or cleanup evidence does not establish the narrow verbosity-3 defect')
        approved=(rid,ident)
        manifest['instrumentation_retry_review']={'prior_run_id':rid,'prior_experiment_id':ident,
            'prior_status_unchanged':'unsafe','reason':'Missing instrumentation evidence at verbosity 3; no observed OOM in reviewed record; not a successful measurement',
            'original_log_sha256':hashlib.sha256(raw).hexdigest(),'scope':'explicit authorization for this run only',
            'configuration_key':key(base),'original_configuration_key':old['key'],
            'configuration_projection':projection}
        note('Explicit instrumentation review accepted for '+request+'; original unsafe record retained.')
    unsafe=set()
    for old in rows:
        if old['status']!='unsafe': continue
        if approved==(old['run_id'],old['id']): continue
        # Preserve the exact recorded canonical veto even if legacy
        # normalization projects it onto a different current domain.
        if old['signature']==signature or (isinstance(old.get('config'),dict) and old['key']==key(old['config'])):
            unsafe.add(old['key'])
        # Also veto the strictly reviewed equivalent current representation.
        try:
            if old['key']==key(old['config']):
                equivalent=validate_config(old['config'],searchspace,topo,base)
                unsafe.add(key(equivalent))
        except (RuntimeError,ValueError,TypeError,KeyError): pass
        if old['signature']!=signature:
            c=hypothesis(old,searchspace,base,topo)
            if c is not None: unsafe.add(key(c))
    return unsafe


def gpu_admission(mapped,s):
    """A discovered mapping is not authority to execute GPU work."""
    ident=gpu_execution_identity(mapped)
    if ident is None: return None,'No proven dedicated GPU mapping for this session'
    matches=[g for g in s.get('gpus',[]) if g.get('pci')==ident['pci']]
    if len(matches)!=1: return None,'GPU PCI device missing or ambiguous in live inventory'
    live=matches[0]
    if any(live.get(k)!=ident[k] for k in ('pci','vendor','device','driver','vram_total')):
        return None,'GPU hardware identity changed'
    if not isinstance(live.get('connectors'),list):
        return None,'GPU display connector state unavailable'
    if live['connectors']: return None,'GPU has an active display connector'
    for k in ('vram_total','vram_used','gtt_total','gtt_used'):
        if type(live.get(k)) is not int or live[k]<0:
            return None,'Missing or invalid GPU memory telemetry: '+k
    if live['vram_used']>live['vram_total'] or live['gtt_used']>live['gtt_total']:
        return None,'Inconsistent GPU memory telemetry'
    reason=safety(s,gpu_pci=ident['pci'],pre=True)
    if reason: return None,reason
    if type(live.get('busy')) is not int or not 0<=live['busy']<=10:
        return None,'Missing or invalid GPU activity telemetry'
    merged=dict(mapped,**live)
    if vram_budget(merged)<=0: return None,'GPU allocation budget exhausted; VRAM reserve retained'
    return merged,None

def device_probe_args(helptext):
    return ['--verbose','--list-devices'] if has(helptext,'--verbose') else '--list-devices'

def record_gpu_admission(manifest,run,discovered,admitted,reason,stage,sample=None):
    observed=None
    if sample is not None:
        pci=(discovered or {}).get('pci')
        observed={'timestamp':sample.get('ts'),'mem_available':sample.get('mem_available'),
                  'devices':[{k:g.get(k) for k in ('pci','vendor','device','driver','vram_total','vram_used',
                      'gtt_total','gtt_used','busy','connectors','link_width','link_speed')}
                      for g in sample.get('gpus',[]) if pci is None or g.get('pci')==pci],
                  'gpu_temperatures':{k:v for k,v in sample.get('temps',{}).items()
                      if k.startswith('amdgpu|') and (pci is None or pci in k)}}
    state={'schema':'gpu-admission-v1','admitted':admitted is not None,'observed':observed,
           'device':gpu_execution_identity(discovered),'reason':reason or 'admitted',
           'stage':stage,'timestamp':time.time()}
    previous=manifest.get('gpu_admission_current')
    manifest['gpu_admission_current']=state
    if previous is None or any(previous.get(k)!=state[k] for k in ('admitted','device','reason')):
        with open(run/'capability-transitions.jsonl','a',encoding='utf-8') as f:
            f.write(json.dumps(state,sort_keys=True)+'\n'); f.flush(); os.fsync(f.fileno())
        atomic(run/'manifest.json',manifest)
    return state

class Runner:
    def __init__(self,a,run,db,rid,sig,manifest,binary,helptext,model,topo,gpu,est,end,wall):
        self.a=a; self.run=run; self.db=db; self.rid=rid; self.sig=sig; self.manifest=manifest; self.binary=binary; self.help=helptext; self.model=model; self.topo=topo; self.gpu=gpu; self.est=est; self.end=end; self.wall=wall; self.stop_all=False
        self.resume_observations=[]
        self.discovered_gpu=manifest.get('discovered_gpu',gpu)
        self.last_gpu_probe=time.monotonic() if gpu is not None else float('-inf')
    def refresh_gpu(self,force=False):
        """At an experiment boundary, re-admit only the originally proven mapping."""
        if self.discovered_gpu is None: return False
        previous=self.gpu
        s=snapshot(); candidate,reason=gpu_admission(self.discovered_gpu,s)
        if candidate is None:
            self.gpu=None
        elif previous is not None and not force and time.monotonic()-self.last_gpu_probe<300:
            self.gpu=candidate
        elif sched.remaining(self.end,self.wall,CLEANUP)<45:
            self.gpu=None; reason='Insufficient authorized budget for full GPU capability recheck'
        elif not force and time.monotonic()-self.last_gpu_probe<60:
            self.gpu=None; reason='GPU recheck rate limited pending complete capability verification'
        else:
            self.last_gpu_probe=time.monotonic()
            self.gpu=None
            deadline=time.monotonic()+min(35.,sched.remaining(self.end,self.wall,CLEANUP)-2)
            def allowance(maximum):
                left=min(deadline-time.monotonic(),self.wall-CLEANUP-time.time())
                if left<2: raise RuntimeError('GPU capability recheck deadline')
                return min(maximum,left)
            try:
                unchanged(self.model)
                if active_processes(): raise RuntimeError('Other inference/download process active')
                if filehash(self.binary,deadline)!=self.manifest.get('server_sha256'):
                    raise RuntimeError('Runtime binary identity changed')
                fresh_help=probe(self.binary,'--help',timeout=allowance(10))
                require_flags(fresh_help)
                if help_blocks(fresh_help)!=help_blocks(self.help):
                    raise RuntimeError('Runtime capability declarations changed')
                if probe(self.binary,'--version',timeout=allowance(8))!=self.manifest.get('server_version'):
                    raise RuntimeError('Runtime version changed')
                text=probe(self.binary,device_probe_args(self.help),timeout=allowance(10))
                mapped,diagnostic=discover_device(text,snapshot())
                self.manifest['gpu_last_refresh_discovery']=diagnostic
                if gpu_execution_identity(mapped)!=gpu_execution_identity(self.discovered_gpu):
                    raise RuntimeError('Runtime GPU mapping identity changed: '+diagnostic['reason'])
                s=snapshot()
                candidate,reason=gpu_admission(mapped,s)
                if candidate is None: raise RuntimeError(reason)
                if active_processes(): raise RuntimeError('Other inference/download process active')
                self.gpu=candidate; reason=None
            except (RuntimeError,ValueError,OSError) as exc:
                reason='GPU capability recheck rejected: '+str(exc)
        record_gpu_admission(self.manifest,self.run,self.discovered_gpu,self.gpu,reason,'experiment_boundary',s)
        return (previous is None)!=(self.gpu is None)
    def cap(self,s): return max(0,int(s['mem_available']-reserve(s)-self.a.extra_reserve_gib*G))
    def valid(self,c,s=None):
        s=s or snapshot()
        gpu,reason=gpu_admission(self.gpu,s)
        if c['gpu_layers'] and gpu is None: return None,reason
        return estimate_candidate(c,self.model,self.est,self.a.context,self.cap(s),gpu)
    def execute(self,c,phase,category,seconds,ref_metrics=None,strategy=None,display_reason=None,validation_schedule=None,fidelity_plan=None):
        # Budget includes service launch, requests and termination; independent watchdog has its own absolute limit.
        if self.stop_all or INTERRUPTED or sched.remaining(self.end,self.wall,CLEANUP)<seconds: return None
        note(f'[{phase}/{category}] {key(c)} (max {seconds:.0f}s)')
        id=self.db.start(self.rid,self.sig,phase,category,key(c),c); d={'config':c,'search_strategy':strategy or category}; t0=time.monotonic(); guard=None; status='error'; error=None; intr=False
        d['stage_durations']={}; d['stage_reasons']={}; stage_name='initialization'; stage_start=t0
        if validation_schedule is not None: d['validation_schedule']=validation_schedule
        if fidelity_plan is not None: d['fidelity_plan']=dict(fidelity_plan)
        def advance(name):
            nonlocal stage_name,stage_start
            now=time.monotonic(); d['stage_durations'][stage_name]=now-stage_start
            stage_name=name; stage_start=now
        if ui.enabled(): ui.emit('experiment',id=id,phase=phase,category=category,strategy=strategy or category,reason=display_reason or ui.reason_for(category,strategy),config=dict(c),seconds=seconds)
        try:
            unchanged(self.model)
            # Check global preflight and GPU admission on the same fresh sample.
            # gpu_admission invokes the original GPU-specific safety gate.
            s=preflight(self.run,self.topo); d['preflight']=s
            if c['gpu_layers']:
                live,why=gpu_admission(self.gpu,s)
                if live is None:
                    self.gpu=None
                    record_gpu_admission(self.manifest,self.run,self.discovered_gpu,None,why,'launch',s)
                    status='skipped'; raise RuntimeError(why)
                self.gpu=live
            pci=self.gpu['pci'] if c['gpu_layers'] else None
            cap=self.cap(s); alloc,r=self.valid(c,s)
            if r: status='skipped'; raise RuntimeError(r)
            d['allocation_estimate']=alloc; d['host_memory_limit']=cap; d['preflight']=s
            if pci:
                d['gpu_execution_identity']=gpu_execution_identity(self.gpu)
            ui.emit('telemetry',sample=s)
            port=free_port(); secret=secrets.token_hex(18); command=build_command(self.binary,self.help,self.model,c,self.a.context,self.gpu,port,secret,self.manifest.get('server_version','')); cpus=self.topo['affinity'][c['affinity']]
            d['command']=command; d['replay_command']='taskset -c '+','.join(map(str,cpus))+' '+shlex.join(command)
            deadline=min(t0+seconds,self.end-CLEANUP); wall=min(self.wall-CLEANUP,time.time()+max(0.,deadline-time.monotonic()))
            if deadline<=time.monotonic() or wall<=time.time():
                status='skipped'; raise RuntimeError('Authorized experiment allowance expired before service launch')
            guard=GuardClient(self.run/'experiments'/f'{id:05d}',command,cpus,cap,deadline,wall,pci,minimum_ram=reserve(s)+self.a.extra_reserve_gib*G)
            if ui.enabled(): ui.emit('guard',**{k:guard.cfg.get(k) for k in ('status_file','telemetry_file','log_file','cgroup_file','memory_max')})
            ui.stage('Model loading / runtime initialization'); guard.start(); d['physical_execution_started']=True; server=Server(port,secret,guard,self.a.context,c.get('speculative')=='draft-mtp')
            if ui.enabled():
                from gguf import revision_matches,QWEN4EXP_REVIEWED
                server.dashboard_reviewed_log=revision_matches(self.manifest.get('server_version',''),QWEN4EXP_REVIEWED)
            d['evidence']=server.wait()
            ui.stage('Verifying runtime allocation evidence')
            logging=self.manifest.get('runtime_evidence_logging')
            if logging:
                try:
                    d['evidence']['runtime_evidence_verbosity']=verify_evidence_verbosity(guard.cfg['log_file'],logging)
                except (OSError,ValueError,RuntimeError) as exc:
                    status='unsafe'; self.stop_all=True
                    raise RuntimeError('Runtime instrumentation evidence failed: '+str(exc)) from exc
                guard.assert_running()
            if self.est.get('architecture')=='qwen4exp':
                try:
                    d['evidence']['qwen4exp_allocations']=qwen4exp_allocation_evidence(guard.cfg['log_file'],c,self.est,alloc,self.gpu if c['gpu_layers'] else None)
                except (OSError,ValueError,RuntimeError) as exc:
                    status='unsafe'; self.stop_all=True
                    raise RuntimeError('Qwen4Exp initialization allocation evidence failed: '+str(exc)) from exc
                guard.assert_running()
            advance('warmup'); ui.stage('Initialization evidence checks complete; warm-up')
            warm=server.bench_prompt(64); server.completion(warm,8); ids=server.bench_prompt(SCREEN_TOKENS); d['screen']=[]
            ui.stage('Cold screening requests')
            for i in range(2 if phase in ('reference','verify','final') else 1):
                advance(f'screen_512_{i+1}'); d['screen'].append(server.completion(ids,GEN))
            d['screen_elapsed']=time.monotonic()-t0; d['metrics']=metrics(d['screen']); d['spread']={k:[min(r[k] for r in d['screen']),max(r[k] for r in d['screen'])] for k in d['metrics']}
            if phase in ('screen','verify'):
                d['long']=[]
                if fidelity_plan and fidelity_plan.get('selected_tokens'):
                    n=fidelity_plan['selected_tokens']
                    need=fidelity.request_allowance(n,[d['metrics']])
                    if need is not None and need<=140 and min(deadline-time.monotonic(),wall-time.time())>need+10:
                        advance(f'cold_{n}'); ui.stage(f'Independent fidelity request: {n:,} prompt tokens')
                        d['long'].append(server.completion(server.bench_prompt(n),GEN))
                        d['fidelity_plan']['status']='measured'
                    else:
                        d['fidelity_plan']['status']='not_run'
                        d['fidelity_plan']['runtime_reason']='Observed screen cost or remaining allowance no longer supports request'
                elif fidelity_plan is not None:
                    d['fidelity_plan']['status']='not_run'
                elif phase=='verify' or (ref_metrics and (score(d['metrics'],ref_metrics)>=1.03 or category=='novelty')):
                    predicted=2048/max(1,d['metrics']['prefill'])+GEN/max(1,d['metrics']['gen'])+8
                    if deadline-time.monotonic()>max(20,predicted*1.6):
                        advance('cold_2048'); ui.stage('Promoted 2,048-token request')
                        d['long'].append(server.completion(server.bench_prompt(2048),GEN))
            if phase=='final':
                d['long']=[]
                for n in (2048,8192):
                    # No label for a context length not actually fed into the engine.
                    required=max(25,(n/max(1,d['metrics']['prefill'])+GEN/max(1,d['metrics']['gen']))*1.3+12)
                    if deadline-time.monotonic()<required:
                        d['stage_reasons'][f'cold_{n}']='Insufficient remaining experiment allowance for projected cold request'; break
                    advance(f'cold_{n}'); ui.stage(f'Final cold request: {n:,} prompt tokens')
                    d['long'].append(server.completion(server.bench_prompt(n),GEN))
                d['final_metrics']=final_metrics(d)
                if deadline-time.monotonic()>20:
                    advance('quality'); ui.stage('Final quality smoke checks'); d['quality']=server.quality(deadline-7)
                else:
                    ui.emit('quality',done=0,passed=0,label='Not run: insufficient remaining budget'); d['quality']=[]; d['stage_reasons']['quality']='Insufficient remaining experiment allowance'
                # Optional prefix work must not consume mandatory verification/cleanup slack.
                if deadline-time.monotonic()>max(25.,2*(2048/max(1,d['metrics']['prefill'])+GEN/max(1,d['metrics']['gen']))+20) and quality_pass({'data':d}) and d['final_metrics'] is not None:
                    try:
                        # Warm request after identical cold input. Check actual reused token count.
                        advance('optional_prefix'); ui.stage('Optional prefix-cache comparison')
                        ids2=server.bench_prompt(2048); cold=server.completion(ids2,GEN); server.completion(ids2,8,warm=True,measure=False); warm_result=server.completion(ids2,GEN,warm=True); d['prefix']={'cold':cold,'warm':warm_result}
                    except Exception as e: d['prefix']={'status':'not_validated','reason':str(e)}; guard.assert_running()
            advance('verification'); ui.stage('Final runtime and token-accounting verification')
            d['evidence'].update(log_evidence(guard.cfg['log_file'],c));
            e=d['evidence']; e['kv_placement_verified']=False
            if c.get('kv_offload') and c['gpu_layers']:
                # Offload can legitimately be CPU-only for output or recurrent-only GPU layers.
                rep=e.get('repeating_layers')
                if rep is not None:
                    kv_expected=sum(self.est.get('kv_layer_bytes',{}).get(i,0) for i in range(max(0,self.model['layers']-rep),self.model['layers']))>0
                    e['kv_placement_verified']=e['gpu_kv_buffer_logged'] if kv_expected else (e['cpu_kv_buffer_logged'] or e['gpu_kv_buffer_logged'])
                else: e['kv_placement_verified']=e['gpu_kv_buffer_logged']
            else: e['kv_placement_verified']=e['cpu_kv_buffer_logged'] and not e['gpu_kv_buffer_logged']
            if c.get('speculative')=='draft-mtp':
                # Target and draft logs can be interleaved. Speculative counters independently prove use.
                measured=d['screen']+d.get('long',[])
                e['mtp_acceptance_verified']=bool(measured) and all(r['draft_n']>0 and 0<=r['draft_n_accepted']<=min(r['draft_n'],r['generated_tokens']) for r in measured)
                if not e['mtp_acceptance_verified']: raise RuntimeError('MTP acceptatie niet bewezen')
            if not e['kv_placement_verified']: raise RuntimeError('KV placement not verified in runtime logs')
            if not e['kv_precision_log_evidence']: raise RuntimeError('KV-precisie niet bevestigd in serverlog')
            if not d['evidence']['gpu_placement_verified']: raise RuntimeError('GPU-offload niet geverifieerd')
            if d['evidence']['runtime_mismatches']: raise RuntimeError('Runtimewaarden wijken af van opdracht: '+str(d['evidence']['runtime_mismatches']))
            guard.assert_running()
            status='ok'
        except KeyboardInterrupt:
            status='interrupted'; error='Ctrl+C'; intr=True; self.stop_all=True
        except Exception as e:
            error=str(e)[:2000]
            if status!='skipped' and guard is None: self.stop_all=True  # preflight failed; avoid repeated launches
        finally:
            d['before_cleanup']=time.monotonic()-t0
            if error: d['stage_reasons'][stage_name]=error
            advance('cleanup'); ui.stage('Owned-process cleanup and transaction')
            if guard:
                # Avoid a second Ctrl+C skipping cleanup. The independent watchdog sees parent loss.
                old=signal.signal(signal.SIGINT,signal.SIG_IGN)
                try:
                    try: gs=guard.close()
                    except Exception as exc:
                        # Preserve the transaction and attempt owned-unit cleanup.
                        from guard import stop_unit
                        try: cleaned=bool(stop_unit(guard.cfg['unit']))
                        except Exception: cleaned=False
                        gs={'state':'error','supervisor_valid':False,'cleanup_confirmed':cleaned,'reason':str(exc)}
                finally: signal.signal(signal.SIGINT,old)
                d['guard']=gs
                if gs.get('state')=='unsafe' or gs.get('supervisor_valid') is not True or gs.get('cleanup_confirmed') is not True:
                    status='unsafe'; error=gs.get('reason') or 'Supervisor failure or unconfirmed cleanup'; self.stop_all=True
                elif gs.get('state')=='timeout':
                    status='timeout'; error=gs.get('reason') or 'Independent deadline'
                elif status=='ok' and not guard_measurement_valid(gs):
                    status='unsafe'; error='Unexpected watchdog terminal state'; self.stop_all=True
                # An OOM/driver fault in log must terminate the session, not merely one candidate.
                try:
                    log=P(guard.cfg['log_file']).read_text(errors='replace')[-500000:]
                    if re.search(r'VK_ERROR_DEVICE_LOST|GPU reset|out of memory|VK_ERROR_OUT_OF_(?:DEVICE|HOST)_MEMORY|std::bad_alloc|oom-kill',log,re.I): status='unsafe'; error='Allocatie- of driverfout in serverlog'; self.stop_all=True
                except OSError as exc:
                    if status=='ok': status='unsafe'; error='Missing server log: '+str(exc); self.stop_all=True
            d['elapsed']=time.monotonic()-t0; d['stage_durations']['cleanup']=time.monotonic()-stage_start
            if 'screen_elapsed' in d: d['screen_cost']=d['screen_elapsed']+max(0,d['elapsed']-d.get('before_cleanup',d['elapsed']))
            # Track complete elapsed time and fidelity separately; use actual screen-run cost including promoted measurements.
            if 'screen_elapsed' in d and phase in ('screen','verify'): d['screen_cost']=d['elapsed']
            if error: d['reason']=error
            if phase=='final':
                row={'id':id,'status':status,'config':c,'data':d,'key':key(c),'phase':phase}
                d['qualification']=sched.criteria(row,None,guard_measurement_valid(d.get('guard')))
                d['qualification']['locally_complete']=status=='ok' and final_validation_pass(row,row)
                d['qualification']['status']='locally_complete' if d['qualification']['locally_complete'] else 'failed' if status not in ('ok','skipped') or d['qualification']['counts'].get('failed',0) else 'incomplete'
            self.db.finish(id,status,d)
            if phase=='final':
                ui.emit('qualification',id=id,**d['qualification']); note(f"  Final qualification: {d['qualification']['status']}; {d['qualification']['counts']}")
            if ui.enabled():
                primary=phase=='reference' and any(p.get('primary') and p.get('key')==key(c) for p in self.manifest.get('references',[]))
                ui.emit('result',id=id,status=status,metrics=d.get('metrics'),guard=d.get('guard'),guard_valid=guard_measurement_valid(d.get('guard')),primary=primary,reason=error)
            note(f'  {status}: '+(f"{d['metrics']['gen']:.2f} gen tok/s, {d['metrics']['prefill']:.2f} prefill tok/s" if status=='ok' and 'metrics' in d else str(error or '')))
        if intr: raise KeyboardInterrupt
        return {'id':id,'status':status,'config':c,'key':key(c),'data':d,'phase':phase,'category':category}

def main():
    a=parse()
    if a.mode=='guided' and not a.list_models:
        try: return guided_start(a)
        except (KeyboardInterrupt,EOFError): note('Cancelled.'); return 130
        except (RuntimeError,ValueError,OSError) as exc: note('STOP: '+str(exc)); return 2
    started,end,wall,cutoff,minutes=budget(a); output=a.output.expanduser().resolve(); output.mkdir(mode=0o700,parents=True,exist_ok=True)
    # Single local owner lock across different output folders; never touch existing benchmarks.
    lockdir=P.home()/'.cache'/'universal-inference-autotuner'; lockdir.mkdir(mode=0o700,parents=True,exist_ok=True)
    lock=open(lockdir/'run.lock','a+');
    try: fcntl.flock(lock,fcntl.LOCK_EX|fcntl.LOCK_NB)
    except BlockingIOError: note('Andere autotuner-sessie actief; niets gestart.'); return 2
    rid=dt.datetime.now(TZ).strftime('%Y%m%d-%H%M%S')+'-'+secrets.token_hex(4); run=output/rid; run.mkdir(mode=0o700)
    manifest={'version':VERSION,'protocol':PROTOCOL+'-'+a.kv_cache,'kv_cache':a.kv_cache,'mode':a.mode,'context':a.context,'minutes':minutes,'cutoff':cutoff,'effective_budget_seconds':end-started,'cleanup_reserve_seconds':CLEANUP,'seed':a.seed,'start':dt.datetime.now(TZ).isoformat(),'deadline_wall':dt.datetime.fromtimestamp(wall,TZ).isoformat(),'safety':{'reserve':'max(8 GiB,15% MemTotal) plus user extra reserve','cpu_max_c':85,'gpu_max_c':90,'swap_delta_bytes':64*M,'GTT_delta_bytes':G,'isolation':'systemd user transient service, verified cgroup v2; GPU memory not hard-capped'}}
    db=None; signature=None; refkey=None; status='blocked'; reason=None; db_run=False
    dash=ui.start('off' if a.list_models else a.dashboard,started,end if a.mode!='plan-only' and not a.list_models else None)
    manifest['presentation']={'requested':a.dashboard,'mode':dash.initial_mode if dash else 'off','refresh_seconds':ui.INTERVAL if dash and dash.mode=='rich' else ui.TEXT_INTERVAL if dash else None,'scope':'local observation only; no extra inference requests'}
    try:
        if os.geteuid()==0 and a.mode!='plan-only' and not a.list_models: raise RuntimeError('Start als gewone ingelogde gebruiker, niet met sudo/root.')
        if min(end-time.monotonic(),wall-time.time())<MIN_SESSION_SECONDS and a.mode!='plan-only' and not a.list_models: raise RuntimeError('Insufficient session time for isolation, a reference and the cleanup reserve; no model loaded.')
        scan_end=max(time.monotonic()+5,min(end-30,time.monotonic()+90)) if a.mode!='plan-only' and not a.list_models else time.monotonic()+90
        inspection_end=scan_end if a.mode=='plan-only' or a.list_models else end
        ui.phase('discovery',detail='Discovering local model candidates')
        roots=model_roots(a)
        candidates,excluded=discover(roots,scan_end); manifest['model_candidates']=candidates; manifest['excluded_models']=excluded
        ui.phase('discovery','complete',f'{len(candidates)} candidates, {len(excluded)} excluded')
        if a.list_models:
            note(json.dumps(candidates,indent=2)); status='inventory_only'; return 0
        ui.phase('hardware',detail='Inspecting CPU topology, telemetry and local runtime')
        binary=path_server(a); topo=topology(); snap=snapshot(); ui.emit('telemetry',sample=snap); manifest['hardware']=topo; manifest['platform_inventory']=platform_inventory(binary); manifest['initial_telemetry']=snap; manifest['server']=str(binary); active=active_processes(); manifest['active_processes']=active; manifest['preflight_blocker']=safety(snap,pre=True)
        if a.mode!='plan-only' and safety(snap,pre=True): raise RuntimeError('Veiligheidsvoorcontrole: '+safety(snap,pre=True))
        if active and a.mode!='plan-only': raise RuntimeError('Bestaande benchmark/inference/download actief. Er wordt niets gestopt of gestart: '+json.dumps(active,ensure_ascii=False))
        ui.phase('hardware','complete','Initial hardware inspection recorded')
        ui.phase('capabilities',detail='Reading local runtime help and version')
        helptext=probe(binary,'--help',timeout=min(15,max(2,inspection_end-time.monotonic()))); (run/'llama-server-help.txt').write_text(helptext); version=probe(binary,'--version',timeout=min(12,max(2,inspection_end-time.monotonic()))); (run/'llama-server-version.txt').write_text(version); manifest['server_version']=version; ui.phase('capabilities','partial','Help and version read; device mapping pending'); ui.phase('hashing',detail='Hashing runtime binary'); manifest['server_sha256']=filehash(binary,scan_end); ui.phase('hashing','complete' if a.mode=='plan-only' else 'partial','Runtime binary hash recorded; model hashing follows if executing')
        # Catalog first; earlier measurements cannot define the initial search space.
        registry=register(helptext); atomic(run/'catalog.json',registry); require_flags(helptext)
        if a.model: selected=a.model.expanduser()
        else:
            if not candidates or candidates[0]['preference']<100: raise RuntimeError('Geen eenduidig Qwen4-model gevonden. Gebruik --model /pad/model.gguf of --list-models.')
            top=[x for x in candidates if x['preference']==candidates[0]['preference']]
            if len(top)>1: raise RuntimeError('Meerdere gelijkwaardige modelkandidaten; kies expliciet met --model: '+json.dumps([x['path'] for x in top]))
            selected=P(candidates[0]['path'])
        ui.phase('metadata',detail='Inspecting selected GGUF metadata')
        model=model_info(selected,min(end-30,time.monotonic()+180) if a.mode!='plan-only' else time.monotonic()+90,hash_files=a.mode!='plan-only'); manifest['model']=model; ui.emit('model',name=P(model['path']).name,arch=model['arch'],bytes=model['bytes'],context=a.context,kv=a.kv_cache); ui.stage('Deriving architecture-specific cache geometry'); est=memory_estimate(model,a.context,a.kv_cache,version,helptext); manifest['memory_estimate']=est
        manifest['runtime_evidence_logging']=runtime_evidence_logging(helptext,model,version)
        if est['train_context'] and a.context>est['train_context']: manifest['context_warning']='Aangevraagd contextvenster groter dan GGUF-trainingscontext; geen automatische RoPE-aanpassing of extrapolatiekwaliteitsclaim.'
        ui.phase('capabilities',detail='Mapping supported options and GPU capabilities')
        gpu=None; discovered_gpu=None
        discovery={'schema':'gpu-discovery-v1','reason':'not probed'}
        admission_reason=None; admission_sample=snap
        if a.cpu_only: admission_reason='CPU-only explicitly requested'
        elif active: admission_reason='Other inference/download process active'
        elif safety(snap,pre=True): admission_reason=safety(snap,pre=True)
        elif not has(helptext,'--list-devices'): admission_reason='Runtime does not declare --list-devices'
        else:
            try:
                devices=probe(binary,device_probe_args(helptext),timeout=min(12,max(2,inspection_end-time.monotonic())))
                (run/'llama-server-devices.txt').write_text(devices)
                admission_sample=snapshot()
                discovered_gpu,discovery=discover_device(devices,admission_sample)
                if gpu_execution_identity(discovered_gpu) is None:
                    admission_reason=discovery['reason'] if discovered_gpu is None else 'Incomplete stable GPU identity'
                    discovered_gpu=None
                else:
                    admission_sample=snapshot()
                    gpu,admission_reason=gpu_admission(discovered_gpu,admission_sample)
            except (RuntimeError,ValueError,OSError) as e:
                admission_reason='GPU capability probe failed: '+str(e); manifest['gpu_probe_warning']=str(e)
                discovered_gpu=None
        if discovered_gpu is None and discovery['reason']=='not probed': discovery['reason']=admission_reason
        manifest['discovered_gpu']=discovered_gpu
        manifest['gpu_discovery']=discovery
        manifest['safe_gpu']=gpu
        manifest['gpu_admission_initial']=record_gpu_admission(manifest,run,discovered_gpu,gpu,admission_reason,'initial',admission_sample)
        cap=max(0,int(snap['mem_available']-reserve(snap)-a.extra_reserve_gib*G)); manifest['host_cap_initial']=cap
        try: searchspace=space(helptext,topo,model,est,cap,discovered_gpu,a.context)
        except RuntimeError as exc:
            registry=annotate_catalog(helptext,{},model,est,gpu)
            atomic(run/'catalog.json',registry)
            manifest['parameter_exclusions']=[{'name':x['name'],'reason':x.get('exclusion_reason','')+'; entire search blocked: '+str(exc)} for x in registry if x.get('detected')]
            raise
        registry=annotate_catalog(helptext,searchspace,model,est,discovered_gpu)
        atomic(run/'catalog.json',registry)
        manifest['parameter_exclusions']=[{'name':x['name'],'reason':x.get('exclusion_reason','Outside approved domain'),
            'excluded_values':x.get('excluded_values',[])} for x in registry
            if x['status']!='enabled_in_search' or x.get('excluded_values')]
        ui.phase('capabilities','complete','Runtime options and exclusions recorded')
        ui.phase('planning',detail='Evaluating static allocation and reference profiles')
        profiles=reference_profiles(a,searchspace,topo,model,est,cap,gpu)
        # Every session obtains a performance-independent bounded static design.
        # A selected static comparator is not a measured winner.
        audit=plan_allocations(searchspace,topo,profiles,model,est,a.context,cap,gpu,a.seed,time.monotonic()+15 if a.mode=='plan-only' else min(end-CLEANUP,time.monotonic()+15))
        atomic(run/'allocation-plan.json',audit)
        manifest['allocation_plan']={k:v for k,v in audit.items() if k!='candidates'}
        manifest['allocation_requirement']=allocation_requirement(audit,reserve(snap)+a.extra_reserve_gib*G)
        if (profiles[0].get('blocker') and getattr(a,'primary_reference','auto')=='auto') or getattr(a,'primary_reference','auto')=='admissible_static':
            feasible=[r for r in audit['candidates'] if r['admissible']]
            if feasible:
                row=min(feasible,key=lambda r:(r['allocation']['host_bytes'],r['allocation']['vram_bytes'],key(r['config'])))
                for p in profiles: p['primary']=False
                profiles.insert(0,{'id':'admissible_static','kind':'static_bounded_design_reference','primary':True,
                    'config':row['config'],'key':key(row['config']),'allocation_estimate':row['allocation'],'blocker':None})
            elif getattr(a,'primary_reference','auto')=='admissible_static': raise RuntimeError('No statically admissible bounded-design reference on current telemetry')
        feasible_design=[r['config'] for r in audit['candidates'] if r['admissible']] if audit else []
        manifest['references']=profiles
        base=profiles[0]['config']; refkey=key(base); manifest['search_space']=searchspace; manifest['numeric_bounds']=numeric_bounds(searchspace); manifest['baseline']=base
        imported,inventory=load_legacy_hypotheses(a.legacy_root,min(time.monotonic()+8,end-30),searchspace,base,topo)
        manifest['legacy_import_enabled']=a.legacy_root is not None
        manifest['legacy_inventory']=inventory; manifest['legacy_hypotheses']=imported
        alloc,blocked=estimate_candidate(base,model,est,a.context,cap,gpu,details=True); manifest['baseline_allocation_estimate']=alloc; manifest['baseline_blocker']=blocked
        ui.phase('planning','complete' if not blocked else 'blocked',f"Primary reference {profiles[0]['id']}: "+(blocked or 'statically admissible'))
        if a.mode=='plan-only':
            note(f"Allocation plan: {audit['evaluated']} evaluated; {audit['blocked']} blocked; {audit['admissible']} admissible.")
            note(f"Primary reference: {profiles[0]['id']}; {'blocked' if blocked else 'statically admissible'}.")
            need=manifest.get('allocation_requirement',{})
            if blocked and 'required_mem_available_bytes' in need:
                note(f"Lowest required available RAM within VRAM budget: {need['required_mem_available_bytes']/G:.3f} GiB; additional {need['additional_mem_available_bytes']/G:.3f} GiB.")
            note(f'Plan opgeslagen in {run}. Geen inference gestart.'); status='plan_only'; return 0
        if blocked: raise RuntimeError('Volledige context met gekozen KV-precisie past niet volgens conservatieve raming: '+blocked+'; er wordt niet teruggeschakeld.')
        # Verify real, functional memory and CPU cgroup limits before any model load.
        ui.phase('isolation',detail='Live preflight and independent cgroup isolation probe')
        snap=preflight(run,topo); ui.emit('telemetry',sample=snap); cap=max(0,int(snap['mem_available']-reserve(snap)-a.extra_reserve_gib*G));
        if not shutil.which('systemd-run') or not shutil.which('systemctl'): raise RuntimeError('systemd user cgroups ontbreken; geen onbegrensde fallback.')
        if end-time.monotonic()<95: raise RuntimeError('Te weinig tijd voor isolatieprobe en benchmark.')
        iso=GuardClient(run/'isolation-probe',[sys.executable,'-c','import time; print("ISOLATION_OK",flush=True); time.sleep(2)'],topo['affinity']['all'],min(cap,512*M),min(end-CLEANUP,time.monotonic()+18),min(wall-CLEANUP,time.time()+18))
        if ui.enabled(): ui.emit('guard',**{k:iso.cfg.get(k) for k in ('status_file','telemetry_file','log_file','cgroup_file','memory_max')})
        iso.start()
        try:
            iso.proc.wait(timeout=32)
        except subprocess.TimeoutExpired: pass
        finally: iso_status=iso.close()
        manifest['isolation_probe']=iso_status
        if iso_status.get('supervisor_valid') is not True or iso_status.get('state')!='exited' or iso_status.get('returncode')!=0 or not iso_status.get('cleanup_confirmed') or 'ISOLATION_OK' not in P(iso.cfg['log_file']).read_text(errors='replace'): raise RuntimeError('Cgroup-isolatieprobe niet geslaagd; geen model geladen. Zie isolation-probe/server.log.')
        ui.phase('isolation','complete','Isolation probe passed existing checks')
        signature_payload={**({'presentation_mode':manifest['presentation']['mode'],'presentation_revision':1} if dash else {}),'model':model['sha256'],'binary':manifest['server_sha256'],'protocol':PROTOCOL+'-'+a.kv_cache,'scheduling_policy':sched.POLICY,'evidence_logging':manifest['runtime_evidence_logging'],'context':a.context,'cpus':topo['affinity'],'cpu':topo['cpuinfo'],'gpu':[(g['pci'],g['vendor'],g['device'],g['driver'],g['vram_total']) for g in snap['gpus']],'gpu_device':discovered_gpu['engine_device'] if discovered_gpu else None,'kernel':os.uname().release,'space':searchspace,'numeric_bounds':numeric_bounds(searchspace),'references':[(p['id'],p['config']) for p in profiles],'extra_reserve':a.extra_reserve_gib}
        signature=research.signature(signature_payload); manifest['signature']=signature
        # The v0.1.7 scheduler did not put its policy into the identity. Its
        # screening workload is unchanged; explicitly resumed exact identities
        # may be read, never silently relabelled or rewritten.
        compatible_signatures={signature:None}
        legacy_payload=dict(signature_payload); legacy_payload.pop('scheduling_policy',None)
        compatible_signatures[research.signature(legacy_payload)]='0.1.7'
        manifest['measurement_identity']=campaigns.measurement_identity(manifest)
        manifest['research_identity']={'policy':research.POLICY,'validation_policy':sched.POLICY,
            'optimizer_requested':a.optimizer,'search_domain_signature':research.signature(
                {'space':searchspace,'numeric_bounds':numeric_bounds(searchspace)}),
            'presentation':manifest['presentation'],'reference_keys':[p['key'] for p in profiles if p.get('key')],
            'extra_reserve_gib':a.extra_reserve_gib}
        measurement_key=(manifest['measurement_identity'] or {}).get('signature','exact:'+signature)
        db=Database(output/'experiments.sqlite3')
        # Fresh runs also rely on historical safety vetoes. Do not recover
        # or launch from a database whose integrity could not be established.
        db.integrity_check(min(end-CLEANUP-2,time.monotonic()+15))
        db.recover()
        previous=[]; provenance=[]; campaign_id='campaign-'+rid; source_kind='fresh'
        if a.mode=='resume':
            requested_run=getattr(a,'resume_run',None)
            requested_campaign=getattr(a,'resume_campaign',None)
            def configuration_allowed(config):
                from catalog import project_configuration
                return project_configuration(config,searchspace,topo)
            manifest['resume_diagnostics']={}
            previous,provenance=research.resume_rows(db,compatible_signatures,manifest,requested_run,
                campaign_id=requested_campaign,configuration_projection=configuration_allowed,
                diagnostics=manifest['resume_diagnostics'],deadline=end-CLEANUP-2)
            if not previous: raise RuntimeError('No verified compatible local observations to resume; start a fresh initial session instead.')
            source_kind='compatible_warm_start'
            if requested_campaign:
                campaign_id=requested_campaign; source_kind='resume_campaign'
            elif requested_run:
                linked=db.campaign_for_run(requested_run)
                if linked and campaigns.campaign_storage_signature(db,linked,manifest) is not None:
                    campaign_id=linked; source_kind='resume_run'
        if source_kind in ('resume_run','resume_campaign'):
            measurement_key=campaigns.campaign_storage_signature(db,campaign_id,manifest)
            if measurement_key is None: raise RuntimeError('Campaign identity changed before membership transaction')
        manifest['campaign_storage_signature']=measurement_key
        manifest['same_protocol_resume_enabled']=a.mode=='resume'
        manifest['resume_sources']=provenance
        manifest['research_policy']=research.POLICY
        manifest['campaign_id']=campaign_id
        manifest['campaign_source_kind']=source_kind
        manifest['session_id']=rid
        manifest['resume_semantics']='compatible observation reconstruction; no process or exact optimizer state restored'
        db.new_run(rid,signature,manifest,campaign_id,measurement_key,source_kind); db_run=True; atomic(run/'manifest.json',manifest)
        runner=Runner(a,run,db,rid,signature,manifest,binary,helptext,model,topo,gpu,est,end,wall)
        runner.resume_observations=previous
        # Prior unsafe trials remain vetoed across protocol revisions. Only
        # one explicitly identified, narrowly reviewed instrumentation abort
        # may be excluded from this run's veto; no record is modified.
        unsafe_keys=reviewed_unsafe_keys(db.rows(status='unsafe'),signature,searchspace,base,topo,output,manifest,getattr(a,'retry_instrumentation',None))
        atomic(run/'manifest.json',manifest)

        if refkey in unsafe_keys: raise RuntimeError('Reference has a prior safety/evidence abort; explicit review required. Only a verified v0.1.4 verbosity-3 abort may use --retry-instrumentation RUN_ID:EXPERIMENT_ID.')
        replay=None
        if a.replay_config:
            replay=validate_config(json.loads(a.replay_config.expanduser().read_text()),searchspace,topo,base)
            if key(replay) in unsafe_keys or runner.valid(replay)[1]: raise RuntimeError('Replayconfig onveilig of eerder geblokkeerd')
        ui.phase('reference',detail='Measuring admitted reference profiles')
        timing_history=measured_for_scheduling(previous)
        first_budget=max(60.,sched.estimate_screen(base,timing_history,False)['required_seconds']) if timing_history else 170.
        first_budget=min(first_budget,max(0.,sched.remaining(end,wall,CLEANUP)-2))
        if first_budget<60: raise RuntimeError('Insufficient authorized time for the minimum initial reference allowance')
        reference=runner.execute(base,'reference','reference:'+profiles[0]['id'],first_budget)
        if not reference or reference['status']!='ok': raise RuntimeError('Geen betrouwbare referentiemeting; gestopt. '+str(reference and reference['data'].get('reason')))
        ref=reference['data']['metrics']; initial_cost=reference['data']['elapsed'];
        manifest['scheduling_policy']=sched.POLICY
        research_seed=research.resumed_seed(a.seed,provenance)
        rng=random.Random(research_seed); search=Search(searchspace,topo,base,rng,seed=research_seed,backend=a.optimizer,hypotheses=[h['config'] for h in imported]); manifest['optimizer']=search.model.metadata()
        current=[reference]; reference_keys={refkey}; measured_references=[base]
        # Complete the primary reference first to learn actual quality cost.
        # Never borrow time from the user's session limit; an insufficient quick
        # budget legitimately produces only screened observations.
        primary_final=None
        primary_est=sched.estimate_validation(base,measured_for_scheduling(previous+current))
        if a.mode!='quick' or sched.remaining(end,wall,CLEANUP)>=2*primary_est['required_seconds']+40:
            ui.phase('final',detail='Priority independent primary-reference validation')
            available=sched.remaining(end,wall,CLEANUP)
            primary_reserve=primary_est['required_seconds']+40 if available>=2*primary_est['required_seconds']+42 else 0.
            primary_final=execute_final(runner,base,current,manifest,run,'Primary reference: complete mandatory stages before broader exploration',primary_reserve)
            if primary_final and sched.retryable(primary_final) and not runner.stop_all:
                primary_final=execute_final(runner,base,current,manifest,run,'Retry incomplete primary reference with new workload estimate') or primary_final
            ui.phase('final','complete' if primary_final and primary_final['status']=='ok' and final_validation_pass(primary_final,primary_final) else 'partial','Priority reference validation attempt ended')
        # Distinct references share a measurement only when canonical keys match.
        for p in profiles[1:]:
            cfg=p['config']
            if cfg is None or p.get('blocker') or p.get('key') in reference_keys: continue
            ck=key(cfg)
            if ck in unsafe_keys:
                p['blocker']='Prior unsafe trial requires human review'; continue
            if runner.stop_all: break
            per=sched.estimate_screen(cfg,measured_for_scheduling(previous+current),False)['required_seconds']
            pending_primary=0 if primary_final and primary_final['status']=='ok' and final_validation_pass(primary_final,primary_final) else sched.estimate_validation(base,measured_for_scheduling(previous+current))['required_seconds']
            reserve_final=sched.estimate_validation(base,measured_for_scheduling(previous+current))['required_seconds']
            if sched.remaining(end,wall,CLEANUP)<per+pending_primary+reserve_final+35:
                p['blocker']='Insufficient budget for screen and independent validation'; continue
            r=runner.execute(cfg,'reference','reference:'+p['id'],per)
            reference_keys.add(ck)
            if r:
                current.append(r)
                if r['status']=='ok': measured_references.append(cfg)
        ui.phase('reference','stopped' if runner.stop_all else 'complete','Reference phase ended; unavailable profiles are not measured')
        ui.phase('exploration',detail='Model-guided and protected exploratory candidate selection')
        history=history_rows(previous+current)
        seen={research.learning_key(x) for x in previous if x['status'] in ('ok','unsafe','error','timeout') and x['phase'] in ('screen','verify','final')}|unsafe_keys|reference_keys
        verified={research.learning_key(x) for x in previous if x['phase'] in ('verify','final')}
        excluded={'screen':seen,'verify':verified}
        progress=research.ResearchProgress(); progress.observe(history)
        budget_blocked=set()
        last_checkpoint=time.monotonic(); last_drift=0; last_periodic_final=0
        last_checkpoint_execution=0
        exploration_end='replay_requested' if replay else 'budget_or_bounded_search'
        def checkpoint(label):
            nonlocal last_checkpoint,last_checkpoint_execution
            stats=progress.snapshot()
            coverage=progress.coverage(searchspace,history,search.interactions)
            data={'schema':'research-progress-v1','event':label,'policy':research.POLICY,'research_seed':research_seed,
                  'campaign_id':campaign_id,'session_id':rid,'measurement_identity':manifest['measurement_identity'],
                  'authorized_budget_seconds':manifest['effective_budget_seconds'],
                  'resume_source_runs':[p['run_id'] for p in provenance],'last_experiment_id':current[-1]['id'] if current else None,
                  'remaining_seconds':sched.remaining(end,wall,CLEANUP),'research_progress':stats,'coverage':coverage,
                  'gpu_admission':manifest.get('gpu_admission_current'),
                  'optimizer':search.model.metadata(),'next_policy_slots':list(reversed(search.policy)),
                  'scope':'reconstruct from durable compatible observations; not an exact RNG continuation'}
            seq=db.checkpoint(rid,signature,data)
            atomic(run/'checkpoint.json',dict(data,sequence=seq))
            manifest['research_progress']=stats; manifest['research_coverage']=coverage
            ui.emit('research_progress',**stats,coverage=coverage,schema='research-progress-v1',
                    campaign_id=campaign_id,session_id=rid,checkpoint_sequence=seq,
                    authorized_budget_seconds=manifest['effective_budget_seconds'],
                    remaining_seconds=data['remaining_seconds'])
            last_checkpoint=time.monotonic(); last_checkpoint_execution=progress.physical_executions
        checkpoint('after_initial_reference')
        # Quick remains a deliberately small functional check; adaptive modes
        # have no maximum experiment or selection-round count.
        while not replay and not runner.stop_all and not INTERRUPTED:
            if a.mode=='quick' and progress.physical_executions>=4:
                exploration_end='quick_functional_scope_completed'; break
            # Refresh only between owned trials; never reset evidence or vetoes.
            if runner.refresh_gpu():
                budget_blocked.clear()
                progress.progress('capability_refresh',True)
                if runner.gpu is not None: note('Previously discovered GPU re-admitted after full capability verification.')
                checkpoint('gpu_admission_transition')
            if progress.exhausted():
                exploration_end=progress.stopping_reason(); break
            valid_rows=measured_for_scheduling(previous+current)
            live_valid=measured_for_scheduling(current)
            primary_pending=not any(x['phase']=='final' and x['key']==refkey and final_validation_pass(x,x) for x in live_valid)
            qualified_keys={x['key'] for x in live_valid if x['phase']=='final' and final_validation_pass(x,x)}
            final_attempts={}
            for row in current:
                if row['phase']=='final': final_attempts.setdefault(row['key'],[]).append(row)
            def pending_candidate(row):
                ck=research.learning_key(row); prior=final_attempts.get(ck,[])
                return (row['phase'] in ('screen','verify','final') and ck not in reference_keys
                        and ck not in unsafe_keys and ck not in qualified_keys
                        and (not prior or (len(prior)<2 and sched.retryable(prior[-1])))
                        and campaigns.valid_screen_observation(row)
                        and (not research.learning_config(row)['gpu_layers'] or runner.gpu is not None))
            # Performance-compatible historical rows may have incompatible
            # duration evidence. Select by verified throughput, estimate cost
            # only from the separate timing-compatible view.
            promising=max((x for x in previous+current if pending_candidate(x)),
                          key=lambda x:score(x['data']['metrics'],ref),default=None)
            final_reserve=35.
            if primary_pending: final_reserve+=sched.estimate_validation(base,valid_rows)['required_seconds']
            if promising and research.learning_key(promising) not in qualified_keys:
                final_reserve+=sched.estimate_validation(research.learning_config(promising),valid_rows)['required_seconds']
            elif not any(k!=refkey for k in qualified_keys):
                final_reserve+=sched.estimate_validation(base,valid_rows)['required_seconds']
            base_screen=sched.estimate_screen(base,valid_rows,False)
            available=sched.remaining(end,wall,CLEANUP)
            if available<base_screen['required_seconds']+final_reserve:
                if a.mode!='quick' or available<base_screen['required_seconds']+2:
                    exploration_end='insufficient_validation_reserve'; break
                final_reserve=0.
            # Long sessions periodically qualify a promising new result rather
            # than deferring all mandatory work until the final minutes.
            if (not primary_pending and promising and research.learning_key(promising) not in qualified_keys
                    and progress.physical_executions-last_periodic_final>=8 and a.mode!='quick'):
                prior=[x for x in current if x['phase']=='final' and x['key']==research.learning_key(promising)]
                if not prior or (len(prior)<2 and sched.retryable(prior[-1])):
                    ui.phase('final',detail='Periodic independent candidate qualification')
                    last_periodic_final=progress.physical_executions
                    r=execute_final(runner,research.learning_config(promising),current,manifest,run,
                        'Periodic qualification of a new promising candidate',reserve_seconds=base_screen['required_seconds']+35)
                    if r:
                        if r['status']=='ok': history.extend(history_rows([r]))
                        checkpoint('periodic_final')
                        ui.phase('exploration',detail='Continuing bounded candidate search')
                        continue
                    ui.phase('exploration',detail='Periodic qualification deferred by remaining budget')
            ss=snapshot(); ui.emit('telemetry',sample=ss); ui.stage('Selecting an admissible candidate')
            checks=[0,0]; display=ui.enabled()
            # Bound a proposal round without pretending that the global domain
            # is exhausted. No physical load is allowed after selection budget.
            selection_deadline=min(end-CLEANUP-2,time.monotonic()+20.)
            def valid(c):
                if key(c) in unsafe_keys: reason='prior_unsafe_veto'
                elif key(c) in budget_blocked: reason='previous_projected_cost_exceeds_remaining_budget'
                else: reason=runner.valid(c,ss)[1]
                if not reason:
                    # Cheap static screening admission is followed by a
                    # candidate-specific measured cost check before launch.
                    reason=None
                if display:
                    checks[0]+=1; checks[1]+=bool(reason)
                    if checks[0]%32==0: ui.emit('selection_work',evaluated=checks[0],rejected=checks[1])
                return reason is None,reason
            c,category=search.choose(history,excluded,valid,ref,feasible=feasible_design,deadline=selection_deadline,
                                     plateau=progress.plateau(),strategy_override=progress.protected_retry())
            diag=dict(search.last_diagnostics)
            progress.record_selection(category,diag,c is not None)
            if display: ui.emit('selection_work',evaluated=checks[0],rejected=checks[1])
            if c is None:
                progress.progress(category,False)
                if time.monotonic()-last_checkpoint>=30: checkpoint('bounded_selection_no_candidate')
                continue
            phase='verify' if category=='verify' else 'screen'; ck=key(c)
            protected_fidelity=category in ('random','novelty') and a.mode in ('extended','long','custom','resume')
            workload=sched.estimate_screen(c,valid_rows,phase=='verify' or (category=='novelty' and not protected_fidelity))
            per=workload['required_seconds']
            available=sched.remaining(end,wall,CLEANUP)
            if available<final_reserve+per+2:
                progress.by_strategy[category]['budget_rejected']+=1
                budget_blocked.add(ck)
                progress.progress(category,False,'budget_rejected')
                if time.monotonic()-last_checkpoint>=30: checkpoint('candidate_cost_exceeds_remaining_budget')
                continue
            # The runner independently repeats live admission and watchdog
            # checks; selecting a proposal does not count as physical execution.
            fidelity_plan=None
            if protected_fidelity:
                fidelity_plan=fidelity.plan(c,valid_rows,a.context,available-final_reserve-per-2)
                per+=fidelity_plan['required_seconds']
            # Selection and planning themselves consume authorized time.
            if sched.remaining(end,wall,CLEANUP)<final_reserve+per+2:
                progress.by_strategy[category]['budget_rejected']+=1
                budget_blocked.add(ck); progress.progress(category,False,'budget_rejected')
                if time.monotonic()-last_checkpoint>=30: checkpoint('candidate_cost_exceeds_remaining_budget')
                continue
            x=runner.execute(c,phase,category,per,ref_metrics=ref,strategy=search.last_strategy,fidelity_plan=fidelity_plan)
            if x and x['status']!='skipped':
                if phase=='verify': verified.add(ck)
                else: seen.add(ck)
            if not x: exploration_end='launch_budget_or_stop'; break
            current.append(x); progress.record_launch(category,x)
            useful=campaigns.valid_screen_observation(x)
            progress.progress(category,useful,'execution_not_useful')
            if useful:
                history.extend(history_rows([x])); progress.observe(history); budget_blocked.clear()
            if (progress.physical_executions-last_drift>=6 and not runner.stop_all
                    and sched.remaining(end,wall,CLEANUP)>final_reserve+base_screen['required_seconds']+2):
                last_drift=progress.physical_executions
                drift=runner.execute(base,'reference','drift_check',base_screen['required_seconds'])
                if drift:
                    current.append(drift)
                    if drift['status']=='ok':
                        m=drift['data']['metrics']; diff=max(abs(m['gen']/ref['gen']-1),abs(m['prefill']/ref['prefill']-1)); manifest.setdefault('drift',[]).append({'id':drift['id'],'max_relative_difference':diff})
                        if diff>.15: note('Reference drift >15%; screening comparison is provisional; independent final comparison required.')
            if time.monotonic()-last_checkpoint>=30 or progress.physical_executions-last_checkpoint_execution>=5:
                checkpoint('periodic')
        checkpoint('exploration_end')
        if runner.stop_all: exploration_end='safety_termination'
        elif INTERRUPTED: exploration_end='user_interruption'
        manifest['exploration_end_reason']=exploration_end
        ui.phase('exploration','stopped' if runner.stop_all else 'complete','Exploration ended: '+exploration_end)
        if not runner.stop_all and not INTERRUPTED:
            ui.phase('final',detail='Selecting independent final-verification candidates')
            # Current-session plus identical historical observations, but new final tests required.
            runner.refresh_gpu()
            sortedhist=sorted([x for x in history if x['key'] not in reference_keys and x['key'] not in unsafe_keys
                               and (not x['config']['gpu_layers'] or runner.gpu is not None)],
                              key=lambda x:score(x['metrics'],ref),reverse=True)
            candidates2=[]; observed=set()
            for fn in (lambda x:score(x['metrics'],ref),lambda x:x['metrics']['gen'],lambda x:x['metrics']['prefill']):
                if sortedhist:
                    x=max(sortedhist,key=fn)
                    if x['key'] not in observed: candidates2.append(x['config']); observed.add(x['key'])
            long_hist=[x for x in sortedhist if any(fidelity.valid_request(r,2048) for r in x.get('long',[]))]
            if long_hist:
                x=max(long_hist,key=lambda h: max((r['gen']*r['prefill'])**.5 for r in h['long'] if fidelity.valid_request(r,2048)))
                if x['key'] not in observed: candidates2.insert(0,x['config']); observed.add(x['key'])
            if sortedhist:
                # Also promote one short-screen loser when budget permits.
                x=min(sortedhist,key=lambda x:score(x['metrics'],ref))
                if x['key'] not in observed: candidates2.append(x['config'])
            proposed=[replay] if replay else candidates2
            # Reserve the primary reference, a candidate and the remaining references
            # before promoting additional finalists. Deduplicate canonical configs.
            finalist=[]; final_keys=set()
            for cfg in [base]+proposed[:1]+measured_references[1:]+proposed[1:]:
                if key(cfg) not in final_keys: finalist.append(cfg); final_keys.add(key(cfg))
            # Primary validation, if already qualified, is not repeated just to
            # consume time. New retries preserve the original incomplete rows.
            for c in finalist:
                if runner.stop_all or INTERRUPTED: break
                ck=key(c)
                prior=[x for x in current if x['phase']=='final' and x['key']==ck]
                if any(x['status']=='ok' and final_validation_pass(x,x) for x in prior): continue
                if prior and (len(prior)>=2 or not sched.retryable(prior[-1])): continue
                if ck in unsafe_keys and ck!=refkey:
                    record_schedule(manifest,run,{'purpose':'final','config':c,'status':'not_run','reason':'Prior unsafe veto','remaining_seconds':sched.remaining(end,wall,CLEANUP)})
                    continue
                purpose='Primary reference validation' if ck==refkey else 'Promoted candidate: independent complete validation'
                r=execute_final(runner,c,current,manifest,run,purpose)
                if r and not runner.stop_all and sched.retryable(r) and len(prior)==0:
                    execute_final(runner,c,current,manifest,run,'Retry incomplete candidate; all original records retained')
            final_rows=[x for x in current if x['phase']=='final']
            qualified=final_diagnostics(final_rows,refkey)
            qualified_count=sum(x['qualified'] for x in qualified)
            ui.phase('final','stopped' if runner.stop_all else 'complete' if qualified_count>=2 else 'partial',
                     f'{qualified_count} qualified executions of {len(final_rows)} final attempts; incomplete records retained')
        checkpoint('final_phase_end')
        manifest['optimizer']=search.model.metadata(); manifest['search_space_final']=dict(searchspace); manifest['legacy_hypotheses']=imported; manifest['tested_parameter_pairs']=len(search.interactions); manifest['policy']='35/20/20/15/10 protected proposal-round mix; feasible independent design fallback; actual executions and coverage reported separately'; status='safety_stop' if runner.stop_all else 'completed'; reason='Veiligheidsbewaking beëindigde de sessie' if runner.stop_all else None
        return 2 if runner.stop_all else 0
    except KeyboardInterrupt: status='interrupted'; manifest['exploration_end_reason']='user_interruption'; reason='Ctrl+C: eigen service wordt door watchdog beëindigd.'; ui.emit('failure',status='interrupted',reason=reason); return 130
    except Exception as e: status='blocked'; manifest.setdefault('exploration_end_reason','blocked_before_or_during_research'); reason=str(e); ui.emit('failure',status='failed',reason=reason); note('STOP: '+reason); manifest['exception_type']=type(e).__name__; return 2
    finally:
        try:
            ui.phase('report',detail='Writing final manifest and research reports')
            if dash: manifest['presentation']['mode_at_report']=dash.mode
            manifest['status']=status; manifest['reason']=reason; atomic(run/'manifest.json',manifest)
            if db_run: db.end_run(rid,status)
            selected=log_report(run,db if db_run else None,rid,manifest,status,reason,started,refkey)
            if db: db.close()
            ui.phase('report','complete','Research outputs written')
            ui.emit('session_end',status=status,reason=reason)
            note(f'Rapport: {run / "report.md"}'); note(f'Selectie: {run / "selection.json"}')
        except BaseException:
            ui.emit('failure',status='failed',reason='Report generation interrupted or failed'); raise
        finally:
            lock.close()
            ui.stop(dash)
            if dash:
                try: atomic(run/'dashboard-summary.json',{'mode':dash.mode,'frames':dash.frames,'renderer_cpu_seconds':dash.render_cpu_seconds,'presentation_errors':dash.presentation_errors,'render_failure':dash.render_failure,'renderer_joined':not dash.thread.is_alive() if dash.thread else True})
                except (OSError,ValueError): pass

if __name__=='__main__':
    signal.signal(signal.SIGINT,handle); signal.signal(signal.SIGTERM,handle)
    try: sys.exit(main())
    except (ValueError,OSError) as e: note('STOP: '+str(e)); sys.exit(2)
