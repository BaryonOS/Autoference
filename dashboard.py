"""Local, optional observation layer. Never launches, controls, or polls inference.

Single producer publishes immutable-by-convention snapshots. The renderer is a
daemon thread: no rendering, terminal I/O, log reads, or waits in token callbacks.
The experiment database and the independent watchdog remain authoritative.
"""
import collections
import math
import pathlib
import re
import sys
import threading
import textwrap
import time
import json

G=1024**3
ACTIVE=None
_ORBITAAL=None
INTERVAL=.5
TEXT_INTERVAL=3.
TAIL_LIMIT=128*1024
PHASES=('discovery','hardware','capabilities','metadata','hashing','planning',
        'isolation','reference','exploration','final','report')

def enabled():
    return ACTIVE is not None

def emit(kind,**fields):
    target=ACTIVE
    if target is not None:
        try: target.publish(kind,fields)
        except Exception: target.presentation_errors+=1

def phase(name,status='running',detail=''):
    if ACTIVE is not None: emit('phase',name=name,status=status,detail=detail)

def stage(label):
    if ACTIVE is not None: emit('stage',label=label)

def reason_for(category,strategy=None):
    if category.startswith('reference:'): return 'Named, statically admitted reference; no throughput-based choice.'
    if category=='drift_check': return 'Repeat the primary reference to check measured drift.'
    if category=='final_validation': return 'Promoted by the existing final-verification policy; independent reload and quality checks.'
    return {
        'verify':'Independent reload of an eligible observed configuration.',
        'random':'Protected random draw; first admissible candidate without performance filtering.',
        'novelty':'Protected exploration of distant configurations.',
        'interaction':'Explore parameter interactions; prioritize uncovered pairs per estimated cost.',
        'exploit':'Model-guided utility per estimated experiment cost.',
    }.get(category,'Selected by the existing research policy.')+(' Proposal: '+strategy+'.' if strategy else '')

def clean(value,limit=500):
    # Terminal data is untrusted; no control sequences or Rich markup.
    return ''.join(ch if ch.isprintable() else ' ' for ch in str(value))[:limit]

def number(x):
    return type(x) in (int,float) and math.isfinite(x)

def rates(m):
    if not isinstance(m,dict) or not all(number(m.get(k)) and m[k]>0 for k in ('gen','prefill')): return None
    return {k:m[k] for k in ('gen','prefill','ttft','wall') if number(m.get(k))}

def relative(m,r):
    m,r=rates(m),rates(r)
    if not m or not r: return None
    return {'gen':100*(m['gen']/r['gen']-1),'prefill':100*(m['prefill']/r['prefill']-1),
            'combined':100*(math.sqrt(max(.00001,m['gen']/r['gen'])*max(.00001,m['prefill']/r['prefill']))-1)}

