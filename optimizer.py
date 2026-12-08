"""Model-based search with no required dependency; optional grouped multivariate TPE.

SQLite experiments are the authoritative persistent training data. We reconstruct the
Optuna study from measured, protocol-matched rows (not guessed scores) on every fit.
This avoids divergent databases and stale RUNNING trials after interruption.
"""
import math, statistics, warnings, inspect, random, json, time


def active(name,c):
    if name in ('kv_offload','cpu_moe','n_cpu_moe','host_buffer','moe_cache'):
        if not c.get('gpu_layers'): return False
        if name=='n_cpu_moe' and c.get('cpu_moe'): return False
        if name=='moe_cache' and not c.get('cpu_moe'): return False
    if name.startswith('draft_'):
        if c.get('speculative')!='draft-mtp': return False
        if name=='draft_device' and not c.get('gpu_layers'): return False
    if name=='lazy_mode' and c.get('load_mode')!='mmap': return False
    return True


def objective(m):
    return math.sqrt(m['gen']*m['prefill'])


def distance(a,b,space):
    from catalog import numeric_bounds
    terms=[]
    for k,v in space.items():
        if len(v)<=1 or not (active(k,a) or active(k,b)): continue
        bounds=numeric_bounds(space).get(k)
        if bounds and active(k,a) and active(k,b) and type(a.get(k)) is int and type(b.get(k)) is int:
            terms.append(min(1,abs(a[k]-b[k])/max(1,bounds[1]-bounds[0])))
        else: terms.append(a.get(k)!=b.get(k))
    return sum(terms)/max(1,len(terms))


class Surrogate:
    """Categorical kernel regression of log performance and measured log elapsed time.
    Local weighted variance + distance-to-nearest is an uncertainty heuristic, not a
    calibrated posterior. Acquisition estimates positive gain plus information bonus/s.
    """
    def __init__(self,space,history):
        self.space=space; self.rows=[]
        # Aggregate repeat measurements per configuration to avoid weighting repeated winners.
        grouped={}
        for h in history:
            try:
                val=objective(h['metrics']); elapsed=float(h.get('duration') or 0)
                if not math.isfinite(val) or val<=0: continue
                cost=math.log(elapsed) if math.isfinite(elapsed) and elapsed>0 else None
                grouped.setdefault(h['key'],[]).append((h['config'],math.log(val),cost))
            except (KeyError,ValueError,TypeError): continue
        for rows in grouped.values():
            costs=[r[2] for r in rows if r[2] is not None]
            self.rows.append((rows[0][0],statistics.median(r[1] for r in rows),statistics.median(costs) if costs else None))
        self.best=max((r[1] for r in self.rows),default=0)
        costs=[math.exp(r[2]) for r in self.rows if r[2] is not None]
        self.typical_cost=statistics.median(costs) if costs else 60
    def predict(self,c):
        if not self.rows: return 0.,.35,self.typical_cost,1.
        d=[distance(c,r[0],self.space) for r in self.rows]; w=[math.exp(-x/.23) for x in d]; z=sum(w)
        mu=sum(a*r[1] for a,r in zip(w,self.rows))/z
        cost_weights=[(a,r[2]) for a,r in zip(w,self.rows) if r[2] is not None]
        cost=math.exp(sum(a*c for a,c in cost_weights)/sum(a for a,c in cost_weights)) if cost_weights else self.typical_cost
        sigma=math.sqrt(sum(a*(r[1]-mu)**2 for a,r in zip(w,self.rows))/z+.005+min(d)**2*.16)
        return mu,sigma,max(1,cost),min(d)
    def utility(self,c):
        mu,sigma,cost,d=self.predict(c); improvement=mu-self.best
        # Expected improvement under a normal approximation in log-objective space.
        z=improvement/sigma; ei=improvement*.5*(1+math.erf(z/math.sqrt(2)))+sigma*math.exp(-z*z/2)/math.sqrt(2*math.pi)
        return (max(0,ei)+.18*sigma+.10*d)/cost


