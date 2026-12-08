"""Local session authorization, compatible learning and bounded-search diagnostics."""
import hashlib
import json
import math
import re
from collections import Counter
from catalog import learning_config,learning_key,key

POLICY='persistent-research-v1'
DEFAULT_MINUTES={'quick':10,'initial':45,'adaptive':45,'extended':240,'long':1440,'resume':45,
                 'guided':45,'plan-only':45}
STRATEGIES=('exploit','interaction','novelty','random','verify')

def parse_duration(value):
    m=re.fullmatch(r'(\d+(?:\.\d+)?)([mhd]?)',value.strip().lower())
    if not m: raise ValueError('Enter a positive duration such as 30m, 4h or 2d.')
    return session_minutes('custom',float(m[1])*{'':1,'m':1,'h':60,'d':1440}[m[2]])

def session_minutes(mode,value=None,cutoff_seconds=None):
    if value is None:
        if mode=='custom':
            if cutoff_seconds is None or cutoff_seconds<=0: raise ValueError('Custom mode requires --minutes or a future --deadline')
            value=cutoff_seconds/60
        else: value=DEFAULT_MINUTES[mode]
    if type(value) not in (int,float) or not math.isfinite(value) or value<=0 or not math.isfinite(value*60):
        raise ValueError('--minutes must be positive and finite')
    return value

def signature(payload):
    return hashlib.sha256(json.dumps(payload,sort_keys=True).encode()).hexdigest()

def resumed_seed(seed,provenance):
    if not provenance: return seed
    return int(hashlib.sha256(json.dumps([seed,provenance],sort_keys=True).encode()).hexdigest()[:8],16)