class Dashboard:
    def __init__(self,mode,started,deadline=None,stream=None):
        self.stream=stream if stream is not None else sys.stderr
        self.mode=mode
        self.started=started; self.deadline=deadline
        self.presentation_errors=0
        self.stop=threading.Event()
        self.thread=None
        self.rich=None
        if mode in ('auto','rich'):
            try:
                if self.stream.isatty() and sys.stdout.isatty():
                    from rich.console import Console
                    from rich.live import Live
                    from rich.text import Text
                    from rich.panel import Panel
                    self.rich=(Console,Live,Text,Panel)
            except Exception:
                self.rich=None
        self.mode='rich' if self.rich else 'text'; self.initial_mode=self.mode
        self.state={'phase':'startup','phases':{},'stage':'Starting',
                    'counts':{},'completed':0,'recent':(),'best':{},'reference':None,
                    'validated':{},'final_reference':None,'started':started,'deadline':deadline}
        self.notes=collections.deque(maxlen=256)
        self.note_drops=0
        self.rich_active=False
        self.frames=0; self.render_cpu_seconds=None
        self.render_failure=None
        self.last_rendered=None

    def publish(self,kind,payload):
        # Only the main execution thread writes. A new snapshot is published
        # atomically; the display thread never changes it. No queues to wait on.
        old=self.state; state=dict(old)
        if kind=='phase':
            name=payload['name']; phases=dict(old['phases']); phases[name]=payload['status']
            state['phases']=phases
            if payload['status']=='running':
                state['phase']=name; state['stage']=payload.get('detail') or name
                state.pop('work',None)
            elif payload.get('detail'): state['stage']=payload['detail']
        elif kind=='stage':
            state['stage']=payload['label']; state.pop('work',None)
            if old.get('request',{}).get('state')=='complete': state['last_request']=old['request']
            state.pop('request',None)
        elif kind=='failure':
            phases=dict(old['phases'])
            for k,v in phases.items():
                if v=='running': phases[k]=payload.get('status','failed')
            state['phases']=phases
            state['stage']=payload.get('reason') or 'Stopped'
        elif kind=='experiment':
            state['experiment']=dict(payload)
            state['stage']='Live preflight'; state['experiment_active']=True; state.pop('guard',None); state.pop('guard_final',None)
            state.pop('request',None); state.pop('last_request',None); state.pop('quality',None); state.pop('work',None)
        elif kind=='result':
            counts=dict(old['counts']); status=payload['status']
            if status=='ok' and payload.get('guard_valid') is not True: status='ok_unverified'
            counts[status]=counts.get(status,0)+1
            state['counts']=counts; state['completed']=old['completed']+1
            state['guard_final']=payload.get('guard'); state['last_result']=dict(payload)
            state['stage']='Experiment '+status; state['experiment_active']=False; state.pop('request',None)
            m=rates(payload.get('metrics')) if status=='ok' and payload.get('guard_valid') is True else None
            if m:
                entry={'id':payload['id'],'metrics':m}
                reference=old['reference']
                if payload.get('primary') and reference is None:
                    reference=entry; state['reference']=entry
                best=dict(old['best'])
                for label in ('gen','prefill','combined'):
                    if label=='combined' and not reference: continue
                    def rank(e):
                        mm=e['metrics']
                        return relative(mm,reference['metrics'])['combined'] if label=='combined' else mm[label]
                    if label not in best or rank(entry)>rank(best[label]): best[label]=entry
                state['best']=best
        elif kind=='validated':
            state['validated']=dict(payload.get('winners',{}))
            state['final_reference']=payload.get('reference')
        elif kind=='request':
            # Actual SSE IDs only; no interpretation of content length.
            if old.get('request',{}).get('state')=='complete': state['last_request']=old['request']
            state['request']=dict(payload)
        elif kind=='request_progress':
            if old.get('request'):
                state['request']=dict(old['request'],**payload)
        elif kind=='note':
            # Existing notes remain plain stdout unless the Rich renderer owns
            # the terminal; the bounded display history is not the raw record.
            state['recent']=(old['recent']+(clean(payload['message']),))[-8:]
        elif kind=='event':
            state['recent']=(old['recent']+(clean(payload['message']),))[-8:]
        else:
            state[kind]=dict(payload)
        self.state=state

    def write_note(self,s):
        if not self.rich_active: return False
        if len(self.notes)>=self.notes.maxlen: return False
        self.notes.append(str(s))
        return True

    def start(self):
        self.thread=threading.Thread(target=self._render,name='autoference-dashboard',daemon=True)
        self.thread.start()

    def close(self):
        self.stop.set()
        if self.thread is not None:
            # Never delay watchdog cleanup or report generation for rendering.
            self.thread.join(timeout=1.)
        self.rich_active=False

    def _render(self):
        begin=time.thread_time()
        try:
            if self.rich:
                try:
                    self._render_rich()
                    return
                except Exception as exc:
                    self.render_failure=clean(exc)
                    self.rich_active=False
                    self.mode='text'
            self._render_text()
        except Exception as exc:
            self.render_failure=clean(exc)
        finally:
            self.rich_active=False
            self.render_cpu_seconds=time.thread_time()-begin

    def _render_rich(self):
        Console,Live,Text,Panel=self.rich
        console=Console(file=self.stream,markup=False,highlight=False)
        with Live(console=console,auto_refresh=False,redirect_stdout=False,redirect_stderr=False,
                  transient=False,vertical_overflow='crop') as live:
            self.rich_active=True
            while True:
                # The only renderer performs I/O. It observes bounded file
                # tails, never requests /slots, /metrics, or inference.
                while self.notes:
                    try: message=self.notes.popleft()
                    except IndexError: break
                    console.print(Text(clean(message,4000)))
                lines=render_lines(self.state,observe(self.state),time.monotonic(),
                                   time.time(),width=console.size.width)
                lines=fit_lines(lines,console.size.width,console.size.height,time.monotonic())
                live.update(Panel(Text('\n'.join(lines)),title='Autoference | live research',border_style='cyan'),refresh=True)
                self.frames+=1
                if self.stop.wait(INTERVAL): break
            while self.notes:
                try: console.print(Text(clean(self.notes.popleft(),4000)))
                except IndexError: break
            lines=render_lines(self.state,observe(self.state),time.monotonic(),time.time(),width=console.size.width)
            lines=fit_lines(lines,console.size.width,console.size.height,time.monotonic())
            live.update(Panel(Text('\n'.join(lines)),title='Autoference | session summary',border_style='cyan'),refresh=True)
            self.frames+=1

    def _render_text(self):
        while True:
            state=self.state
            lines=render_lines(state,observe(state),time.monotonic(),time.time(),compact=True)
            self.stream.write('[Autoference dashboard]\n'+'\n'.join(lines)+'\n'); self.stream.flush()
            self.frames+=1
            if self.stop.wait(TEXT_INTERVAL): break
        lines=render_lines(self.state,observe(self.state),time.monotonic(),time.time(),compact=True)
        self.stream.write('[Autoference dashboard: final]\n'+'\n'.join(lines)+'\n'); self.stream.flush()
        self.frames+=1

