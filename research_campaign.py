"""Versioned, conservative local measurement compatibility; no execution authority."""
import hashlib
import json
import math
import re
import statistics

IDENTITY_VERSION='measurement-identity-v2'
LEGACY_IDENTITY_VERSION='measurement-identity-v1'
GPU_IDENTITY_VERSION='gpu-execution-identity-v1'
VERSIONS={'0.1.7','0.1.8','0.1.9'}
PROTOCOL='native-sse-cold512-gen64-v6-evidence-log4'
CPU_FIELDS={'vendor_id','cpu family','model','model name','stepping','microcode',
            'flags','bugs','cache size','clflush size','address sizes','CPU implementer',
            'CPU architecture','CPU variant','CPU part','CPU revision','Features'}

def digest(value):
    return hashlib.sha256(json.dumps(value,sort_keys=True,separators=(',',':'),
                                    allow_nan=False).encode()).hexdigest()

def is_hash(value):
    return isinstance(value,str) and re.fullmatch(r'[0-9a-f]{64}',value) is not None

def stable_cpu(info):
    """Exclude instantaneous clock, BogoMIPS and other volatile counters."""
    fields={}
    for line in info.splitlines():
        name,sep,value=line.partition(':')
        if sep and name.strip() in CPU_FIELDS:
            name=name.strip(); value=value.strip()
            fields[name]=' '.join(sorted(value.split())) if name in ('flags','bugs','Features') else value
    return fields if ('model name' in fields or 'CPU part' in fields) else None

def _identity(meta,legacy=False):
    """Return no identity if required recorded evidence is missing.

    Known v6 releases use the same cold 512-token, 64-output protocol.
    The digest excludes policy, search domain, reference selection and display.
    It does not certify unchanged firmware, unrecorded libraries or load.
    """
    try:
        version=meta['version']; model=meta['model']['sha256']; binary=meta['server_sha256']
        context=meta['context']; precision=meta['kv_cache']; protocol=meta['protocol']
        hw=meta['hardware']; platform=meta['platform_inventory']; snap=meta['initial_telemetry']
        cpu=stable_cpu(hw['cpuinfo'])
        if (version not in VERSIONS or not is_hash(model) or not is_hash(binary)
            or precision not in ('q8_0','f16') or protocol!=PROTOCOL+'-'+precision
            or type(context) is not int or context<524288 or not cpu
            or not hw['affinity'] or not hw['cores'] or not platform['kernel']
            or not platform['os_release'] or not meta['server_version']
            or type(snap['mem_total']) is not int or snap['mem_total']<=0
            or not isinstance(snap['gpus'],list)):
            return None
        devices=[]
        for g in snap['gpus']:
            if not g['pci'] or not g['vendor'] or not g['device']:
                return None
            fields=('pci','vendor','device','driver','vram_total')
            if legacy: fields+=('link_width','link_speed')
            devices.append({k:g.get(k) for k in fields})
        mapped=None
        if legacy:
            mapped=meta['safe_gpu']
            if mapped is not None:
                if not mapped.get('engine_device') or not mapped.get('pci') or not mapped.get('driver'):
                    return None
                mapped={k:mapped[k] for k in ('pci','engine_device','driver')}
        parts={
            'model':{'sha256':model},
            'engine':{'binary_sha256':binary,'version':meta['server_version'],
                      'build_options':platform.get('cmake_options',{})},
            'hardware':{'cpu':cpu,'affinity':hw['affinity'],'cores':hw['cores'],
                        'l3':hw['l3'],'memory_total_bytes':snap['mem_total'],
                        'gpus':sorted(devices,key=lambda g:g['pci']),**({'mapped_gpu':mapped} if legacy else {})},
            'environment':{'kernel':platform['kernel'],'os_release':platform['os_release']},
            'workload':{'protocol':protocol,'context_capacity':context,
                        'screen_prompt_tokens':512,'generated_tokens':64,'cache':'cold',
                        'kv_precision':precision,'evidence_logging':meta['runtime_evidence_logging']}}
        component_digests={k:digest(v) for k,v in parts.items()}
        schema=LEGACY_IDENTITY_VERSION if legacy else IDENTITY_VERSION
        return {'schema':schema,'signature':digest([schema,component_digests]),
                'components':component_digests}
    except (KeyError,TypeError,AttributeError,ValueError,OverflowError):
        return None

def measurement_identity(meta):
    """Stable common measurement identity; GPU mapping is execution-class evidence."""
    return _identity(meta)

def legacy_measurement_identity(meta):
    # Reconstruct v1 exactly, never rewrite its original stored digest.
    return _identity(meta,legacy=True)

def identity_consistent(meta):
    identity=measurement_identity(meta)
    stored=meta.get('measurement_identity')
    if stored is not None:
        if not isinstance(stored,dict): return None
        expected=legacy_measurement_identity(meta) if stored.get('schema')==LEGACY_IDENTITY_VERSION else identity
        if stored!=expected or expected is None: return None
    return identity

def gpu_execution_identity(gpu):
    """Require a proven PCI/runtime mapping; distinguish device from resource state."""
    if not isinstance(gpu,dict): return None
    keys=('pci','vendor','device','driver','engine_device')
    if any(not isinstance(gpu.get(k),str) or not gpu[k] for k in keys): return None
    if type(gpu.get('vram_total')) is not int or gpu['vram_total']<=0: return None
    return {'schema':GPU_IDENTITY_VERSION,**{k:gpu[k] for k in keys},
            'vram_total':gpu['vram_total'],'device_local_verified':gpu.get('device_local_verified') is True}

