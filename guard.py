"""Independent experiment supervisor. No arbitrary commands from discovered documentation."""
import os,sys,time,json,signal,subprocess,pathlib,uuid,math
from hardware import snapshot,safety,kvfile,G,active_processes,read
P=pathlib.Path
ROOT=P(__file__).resolve().parent
STOP=False

def atomic(p,obj):
    p=P(p); tmp=p.with_name(p.name+'.tmp'); tmp.write_text(json.dumps(obj,indent=2,default=str)); os.replace(tmp,p)

def identity(pid):
    try: return P(f'/proc/{pid}/stat').read_text().rsplit(')',1)[1].split()[19]
    except (OSError,IndexError): return None

def handler(*_):
    global STOP; STOP=True

def unit_state(unit):
    try:
        p=subprocess.run(['systemctl','--user','show',unit,'--property=ActiveState','--property=LoadState'],capture_output=True,text=True,timeout=3)
        vals=dict(x.split('=',1) for x in p.stdout.splitlines() if '=' in x)
        if vals.get('LoadState')=='not-found': return 'inactive'
        return vals.get('ActiveState','unknown')
    except (OSError,subprocess.TimeoutExpired): return 'unknown'

def stop_unit(unit):
    for cmd in (['systemctl','--user','stop',unit],['systemctl','--user','kill','--kill-whom=all','--signal=SIGKILL',unit]):
        try: subprocess.run(cmd,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,timeout=5)
        except (OSError,subprocess.TimeoutExpired): pass
        if unit_state(unit) in ('inactive','failed'): return True
    return unit_state(unit) in ('inactive','failed')

def systemd_command(cfg,seconds):
    return ['systemd-run','--user','--quiet','--wait','--pipe','--collect','--unit='+cfg['unit'],
        '--property=Type=exec','--property=MemoryMax='+str(cfg['memory_max']), '--property=MemorySwapMax=0',
        '--property=CPUQuota='+str(cfg['cpu_quota'])+'%', '--property=TasksMax=512','--property=Nice=5',
        '--property=RuntimeMaxSec='+str(max(1,math.floor(seconds)))+'s','--property=TimeoutStopSec=3s',
        '--property=KillMode=control-group','--property=OOMPolicy=kill', '--',sys.executable,str(ROOT/'exec_checked.py'),cfg['config_file']]

def group_stop(proc):
    # Only for our own Popen session (systemd-run client or test process).
    if proc.poll() is not None: return
    try: os.killpg(proc.pid,signal.SIGTERM)
    except ProcessLookupError: pass
    try: proc.wait(timeout=2)
    except subprocess.TimeoutExpired:
        try: os.killpg(proc.pid,signal.SIGKILL)
        except ProcessLookupError: pass
        try: proc.wait(timeout=2)
        except subprocess.TimeoutExpired: pass