def configure_orbitaal(path,session,metadata):
    """Explicit, child-local opt-in. The normal CLI never configures this transport."""
    global _ORBITAAL
    if ACTIVE is not None or _ORBITAAL is not None:
        raise RuntimeError('Presentation transport already configured')
    _ORBITAAL=(path,session,dict(metadata))


def start(mode,started,deadline=None,stream=None):
    global ACTIVE
    if mode=='off': return None
    try:
        if _ORBITAAL is not None:
            from orbitaal_tui.transport import SnapshotDashboard
            d=SnapshotDashboard(started,deadline,*_ORBITAAL,stream=stream)
        else:
            d=Dashboard(mode,started,deadline,stream)
        ACTIVE=d; d.start(); return d
    except Exception:
        ACTIVE=None
        return None

def stop(d):
    global ACTIVE
    if d is not None:
        if ACTIVE is d: ACTIVE=None
        d.close()

def note(message):
    emit('note',message=message)
    target=ACTIVE
    if target is not None and target.write_note(message): return
    print(message,flush=True)

def offset(path):
    if not enabled(): return None
    try: return pathlib.Path(path).stat().st_size
    except (OSError,ValueError,TypeError): return None

def tail(path,offset=None):
    if not path: return ''
    try:
        with open(path,'rb') as f:
            size=f.seek(0,2); start_at=max(0,size-TAIL_LIMIT,offset or 0)
            if start_at>size: return ''
            f.seek(start_at); data=f.read(TAIL_LIMIT)
        if start_at and start_at!=(offset or 0):
            data=data.split(b'\n',1)[-1] if b'\n' in data else b''
        if data and not data.endswith(b'\n'): data=data.rsplit(b'\n',1)[0] if b'\n' in data else b''
        return data.decode('utf-8',errors='replace')
    except (OSError,ValueError,TypeError): return ''

def read_json(path):
    if not path: return None
    try:
        with open(path,'rb') as f: raw=f.read(TAIL_LIMIT+1)
        if len(raw)>TAIL_LIMIT: return None
        obj=json.loads(raw)
        return obj if isinstance(obj,dict) else None
    except (OSError,ValueError,TypeError): return None

def last_jsonl(path):
    for line in reversed(tail(path).splitlines()):
        try:
            obj=json.loads(line)
            if isinstance(obj,dict): return obj
        except ValueError: pass
    return None

# Reviewed llama.cpp aace1f594: new prompt has slot/task identity and the
# reported prompt-processing count is stats.n_prompt_processed, printed
# before the next batch; never use the rounded 'progress' percentage.
NEW=re.compile(r'\bid\s+(\d+)\s*\|\s*task\s+(\d+)\s*\|\s*new prompt,.*?\btask\.n_tokens\s*=\s*(\d+)')
PREFILL=re.compile(r'\bid\s+(\d+)\s*\|\s*task\s+(\d+)\s*\|\s*prompt processing,\s*n_tokens\s*=\s*(\d+),\s*progress\s*=\s*[\d.]+,\s*t\s*=\s*[\d.]+\s*s\s*/\s*([\d.]+)\s*tokens per second')

def prefill_from_log(text,requested):
    # Require exactly one matching start after the request's file boundary,
    # and the same slot/task. Missing/truncated/ambiguous evidence -> unknown.
    starts=list(NEW.finditer(text))
    if len(starts)!=1 or int(starts[0][3])!=requested: return None
    start=starts[0]; latest=None
    for m in PREFILL.finditer(text,start.end()):
        if m[1]!=start[1] or m[2]!=start[2]: continue
        count=int(m[3]); speed=float(m[4])
        if 0<=count<=requested and number(speed) and speed>=0:
            latest={'processed':count,'prefill_tps':speed}
    return latest

