"""Read-only Linux discovery and conservative safety policy (bytes, Celsius)."""
import os, re, time, shutil, pathlib
from dataclasses import dataclass
P=pathlib.Path
G=1024**3
M=1024**2

def read(p, default=None):
    try: return P(p).read_text().strip()
    except (OSError, ValueError): return default

def num(p):
    try: return int(read(p))
    except (TypeError, ValueError): return None

def kvfile(path, scale=1):
    out={}
    for line in (read(path,'') or '').splitlines():
        a=line.replace(':',' ').split()
        if len(a)>1 and a[1].isdigit(): out[a[0]]=int(a[1])*scale
    return out

def cpulist(s):
    out=set()
    for x in s.split(','):
        a=x.split('-'); out.update(range(int(a[0]),int(a[-1])+1))
    return out

def topology():
    allowed=sorted(os.sched_getaffinity(0)); cores={}; caches={}
    for c in allowed:
        base=P(f'/sys/devices/system/cpu/cpu{c}')
        pkg=read(base/'topology/physical_package_id','0')
        core=read(base/'topology/core_id',str(c)); die=read(base/'topology/die_id','0')
        cores.setdefault((pkg,die,core),[]).append(c)
        for p in (base/'cache').glob('index*'):
            if read(p/'level')=='3':
                k=read(p/'shared_cpu_list',str(c)); sz=read(p/'size','?')
                caches[k]={'cpus':sorted(cpulist(k)&set(allowed)), 'size':sz}
    # Leave an entire physical core for desktop and supervisor, preferably two.
    groups=list(cores.values()); keep=max(1,min(2,len(groups)//4))
    if len(groups)<3: raise RuntimeError('Minder dan 3 toegankelijke fysieke cores; veilige CPU-reserve ontbreekt.')
    # One reserve per cache group when possible, keeping the large-cache CCD usable.
    reserve=[]
    for cache in sorted(caches.values(),key=lambda z:len(z['cpus']),reverse=True):
        g=next((x for x in reversed(groups) if set(x)<=set(cache['cpus']) and x not in reserve),None)
        if g is not None and len(reserve)<keep: reserve.append(g)
    for g in reversed(groups):
        if len(reserve)>=keep: break
        if g not in reserve: reserve.append(g)
    usable=[g for g in groups if g not in reserve]; cpus=sorted(c for g in usable for c in g)
    physical=sorted(g[0] for g in usable); aff={'all':cpus,'physical':physical}
    for i,cache in enumerate(sorted(caches.values(),key=lambda x:x['cpus'])):
        a=sorted(set(cache['cpus'])&set(cpus)); b=sorted(set(a)&set(physical))
        if len(a)>=2: aff[f'l3_{i}']=a
        if len(b)>=2: aff[f'l3_{i}_physical']=b
    return {'allowed':allowed,'cores':groups,'reserved':sorted(c for g in reserve for c in g),'affinity':aff,'l3':list(caches.values()),'cpuinfo':(read('/proc/cpuinfo','') or '').split('\n\n')[0]}

def gpus():
    out=[]
    for card in sorted(P('/sys/class/drm').glob('card[0-9]*')):
        if not re.fullmatch(r'card\d+',card.name): continue
        d=card/'device'; vendor=read(d/'vendor'); driver=None
        try: driver=(d/'driver').resolve(strict=True).name
        except OSError: pass
        if not vendor: continue
        connectors=[x.name for x in P('/sys/class/drm').glob(card.name+'-*') if read(x/'status')=='connected']
        out.append({'card':card.name,'path':str(d.resolve()),'pci':d.resolve().name,'vendor':vendor,'device':read(d/'device'),'driver':driver,'vram_total':num(d/'mem_info_vram_total'),'vram_used':num(d/'mem_info_vram_used'),'gtt_total':num(d/'mem_info_gtt_total'),'gtt_used':num(d/'mem_info_gtt_used'),'busy':num(d/'gpu_busy_percent'),'connectors':connectors,'link_width':read(d/'current_link_width'),'link_speed':read(d/'current_link_speed')})
    return out

def temps():
    out={}
    for h in P('/sys/class/hwmon').glob('hwmon*'):
        name=read(h/'name','unknown'); dev=(h/'device').resolve()
        for t in h.glob('temp[0-9]*_input'):
            v=num(t)
            if v is None or v<0 or v>160000: continue
            label=read(h/(t.name.replace('_input','_label')),t.stem)
            out[f'{name}|{dev}|{label}']=v/1000
    return out

def pressure(kind):
    result={}
    for line in (read('/proc/pressure/'+kind,'') or '').splitlines():
        m=re.search(r'avg10=([\d.]+)',line)
        if m: result[line.split()[0]]=float(m[1])
    return result

def snapshot():
    mem=kvfile('/proc/meminfo',1024); vm=kvfile('/proc/vmstat')
    return {'ts':time.time(),'mem_total':mem.get('MemTotal'), 'mem_available':mem.get('MemAvailable'), 'swap_used':mem.get('SwapTotal',0)-mem.get('SwapFree',0), 'swap_in':vm.get('pswpin',0)*os.sysconf('SC_PAGE_SIZE'),'swap_out':vm.get('pswpout',0)*os.sysconf('SC_PAGE_SIZE'),'major_faults':vm.get('pgmajfault',0),'memory_psi':pressure('memory'),'io_psi':pressure('io'),'temps':temps(),'gpus':gpus(),'load':os.getloadavg()[0]}

def reserve(s): return max(8*G,int((s['mem_total'] or 0)*.15))

def cpu_temps(s):
    return [v for k,v in s['temps'].items() if k.split('|')[0] in ('k10temp','coretemp','zenpower','cpu_thermal','acpitz','x86_pkg_temp')]

def gpu_sensor(s,gpu):
    return [v for k,v in s['temps'].items() if k.startswith('amdgpu|') and gpu['pci'] in k.split('|')[1]]

CONFLICT_NOTICE = (
    'Bestaande inference/benchmark/download actief. Er wordt niets gestopt of gestart. '
    'Wacht tot de taak klaar is en probeer het opnieuw.'
)

def active_processes():
    """Keep only transient PIDs for the guard's cgroup membership check."""
    out=[]
    for p in P('/proc').glob('[0-9]*'):
        try:
            cmd=(p/'cmdline').read_bytes().decode(errors='replace').split('\0'); cmd=[x for x in cmd if x]
            if not cmd: continue
            names=[P(x).name for x in cmd[:3]]
            exe=names[0]
            if exe in ('llama-server','llama-bench','llama-cli','ollama','aria2c','huggingface-cli','hf','vllm','sglang') or any(n in ('baryon_ai_benchmark.py','llama-server','llama-bench','ollama','hf_transfer') for n in names[1:]) or any(P(x).name=='baryon_ai_benchmark.py' for x in cmd[:12]) or ('download' in cmd and any('huggingface' in x for x in cmd[:5])) or (exe in ('wget','curl') and any('huggingface.co' in x or '.gguf' in x.lower() for x in cmd)):
                out.append({'pid':int(p.name)})
        except (OSError,ValueError):
            comm=read(p/'comm','')
            if comm in ('llama-server','llama-bench','ollama','aria2c','vllm','sglang'): out.append({'pid':int(p.name)})
    return out

def safety(s,base=None,gpu_pci=None,pre=False):
    if not s.get('mem_total') or s.get('mem_available') is None: return 'RAM-telemetrie ontbreekt'
    if s['mem_available']<reserve(s): return 'RAM-reserve onderschreden'
    ct=cpu_temps(s)
    if not ct: return 'CPU-temperatuursensor ontbreekt'
    if max(ct)> (75 if pre else 85): return 'CPU-temperatuur te hoog'
    for k,v in s['temps'].items():
        if k.startswith('nvme|') and v>70: return 'NVMe-temperatuur te hoog'
        if k.startswith('amdgpu|') and v>95: return 'GPU-hotspot/sensor te hoog'
    if not s.get('memory_psi'): return 'Linux geheugen-PSI telemetrie ontbreekt'
    if s['memory_psi'].get('full',0)>0.5 or s['memory_psi'].get('some',0)>5: return 'Geheugendruk (PSI) te hoog'
    if s['io_psi'].get('full',0)>15: return 'I/O-stagnatie (PSI)'
    if base and (s['swap_in']-base['swap_in']+s['swap_out']-base['swap_out'])>64*M: return 'Swapactiviteit >64 MiB'
    if gpu_pci:
        gpu=next((g for g in s['gpus'] if g['pci']==gpu_pci),None)
        if not gpu or any(gpu.get(x) is None for x in ('vram_total','vram_used','gtt_used','gtt_total')): return 'GPU-geheugentelemetrie ontbreekt'
        gt=gpu_sensor(s,gpu)
        if not gt: return 'GPU-temperatuursensor ontbreekt'
        if max(gt)>(75 if pre else 90): return 'GPU-temperatuur te hoog'
        if gpu['vram_total']-gpu['vram_used']<max(1*G,int(gpu['vram_total']*.15)): return 'VRAM-reserve onderschreden'
        if base:
            bg=next((x for x in base['gpus'] if x['pci']==gpu_pci),None)
            if not bg or gpu['gtt_used']-bg['gtt_used']>G: return 'GTT-groei >1 GiB'
        if pre and (gpu['busy'] is None or gpu['busy']>10): return 'GPU niet aantoonbaar in rust'
    return None

def preflight(out, topo, gpu_pci=None):
    s=snapshot(); reason=safety(s,gpu_pci=gpu_pci,pre=True)
    if reason: raise RuntimeError(reason)
    if active_processes(): raise RuntimeError(CONFLICT_NOTICE)
    if shutil.disk_usage(out).free<2*G: raise RuntimeError('Minder dan 2 GiB vrije opslag.')
    if s['load']>len(topo['allowed'])*.8: raise RuntimeError('Hoge bestaande systeembelasting.')
    return s


def platform_inventory(binary):
    """Read-only inventory of potentially useful capabilities, not proof of engine support."""
    numa=[]
    for node in sorted(P('/sys/devices/system/node').glob('node[0-9]*')):
        numa.append({'node':node.name,'cpus':read(node/'cpulist'),'meminfo':read(node/'meminfo')})
    disks=[]
    for disk in sorted(P('/sys/block').glob('nvme*n*')):
        disks.append({'name':disk.name,'model':read(disk/'device/model'),'sectors':num(disk/'size'),'rotational':num(disk/'queue/rotational'),'device_path':str((disk/'device').resolve())})
    tools={k:shutil.which(k) for k in ('llama-server','llama-bench','ollama','vllm','sglang','rocminfo','vulkaninfo','nvidia-smi','lscpu','clang','gcc','systemd-run','numactl')}
    for name in ('llama-bench','llama-cli'):
        local=P(binary).parent/name
        if local.is_file(): tools[name]=str(local)
    cmake=P(binary).parent.parent/'CMakeCache.txt'; build={}
    if cmake.is_file():
        try:
            with open(cmake,encoding='utf-8',errors='replace') as f:
                for line in f:
                    if len(build)>500: break
                    if re.match(r'(?:GGML_|LLAMA_|CMAKE_(?:C|CXX)_COMPILER|CMAKE_BUILD_TYPE)',line) and '=' in line:
                        k,v=line.strip().split('=',1); build[k]=v
        except OSError: pass
    return {'kernel':os.uname().release,'os_release':read('/etc/os-release'),'numa':numa,'nvme':disks,'tools':tools,'cmake_file':str(cmake) if cmake.is_file() else None,'cmake_options':build,'cgroup_controllers':read('/sys/fs/cgroup/cgroup.controllers'),'note':'Een aangetroffen tool, driver of apparaat is geen bewijs van functionele inference-ondersteuning.'}
