"""Executed inside our own transient systemd service. Never runs without verified limits."""
import os, sys, json, pathlib
P=pathlib.Path

def verify(cfg):
    row=next((x for x in P('/proc/self/cgroup').read_text().splitlines() if x.startswith('0::')),None)
    if row is None: raise RuntimeError('cgroup v2 vereist')
    cg=P('/sys/fs/cgroup')/row.split('::',1)[1].lstrip('/')
    if cfg['unit'] not in cg.parts: raise RuntimeError('Onjuiste eigen cgroup')
    mem=(cg/'memory.max').read_text().strip(); swap=(cg/'memory.swap.max').read_text().strip()
    quota,period=(cg/'cpu.max').read_text().split()
    if mem=='max' or not 0<int(mem)<=cfg['memory_max'] or swap!='0' or quota=='max' or float(quota)/float(period)>cfg['cpu_quota']/100+.01: raise RuntimeError('Cgroup-limieten niet aantoonbaar actief')
    os.sched_setaffinity(0,set(cfg['cpus']))
    if set(os.sched_getaffinity(0))!=set(cfg['cpus']): raise RuntimeError('CPU-affiniteit onjuist')
    P(cfg['cgroup_file']).write_text(str(cg))
    return cg

def main():
    cfg=json.loads(P(sys.argv[1]).read_text()); verify(cfg)
    # Remove inherited LLAMA_ARG_*, backend overrides and proxy variables.
    env={'HOME':os.path.expanduser('~'),'PATH':'/usr/local/bin:/usr/bin:/bin','LANG':'C','LC_ALL':'C','PYTHONUNBUFFERED':'1'}
    if 'XDG_RUNTIME_DIR' in os.environ: env['XDG_RUNTIME_DIR']=os.environ['XDG_RUNTIME_DIR']
    os.execve(cfg['command'][0],cfg['command'],env)
if __name__=='__main__':
    try: main()
    except Exception as e: print('ISOLATION BLOCK:',e,file=sys.stderr,flush=True); sys.exit(125)