def observe(state):
    guard=state.get('guard') or {}; req=state.get('request') or {}
    samples=[x for x in (last_jsonl(guard.get('telemetry_file')),(state.get('telemetry') or {}).get('sample')) if isinstance(x,dict)]
    telemetry=max(samples,key=lambda x:x['ts'] if number(x.get('ts')) else -1) if samples else None
    status=read_json(guard.get('status_file'))
    if state.get('guard_final'): status=state['guard_final']
    log=tail(guard.get('log_file'))
    warnings=[clean(x,240) for x in log.splitlines() if re.search(r'(?:^|\s)[WE]\s|warning:|error:',x,re.I)][-3:]
    progress=None
    if (req.get('state')=='prefill' and req.get('log_offset') is not None and req.get('reviewed_log') is True):
        progress=prefill_from_log(tail(guard.get('log_file'),req['log_offset']),req['prompt_total'])
    return {'telemetry':telemetry,'watchdog':status,'warnings':warnings,'prefill':progress,
            'cgroup_path_observed':bool(guard.get('cgroup_file') and pathlib.Path(guard['cgroup_file']).is_file()),
            'last_log':clean(log.splitlines()[-1],180) if log.splitlines() else None}

def fmt(value,unit='',digits=2):
    return f'{value:.{digits}f}{unit}' if number(value) else 'not observed'

def gib(value):
    return fmt(value/G,' GiB') if number(value) else 'not observed'

def clock(seconds):
    if not number(seconds): return 'n/a'
    n=max(0,int(seconds)); return f'{n//3600:02d}:{n//60%60:02d}:{n%60:02d}'

def bar(value,total,width=20):
    if not number(value) or not number(total) or total<=0 or not 0<=value<=total: return 'indeterminate'
    filled=int(width*value/total)
    return '['+'='*filled+'-'*(width-filled)+']'

def format_result(entry,reference=None):
    if not entry or not rates(entry.get('metrics')): return 'not available'
    m=entry['metrics']; text=f"#{entry['id']}  gen {fmt(m['gen'],' t/s')} | prefill {fmt(m['prefill'],' t/s')}"
    delta=relative(m,reference.get('metrics')) if reference else None
    if delta: text+=f" | vs reference gen {delta['gen']:+.1f}% / prefill {delta['prefill']:+.1f}% / combined {delta['combined']:+.1f}%"
    return text