class ModelSearch:
    def __init__(self,space,seed,backend='auto'):
        self.space=space; self.seed=seed; self.backend='kernel_surrogate'; self.optuna=None; self.error=None; self.calls=0
        if backend=='fallback': return
        try:
            import optuna
            args=inspect.signature(optuna.samplers.TPESampler).parameters
            if 'multivariate' not in args: raise RuntimeError('Optuna mist multivariate TPE')
            self.optuna=optuna; self.backend='optuna_multivariate_tpe'; self.group='group' in args
            optuna.logging.set_verbosity(optuna.logging.ERROR)
        except Exception as e: self.error=str(e)
    def metadata(self):
        return {'backend':self.backend,'optuna_version':getattr(self.optuna,'__version__',None),'group':getattr(self,'group',False),'fallback_reason':self.error,'storage':'SQLite experiments; TPE study reconstructed from protocol-matched measured rows','seed':self.seed,'startup_trials':4,'acquisition':'kernel expected improvement + uncertainty + novelty per predicted elapsed second'}
    def proposals(self,history,base,count=12,deadline=None):
        if self.optuna is None: return []
        def expired(): return deadline is not None and time.monotonic()>=deadline
        from catalog import numeric_bounds,numeric_contains
        o=self.optuna; self.calls+=1
        try:
            kwargs={'multivariate':True,'seed':self.seed+self.calls,'n_startup_trials':4,'n_ei_candidates':24}
            if self.group: kwargs['group']=True
            if 'constant_liar' in inspect.signature(o.samplers.TPESampler).parameters: kwargs['constant_liar']=False
            with warnings.catch_warnings():
                warnings.simplefilter('ignore'); sampler=o.samplers.TPESampler(**kwargs)
            study=o.create_study(sampler=sampler,direction='maximize')
            # Ordering is deterministic. Fixed fields and inactive child fields are excluded.
            order=sorted(self.space,key=lambda k: (0 if k in ('gpu_layers','cpu_moe','load_mode','speculative') else 1,list(self.space).index(k)))
            groups={}
            for h in history:
                if expired(): return []
                c=h['config']; m=h.get('metrics')
                if not m: continue
                try: val=objective(m)
                except (ValueError,TypeError,KeyError): continue
                if not math.isfinite(val) or val<=0: continue
                groups.setdefault(h['key'],[]).append((c,val))
            for rows in groups.values():
                if expired(): return []
                c=rows[0][0]; params={}; distributions={}
                for name in order:
                    choices=self.space[name]
                    if len(choices)<=1 or not active(name,c): continue
                    # Norm can clip thread count to an affinity size; skip out-of-domain observations.
                    if not numeric_contains(self.space,name,c.get(name)): break
                    params[name]=c[name]
                    bounds=numeric_bounds(self.space).get(name)
                    distributions[name]=(o.distributions.IntDistribution(bounds[0],bounds[1],step=bounds[2])
                                         if bounds else o.distributions.CategoricalDistribution(choices))
                else:
                    study.add_trial(o.trial.create_trial(params=params,distributions=distributions,value=statistics.median(v for _,v in rows)))
            result=[]
            for _ in range(count):
                if expired(): break
                trial=study.ask(); c=dict(base)
                try:
                    for name in order:
                        if len(self.space[name])>1 and active(name,c):
                            bounds=numeric_bounds(self.space).get(name)
                            c[name]=(trial.suggest_int(name,bounds[0],bounds[1],step=bounds[2]) if bounds
                                     else trial.suggest_categorical(name,self.space[name]))
                    result.append(c)
                finally: study.tell(trial,state=o.trial.TrialState.FAIL) # proposals are not fabricated observations
            return result
        except Exception as e:
            self.error=str(e); self.optuna=None; self.backend='kernel_surrogate'; return []