def resume_rows(db,compatible,manifest,requested=None,*,campaign_id=None,configuration_allowed=None,configuration_projection=None,diagnostics=None,deadline=None):
    """Reuse only eligible evidence in the explicitly authorized local scope.

    A campaign/session resume includes its previously authorized, recorded
    observation IDs, not every experiment in those other source runs.
    """
    from research_campaign import (VERSIONS, identity_consistent, presentation_profile,
        valid_screen_observation,compatible_execution,campaign_storage_signature)
    import time
    if diagnostics is None: diagnostics={}
    diagnostics['schema']='resume-compatibility-v2'
    diagnostics['runs']={}
    def check_time():
        if deadline is not None and time.monotonic()>=deadline:
            raise RuntimeError('Authorized resume preparation budget expired')
    if requested and campaign_id:
        raise ValueError('Specify a run or campaign, not both')
    current_identity=identity_consistent(manifest)
    if manifest.get('measurement_identity') is not None and current_identity is None:
        raise RuntimeError('Current measurement identity is inconsistent')
    if campaign_id:
        if campaign_storage_signature(db,campaign_id,manifest) is None:
            raise RuntimeError('Requested campaign is missing or measurement-incompatible')

    def assess(run):
        check_time()
        if not run: return None
        sig=run['signature']; meta=run['metadata']
        report=diagnostics['runs'].setdefault(run['id'],{})
        def reject(reason):
            report['run_rejection']=reason
            return None
        if run['status']=='running' or meta.get('signature')!=sig or meta.get('version') not in VERSIONS:
            return reject('source status, signature or reviewed version incompatible')
        differences=[k for k in ('protocol','context','kv_cache','server_sha256') if meta.get(k)!=manifest.get(k)]
        if differences: return reject('different '+', '.join(differences))
        if not meta.get('server_sha256') or not meta.get('model',{}).get('sha256') or meta['model']['sha256']!=manifest.get('model',{}).get('sha256'):
            return reject('missing or different model/runtime content identity')
        old_identity=identity_consistent(meta)
        if meta.get('measurement_identity') is not None and old_identity is None:
            return reject('stored measurement identity inconsistent')
        exact=sig in compatible and (not compatible[sig] or meta.get('version')==compatible[sig])
        comparable=bool(current_identity and old_identity and current_identity==old_identity)
        if (not exact and not comparable) or (current_identity and old_identity and not comparable):
            differences=[k for k,v in (current_identity or {}).get('components',{}).items()
                         if v!=(old_identity or {}).get('components',{}).get(k)]
            return reject('measurement identity incompatible: '+(', '.join(differences) or 'insufficient verified identity'))
        # Even an exact old full signature cannot transfer unknown or
        # explicitly different presentation overhead into a timing estimate.
        old_presentation=presentation_profile(meta)
        timing=bool(old_presentation is not None and old_presentation==presentation_profile(manifest))
        reason=('exact full signature' if exact and not compatible[sig] else
                'reviewed v0.1.7 scheduler-only identity' if exact else
                'reviewed v6 measurement identity; policy or presentation may differ')
        report['compatibility']=reason
        return old_identity,timing,reason

    direct=[db.run(requested)] if requested else db.runs(campaign_id)
    scope={}
    for run in direct:
        if assess(run) is not None:
            scope[run['id']]=(run,None)
    if requested and requested not in scope:
        raise RuntimeError('Requested resume run is missing or incompatible with current measurement identity')

    # Source lists were written transactionally when the member session was
    # authorized. Flattened provenance survives another resume even if the
    # original source is not a member of this campaign. Do not retroactively
    # change membership or recursively expand another run's unrelated data.
    if requested or campaign_id:
        for run,_ in list(scope.values()):
            for source in run['metadata'].get('resume_sources',[]):
                check_time()
                if not isinstance(source,dict): continue
                rid=source.get('run_id'); ids=source.get('experiment_ids')
                if not isinstance(rid,str) or not isinstance(ids,list): continue
                if rid in scope and scope[rid][1] is None: continue
                historical=db.run(rid)
                if historical is None or historical['signature']!=source.get('signature') or assess(historical) is None:
                    continue
                allowed={i for i in ids if type(i) is int and i>0}
                if rid in scope: allowed.update(scope[rid][1])
                scope[rid]=(historical,allowed)

    rows=[]; provenance=[]
    for run,allowed in sorted(scope.values(),key=lambda x:(x[0]['started'],x[0]['id'])):
        check_time()
        old_identity,timing,reason=assess(run)
        sig=run['signature']; meta=run['metadata']; source=[]; projections=[]; rejected=Counter()
        for row in db.iter_rows(rid=run['id'],status='ok'):
            check_time()
            if allowed is not None and row['id'] not in allowed: continue
            if row['signature']!=sig or not valid_screen_observation(row):
                rejected['invalid_original_evidence']+=1; continue
            eligible,link_timing=compatible_execution(meta,manifest,row)
            if not eligible:
                rejected['gpu_execution_identity_not_compatible']+=1; continue
            if configuration_allowed is not None and not configuration_allowed(row['config']):
                rejected['configuration_not_allowed']+=1; continue
            if configuration_projection is not None:
                try: projected,audit=configuration_projection(row['config'])
                except (RuntimeError,ValueError,TypeError,KeyError) as exc:
                    rejected['configuration_projection_rejected']+=1
                    examples=diagnostics['runs'][run['id']].setdefault('configuration_rejection_examples',[])
                    if len(examples)<5: examples.append({'experiment_id':row['id'],'reason':str(exc)})
                    continue
                if audit.get('changes'):
                    row['learning_config']=projected; row['learning_key']=key(projected)
                    row['configuration_projection']=audit
                    projections.append({'experiment_id':row['id'],**audit})
            row['resume_timing_eligible']=bool(timing and link_timing)
            source.append(row)
        diagnostics['runs'][run['id']].update(accepted_count=len(source),rejected_counts=dict(rejected))
        if source:
            rows.extend(source); provenance.append({'run_id':run['id'],'signature':sig,'version':meta.get('version'),
                'experiment_ids':[x['id'] for x in source],'compatibility':reason,
                'measurement_identity':old_identity,'timing_eligible':all(x['resume_timing_eligible'] for x in source),
                'timing_eligible_experiment_ids':[x['id'] for x in source if x['resume_timing_eligible']],
                'configuration_projections':projections,'rejected_counts':dict(rejected),
                'source_scope':'previously authorized observations' if allowed is not None else 'directly authorized run',
                'usage':'measured short observations; fresh primary reference and final qualification required'})
    if (requested or campaign_id) and not rows:
        raise RuntimeError('Requested resume source has no verified compatible observations')
    return rows,provenance