def render_lines(state,observed,now,wall_now,width=100,compact=False):
    """Pure rendering. Missing values are explicit; no inference/ETA synthesis."""
    start=state['started']; end=state.get('deadline'); elapsed=max(0,now-start)
    lines=[]
    if number(end) and end>start:
        total=end-start; used=min(elapsed,total)
        lines.append(f'Elapsed {clock(elapsed)} | budget left {clock(end-now)} {bar(used,total,12 if width<70 else 24)}')
    elif number(end): lines.append(f'Elapsed {clock(elapsed)} | execution budget exhausted')
    else: lines.append(f'Elapsed {clock(elapsed)} | inspection; no inference budget')
    lines.append(f"Phase: {state.get('phase','startup')} | {clean(state.get('stage',''))}")
    lines.append('Phases: '+' | '.join(k+': '+state['phases'].get(k,'pending') for k in PHASES))
    model=state.get('model')
    if model: lines.append(f"Model: {clean(model.get('name',''))} | {model.get('arch','?')} | {gib(model.get('bytes'))} | context capacity {model.get('context','?')} / {model.get('kv','?')}")
    work=state.get('work')
    if work:
        done,total=work.get('done'),work.get('total'); label=work.get('label','')
        unit=work.get('unit',''); value=gib(done)+' / '+gib(total) if unit=='bytes' else f'{done if done is not None else "?"} / {total if total is not None else "unknown"} {unit}'
        lines.append(f'{label}: {value} {bar(done,total,12)}')
    plan=state.get('plan')
    if plan: lines.append(f"Static candidates: evaluated {plan.get('evaluated',0)} | admitted {plan.get('admitted',0)} | rejected {plan.get('rejected',0)} ({plan.get('status','running')}; bounded design)")
    e=state.get('experiment')
    if e:
        label='Experiment' if state.get('experiment_active') else 'Last experiment'
        lines.append(f"{label} #{e['id']} | {e['phase']} / {e['category']} | {e.get('strategy') or e['category']}")
        lines.append('Selection: '+clean(e.get('reason','')))
        lines.append('Config: '+', '.join(f'{k}={v}' for k,v in sorted(e.get('config',{}).items())))
    checks=state.get('reference_checks')
    if checks: lines.append(f"Reference admission checks: {checks['evaluated']} evaluated | {checks['admitted']} admitted | {checks['rejected']} rejected (checks, not unique trials)")
    selection=state.get('selection_work')
    if selection: lines.append(f"Candidate checks in latest selection: {selection.get('evaluated',0)} | rejected {selection.get('rejected',0)}")
    req=state.get('request')
    if req:
        label=req.get('label','request'); total=req['prompt_total']; target=req['generation_target']; generated=req.get('generated',0)
        if req.get('state')=='prefill':
            p=observed.get('prefill')
            if p: lines.append(f"{label}: prefill evaluated {p['processed']}/{total} requested tokens | reported {fmt(p['prefill_tps'],' t/s')} (may exclude cached tokens)")
            else: lines.append(f'{label}: prefill in progress | requested {total} tokens | processed count not yet observed')
        else:
            lines.append(f"{label}: received {generated}/{target} token IDs {bar(generated,target,12)} | stream rate {fmt(req.get('stream_tps'),' t/s')} | first chunk {fmt(req.get('ttft'),' s',3)}")
        if req.get('native'):
            m=req['native']
            lines.append(f"Request complete: native prefill {fmt(m.get('prefill'),' t/s')} ({req.get('evaluated_prompt','?')} evaluated, {req.get('cached_prompt','?')} cached) | gen {fmt(m.get('gen'),' t/s')} | TTFT {fmt(m.get('ttft'),' s',3)}; trial not yet committed")
    if not req and state.get('last_request',{}).get('native'):
        previous=state['last_request']; m=previous['native']
        lines.append(f"Latest request timings (provisional): gen {fmt(m.get('gen'),' t/s')} | prefill {fmt(m.get('prefill'),' t/s')} | TTFT {fmt(m.get('ttft'),' s',3)}")
    q=state.get('quality')
    if q and not state.get('session_end'): lines.append(f"Quality smoke checks: {q.get('done',0)}/7 recorded | pass {q.get('passed',0)} | {clean(q.get('label',''))}")
    qualification=state.get('qualification')
    if qualification and not state.get('session_end'):
        lines.append(f"Final qualification #{qualification['id']}: {qualification['status']} | {qualification.get('counts',{})}")
    summary=state.get('qualification_summary')
    if summary:
        lines.append(f"Final qualification: {summary['qualified']} qualified | {summary['incomplete']} incomplete | {summary['failed']} failed; exploration ended: {summary.get('exploration_end_reason') or 'not reached'}")
    counts=state['counts']
    lines.append(f"Experiments completed {state['completed']} | successful {counts.get('ok',0)} | rejected {counts.get('skipped',0)} | unsafe {counts.get('unsafe',0)} | timeout {counts.get('timeout',0)} | other {sum(v for k,v in counts.items() if k not in ('ok','skipped','unsafe','timeout'))}")
    ref=state.get('reference')
    lines.append('Measured screen reference: '+format_result(ref))
    for k in ('gen','prefill','combined'):
        if k in state['best']: lines.append('Observed best '+k+': '+format_result(state['best'][k],ref))
    if not state['best']: lines.append('Observed best: no successful committed measurements')
    if any(state['validated'].values()):
        for k,v in state['validated'].items():
            if v: lines.append('Final smoke-validated '+k+': '+format_result(v,state.get('final_reference')))
    else: lines.append('Final smoke-validated findings: none established')
    s=observed.get('telemetry')
    if s:
        total=s.get('mem_total'); avail=s.get('mem_available')
        used=total-avail if number(total) and number(avail) else None
        age=max(0,wall_now-s['ts']) if number(s.get('ts')) else None
        lines.append(f"RAM used (total - available) {gib(used)} / {gib(total)} | available {gib(avail)} | sample age {fmt(age,' s',1)}")
        lines.append(f"Swap used {gib(s.get('swap_used'))} | cumulative swap in/out {gib(s.get('swap_in'))} / {gib(s.get('swap_out'))} | memory PSI some/full avg10 {fmt(s.get('memory_psi',{}).get('some'),'%')} / {fmt(s.get('memory_psi',{}).get('full'),'%')}")
        temps=s.get('temps',{})
        cpu=[v for k,v in temps.items() if k.split('|')[0] in ('k10temp','coretemp','zenpower','cpu_thermal','acpitz','x86_pkg_temp') and number(v)]
        lines.append('CPU temperature (max observed): '+fmt(max(cpu) if cpu else None,' C',1))
        for g in s.get('gpus',[]):
            gpu_t=[v for k,v in temps.items() if k.startswith('amdgpu|') and g.get('pci') and g['pci'] in k and number(v)]
            lines.append(f"{g.get('card','GPU')}: VRAM {gib(g.get('vram_used'))}/{gib(g.get('vram_total'))} | GTT {gib(g.get('gtt_used'))}/{gib(g.get('gtt_total'))} | max sensor {fmt(max(gpu_t) if gpu_t else None,' C',1)}")
        cg=s.get('owned_cgroup_memory',{})
        if cg: lines.append(f"Owned cgroup current {gib(cg.get('current'))} | anon {gib(cg.get('anon'))} | file {gib(cg.get('file'))}")
    else: lines.append('Hardware telemetry: not yet observed')
    gs=observed.get('watchdog')
    if gs:
        age=max(0,wall_now-gs['updated']) if number(gs.get('updated')) else None
        freshness='stale/unverified' if gs.get('state')=='running' and (age is None or age>8) else 'reported'
        lines.append(f"Watchdog: {gs.get('state','unknown')} ({freshness}) | heartbeat age {fmt(age,' s',1)} | cleanup {gs.get('cleanup_confirmed','unknown')}")
        if 'supervisor_valid' in gs: lines.append('Terminal supervisor verification: '+str(gs['supervisor_valid']))
        if gs.get('reason'): lines.append('Watchdog reason: '+clean(gs['reason']))
    else: lines.append('Watchdog: no observed status (not a safety verdict)')
    guard=state.get('guard') or {}
    if guard: lines.append(f"Owned cgroup path {'observed' if observed.get('cgroup_path_observed') else 'not yet observed'} | configured memory.max {gib(guard.get('memory_max'))}")
    if observed.get('last_log') and e and state.get('stage')=='Model loading / runtime initialization':
        lines.append('Latest server log: '+observed['last_log'])
    for line in observed.get('warnings',[]): lines.append('Server warning/error: '+line)
    for line in state['recent'][-(2 if compact else 4):]: lines.append('Event: '+line)
    if state.get('session_end'): lines.append('Session: '+str(state['session_end'].get('status'))+' | '+clean(state['session_end'].get('reason') or 'reports generated'))
    return lines