def gpu_link(gpu):
    if not isinstance(gpu,dict): return None
    fields={k:gpu.get(k) for k in ('link_width','link_speed')}
    return fields if all(isinstance(v,str) and v for v in fields.values()) else None

def observed_gpu_identity(meta,row=None):
    mapped=meta.get('discovered_gpu',meta.get('safe_gpu'))
    ident=gpu_execution_identity(mapped)
    if ident is None: return None,None
    if row is None: return ident,gpu_link(mapped)
    data=row['data']
    # Old releases stored only the initial mapping, with per-run preflight
    # telemetry. New executions must agree with the recorded mapping as well.
    live=next((g for g in data.get('preflight',{}).get('gpus',[])
               if g.get('pci')==ident['pci']),None)
    if not live or any(live.get(k)!=ident[k] for k in ('pci','vendor','device','driver','vram_total')):
        return None,None
    recorded=data.get('gpu_execution_identity')
    if (recorded is not None or 'discovered_gpu' in meta) and recorded!=ident: return None,None
    return ident,gpu_link(live)

def compatible_execution(old,new,row):
    """Separate common identity from per-configuration device identity."""
    config=row['config']
    n=config.get('gpu_layers')
    if type(n) is not int or n<0: return False,False
    if not n:
        # Validated CPU placement (and, for MTP, acceptance evidence) is
        # required by valid_screen_observation. A transient GPU admission
        # result cannot change CPU-only measurement identity.
        return True,True
    prior,link=observed_gpu_identity(old,row)
    current,current_link=observed_gpu_identity(new)
    if prior is None or prior!=current: return False,False
    # PCIe link width and speed can affect hybrid throughput as well as time.
    # An unrecorded or changed link is not pooled as a comparable measurement.
    comparable=bool(link is not None and link==current_link)
    return comparable,comparable

def campaign_storage_signature(db,cid,manifest):
    """Allow a verified legacy v1 campaign anchor without mutating its identity."""
    campaign=db.campaign(cid)
    if campaign is None: return None
    current=identity_consistent(manifest)
    expected=current['signature'] if current else 'exact:'+manifest['signature']
    stored=campaign['measurement_signature']
    if stored==expected: return stored
    if current is None: return None
    origin=campaign.get('metadata',{}).get('origin_session_id')
    if not origin or db.campaign_for_run(origin)!=cid: return None
    run=db.run(origin)
    if not run or run['metadata'].get('signature')!=run['signature']: return None
    meta=run['metadata']; legacy=legacy_measurement_identity(meta)
    if legacy and legacy['signature']==stored and identity_consistent(meta)==current:
        return stored
    return None

def presentation_profile(meta):
    """Timing is more sensitive to display overhead than native throughput."""
    p=meta.get('presentation')
    if not isinstance(p,dict) or p.get('mode') not in ('off','text','rich'):
        return None
    rev=p.get('revision',1 if meta.get('version') in VERSIONS else None)
    if rev is None:
        return None
    return {'mode':p['mode'],'refresh_seconds':p.get('refresh_seconds'),'revision':rev}

def valid_cold_request(sample,n):
    """Cold request evidence must include the actual token and stream counts."""
    if not isinstance(sample,dict): return False
    def positive(value):
        return type(value) in (float,int) and math.isfinite(value) and value>0
    return (all(type(sample.get(k)) is int and sample[k]==v for k,v in
            {'prompt_tokens':n,'total_prompt_tokens':n,'cached_tokens':0,
             'generated_tokens':64,'stream_token_count':64}.items())
            and is_hash(sample.get('token_ids_sha256'))
            and all(positive(sample.get(k)) for k in ('gen','prefill','ttft','wall')))


def valid_screen_observation(row):
    """Accept only internally consistent, cold v6 token-accounted observations.

    A final's actual short measurements may be learned from; this does not
    qualify that final or its quality result. Original transactions stay intact.
    """
    from adapter import guard_measurement_valid
    from catalog import key
    try:
        if row['status']!='ok' or row['phase'] not in ('reference','screen','verify','final'):
            return False
        config=row['config']; data=row['data']; ev=data['evidence']
        if row['key']!=key(config) or data['config']!=config:
            return False
        if not guard_measurement_valid(data.get('guard')):
            return False
        if not all(ev.get(k) is True for k in
            ('context_verified','gpu_placement_verified','kv_precision_log_evidence','kv_placement_verified')):
            return False
        if ev.get('runtime_mismatches') or (config.get('speculative')=='draft-mtp' and
                                           ev.get('mtp_acceptance_verified') is not True):
            return False
        samples=data['screen']; metrics=data['metrics']
        if not isinstance(samples,list) or not samples:
            return False
        if row['phase'] in ('reference','verify','final') and len(samples)<2:
            return False
        fields=('gen','prefill','ttft','wall')
        def positive(value):
            return type(value) in (float,int) and math.isfinite(value) and value>0
        if not all(valid_cold_request(sample,512) for sample in samples):
            return False
        return all(positive(metrics.get(k)) and math.isclose(metrics[k],
                   statistics.median(s[k] for s in samples),rel_tol=1e-9,abs_tol=1e-12)
                   for k in fields)
    except (KeyError,TypeError,ValueError,OverflowError,AttributeError):
        return False