class ResearchProgress:
    """Track proposals separately from physical executions, never a global optimum."""
    def __init__(self):
        self.by_strategy={k:Counter() for k in STRATEGIES}
        self.selection_rounds=0; self.physical_executions=0
        self.empty_rounds=0; self.empty_modes=set(); self.empty_reasons=Counter()
        self.last_protected_retry=-5; self.last_strategy_round={}
        self.best_trace=[]; self.coverage_trace=[]; self.last=None; self.observed_unique=0
    def record_selection(self,category,diagnostics,selected):
        self.selection_rounds+=1
        counts=self.by_strategy.setdefault(category,Counter())
        counts.update({k:v for k,v in diagnostics.get('counts',{}).items() if type(v) is int and v>=0})
        counts['selection_rounds']+=1
        self.last_strategy_round[category]=self.selection_rounds
        if diagnostics.get('protected_retry'):
            counts['protected_retries']+=1; self.last_protected_retry=self.selection_rounds
        if selected: counts['selected']+=1
        else: counts['no_candidate']+=1
        self.last={'strategy':category,**diagnostics}
    def record_launch(self,category,row):
        if row is None: return
        c=self.by_strategy.setdefault(category,Counter()); c['attempt_records']+=1
        if row['status']=='skipped': c['live_admission_rejected']+=1; return
        if row['data'].get('physical_execution_started') is True:
            c['executed']+=1; self.physical_executions+=1
        c['successful' if row['status']=='ok' else row['status']]+=1
    def protected_retry(self):
        """Supplement the proposal mix when actual executions lag."""
        if self.selection_rounds<5 or self.selection_rounds-self.last_protected_retry<5:
            return None
        targets={'random':.15,'novelty':.20}
        deficits={k:math.ceil(self.physical_executions*v)-self.by_strategy[k]['executed']
                  for k,v in targets.items()
                  if self.selection_rounds-self.last_strategy_round.get(k,0)>=2}
        return max(deficits,key=deficits.get) if deficits and max(deficits.values())>0 else None
    def progress(self,mode,useful,reason='no_admissible_proposal'):
        if useful: self.empty_rounds=0; self.empty_modes.clear(); self.empty_reasons.clear()
        else:
            self.empty_rounds+=1; self.empty_modes.add(mode); self.empty_reasons[reason]+=1
    def stopping_reason(self):
        if not self.exhausted(): return None
        if self.empty_reasons.get('budget_rejected'): return 'bounded_search_remaining_budget_insufficient'
        if self.empty_reasons.get('execution_not_useful'): return 'bounded_search_no_new_valid_observation'
        return 'bounded_proposal_search_no_new_useful_candidate'
    def exhausted(self):
        return self.empty_rounds>=20 and set(STRATEGIES)<=self.empty_modes
    def observe(self,history):
        unique={h['key'] for h in history}
        if len(unique)<=self.observed_unique: return
        self.observed_unique=len(unique)
        best=max((math.sqrt(h['metrics']['gen']*h['metrics']['prefill']) for h in history),default=None)
        if best is not None: self.best_trace=(self.best_trace+[best])[-20:]
    def recent_gain(self):
        return self.best_trace[-1]/self.best_trace[0]-1 if len(self.best_trace)>=12 and self.best_trace[0]>0 else None
    def plateau(self):
        gain=self.recent_gain()
        return gain is not None and gain<.01
    def coverage(self,space,history,pairs):
        from optimizer import active
        unique={h['key']:h for h in history}
        values={k:len({str(h['config'].get(k)) for h in unique.values() if active(k,h['config'])}) for k in space if len(space[k])>1}
        relative_gain=self.recent_gain()
        return {'unique_measured_configurations':len(unique),'observed_active_levels':values,'observed_interactions':len(pairs),
                'recent_best_relative_gain':relative_gain,
                'stagnation_signal':'small_recent_gain' if self.plateau() else 'not_established',
                'uncertainty':(self.last or {}).get('selected_heuristics'),
                'scope':'observed coverage only; conditional numeric domain not exhausted; no global-optimality claim'}
    def snapshot(self):
        return {'strategy_counts':{k:dict(v) for k,v in self.by_strategy.items()},
                'selection_rounds':self.selection_rounds,'physical_executions':self.physical_executions,
                'consecutive_no_useful_rounds':self.empty_rounds,'empty_round_reasons':dict(self.empty_reasons),
                'protected_retry_eligible':self.protected_retry(),'last_selection':self.last}