def fit_lines(lines,width,height,now):
    """Keep live safety/phase lines visible, rotate details in small terminals.

    Text fallback always emits every line; this is only a terminal viewport.
    No truncation or paging changes the stored structured state.
    """
    cols=max(1,width-4); rows=max(1,height-2)
    wrapped=[textwrap.wrap(line,width=cols,replace_whitespace=False,drop_whitespace=False) or [''] for line in lines]
    all_lines=[part for group in wrapped for part in group]
    if len(all_lines)<=rows: return all_lines
    # Reserve room for rotating details even on conventional 24-row terminals.
    prefixes=('Phase:','Watchdog:','Owned cgroup path','Elapsed','Session:',
              'Experiment #','Last experiment #','RAM used','Experiments completed',
              'Server warning/error:','Quality smoke checks:','Cold request:',
              'Warm-up request:','Warm-cache request:','Static candidates:',
              'Measured screen reference:','CPU temperature')
    chosen=[]
    for prefix in prefixes:
        idx=next((i for i,line in enumerate(lines) if line.startswith(prefix)),None)
        if idx is not None and idx not in chosen: chosen.append(idx)
    primary=chosen[:max(1,rows-3)]
    result=[]; rest=[]
    for i in primary:
        first=wrapped[i][0]
        if len(wrapped[i])>1: first=first[:max(1,cols-3)]+'...'
        result.append(first)
    for i,parts in enumerate(wrapped):
        if i not in primary or len(parts)>1: rest.extend(parts)
    slots=rows-len(result)-1
    if slots>0 and rest:
        pages=(len(rest)+slots-1)//slots
        page=int(now//3)%pages
        result.append(f'-- details {page+1}/{pages} --'[:cols])
        result.extend(rest[page*slots:(page+1)*slots])
    return result[:rows]