def supervise(cfg,launch=None,telemetry=snapshot,check=safety,stopper=stop_unit,poll=.7,clock=time.monotonic,check_processes=True):
    """Testable core; injected dependencies used only by tests, not CLI."""
    global STOP; STOP=False
    status={'state':'starting','reason':None,'peak':{},'cleanup_confirmed':False,'unit':cfg['unit']}
    path=P(cfg['status_file']); atomic(path,status); proc=None; last=None
    def write(state=None,reason=None):
        if state: status['state']=state
        if reason: status['reason']=reason
        status['updated']=time.time(); atomic(path,status)
    def monitor(s):
        peak=status['peak']; peak['min_ram_available']=min(peak.get('min_ram_available',s.get('mem_available') or 0),s.get('mem_available') or 0)
        peak['max_temp_c']=max(peak.get('max_temp_c',0),max(s.get('temps',{}).values(),default=0))
        for g in s.get('gpus',[]):
            if g.get('pci')==cfg.get('gpu_pci'):
                for key in ('vram_used','gtt_used'):
                    peak['max_'+key]=max(peak.get('max_'+key,0),g.get(key) or 0)
        cg=pathlib.Path(cfg['cgroup_file'])
        if cg.exists():
            p=pathlib.Path(cg.read_text().strip()); mem=kvfile(p/'memory.events')
            if mem.get('oom',0) or mem.get('oom_kill',0) or mem.get('max',0): return 'Cgroup memory.max/OOM event'
            try:
                cur=int((p/'memory.current').read_text()); peak['max_cgroup_memory']=max(peak.get('max_cgroup_memory',0),cur)
                # Diagnostic categories overlap (e.g. file_mapped is a subset
                # of file); never sum them or subtract them from memory.current.
                breakdown=kvfile(p/'memory.stat')
                s['owned_cgroup_memory']={'current':cur,**{k:breakdown[k] for k in ('anon','file','file_mapped','shmem','unevictable','kernel','inactive_file','active_file') if k in breakdown}}
                if cur>cfg['memory_max']*.96: return 'Cgroup RAM >96% limiet'
            except (OSError,ValueError):
                if proc and proc.poll() is None and unit_state(cfg['unit']) not in ('inactive','failed'): return 'Cgroup-geheugentelemetrie verloren'
        return None
    try:
        remaining=min(cfg['deadline_mono']-clock(),cfg['deadline_wall']-time.time())
        if remaining<2: raise RuntimeError('Deadline verstreken vóór start')
        base=telemetry(); r=check(base,gpu_pci=cfg.get('gpu_pci'),pre=True)
        if cfg.get('minimum_ram',0)> (base.get('mem_available') or 0): r='Extra RAM-reserve onderschreden vóór start'
        if check_processes and active_processes(): r='Bestaand inference/downloadproces verschenen vóór start'
        if r: write('unsafe',r); return status
        with open(cfg['log_file'],'ab',buffering=0) as log, open(cfg['telemetry_file'],'a',buffering=1) as tel:
            # Preflight and file setup consumed part of the authorization.
            # Clamp the independent systemd fallback to both current endpoints.
            remaining=min(cfg['deadline_mono']-clock(),cfg['deadline_wall']-time.time())
            if remaining<2:
                write('timeout','Independent deadline before service launch'); return status
            if STOP or P(cfg['stop_file']).exists():
                write('stopped','Stopverzoek'); return status
            if identity(cfg['parent_pid'])!=cfg['parent_identity']:
                write('interrupted','Ouderproces verdwenen'); return status
            proc=(launch or (lambda:subprocess.Popen(systemd_command(cfg,remaining),stdout=log,stderr=subprocess.STDOUT,start_new_session=True)))()
            write('running'); next_process_check=0
            while True:
                # A late stop request must never turn a timeout into a valid
                # normal termination. Parent loss is likewise not a success.
                if clock()>=cfg['deadline_mono'] or time.time()>=cfg['deadline_wall']: write('timeout','Onafhankelijke deadline'); break
                if identity(cfg['parent_pid'])!=cfg['parent_identity']: write('interrupted','Ouderproces verdwenen'); break
                if STOP or P(cfg['stop_file']).exists(): write('stopped','Stopverzoek'); break
                if proc.poll() is not None:
                    status['returncode']=proc.returncode
                    write('exited' if proc.returncode==0 else 'error',f'Proces exit {proc.returncode}'); break
                s=telemetry(); last=s; reason=check(s,base=base,gpu_pci=cfg.get('gpu_pci')) or monitor(s)
                if cfg.get('minimum_ram',0)>(s.get('mem_available') or 0): reason='Extra RAM-reserve onderschreden'
                if check_processes and clock()>=next_process_check:
                    next_process_check=clock()+3
                    outsiders=[x for x in active_processes() if cfg['unit'] not in (read(P('/proc')/str(x['pid'])/'cgroup','') or '')]
                    if outsiders: reason='Extern inference/downloadproces gestart tijdens experiment'
                tel.write(json.dumps(s,default=str)+'\n')
                if reason: write('unsafe',reason); break
                write(); time.sleep(poll)
    except Exception as e: write('error',str(e))
    finally:
        if proc is not None:
            # RuntimeMaxSec is the independent fallback even if systemctl itself hangs.
            status['cleanup_confirmed']=bool(stopper(cfg['unit']))
            group_stop(proc)
        else: status['cleanup_confirmed']=True
        write()
    return status

def main():
    signal.signal(signal.SIGTERM,handler); signal.signal(signal.SIGINT,handler)
    cfg=json.loads(P(sys.argv[1]).read_text()); result=supervise(cfg)
    return 0 if result['cleanup_confirmed'] and result['state']!='error' else 2
if __name__=='__main__': sys.exit(main())
