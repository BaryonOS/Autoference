"""Local-only durable profile index over existing Autoference experiments.

Never accepts a submitted result or grants execution authority. The current
scope is v6 smoke-qualified inference, not general quality equivalence or
privacy-approved collective evidence. Use the existing trusted local database.
"""
from contextlib import contextmanager
import json
import math

from catalog import project_configuration
from research_campaign import (compatible_execution, digest, identity_consistent,
                               observed_gpu_identity, valid_cold_request)

SCHEMA = "local-qualified-profile-v1"
SCOPE = "v6-multicontext-smoke-7-tests"
OBJECTIVES = ("gen", "prefill", "combined")
_INVALID_SOURCE = (ValueError,RuntimeError,LookupError,TypeError,OverflowError,AttributeError)
WEIGHTS = {512:.2, 2048:.3, 8192:.5}
DDL = (
    "CREATE TABLE IF NOT EXISTS local_profile_schema(version INTEGER PRIMARY KEY CHECK(version=1))",
    """CREATE TABLE IF NOT EXISTS local_profiles(
       profile TEXT PRIMARY KEY, context TEXT NOT NULL, measurement TEXT NOT NULL,
       objective TEXT NOT NULL, run_id TEXT NOT NULL REFERENCES runs(id),
       experiment_id INTEGER NOT NULL REFERENCES experiments(id),
       reference_id INTEGER NOT NULL REFERENCES experiments(id),
       evidence TEXT NOT NULL, score REAL NOT NULL, lower REAL NOT NULL, upper REAL NOT NULL,
       state TEXT NOT NULL CHECK(state IN ('eligible','quarantined')))""",
    "CREATE INDEX IF NOT EXISTS local_profiles_context ON local_profiles(context,state)",
    """CREATE TABLE IF NOT EXISTS local_profile_incumbents(
       context TEXT PRIMARY KEY, profile TEXT NOT NULL REFERENCES local_profiles(profile))""",
    """CREATE TABLE IF NOT EXISTS local_profile_history(
       id INTEGER PRIMARY KEY, context TEXT NOT NULL, previous TEXT, current TEXT,
       reason TEXT NOT NULL)""",
)


def _profile_id(evidence):
    return digest({"schema":SCHEMA,"context":evidence["context"],"evidence":evidence["evidence"]})


def _synthetic(*records):
    return any(r.get("synthetic") is not None and r["synthetic"] is not False
               for r in records)


def _objective(metric, objective):
    if objective == "combined":
        return math.sqrt(metric["gen"] * metric["prefill"])
    if objective in ("gen","prefill"):
        return metric[objective]
    raise ValueError("Unsupported profile objective")


def _bounds(data, objective):
    """Descriptive observed ranges, not confidence intervals.

    Preserve the protocol's weighted geometric means. Long workloads may
    have only one sample; that limitation is recorded in the scope.
    """
    samples = data["screen"] + data["long"]
    lower, upper = {}, {}
    for metric in ("gen","prefill"):
        lows, highs = [], []
        for n,w in WEIGHTS.items():
            group = [s[metric] for s in samples if valid_cold_request(s,n)]
            if not group:
                raise ValueError("Missing workload evidence")
            lows.append(w*math.log(min(group)))
            highs.append(w*math.log(max(group)))
        lower[metric] = math.exp(sum(lows))
        upper[metric] = math.exp(sum(highs))
    score = _objective(data["final_metrics"],objective)
    return score, min(score,_objective(lower,objective)), max(score,_objective(upper,objective))


def _execution(meta,row):
    config = row["config"]
    layers = config.get("gpu_layers")
    if type(layers) is not int or layers < 0:
        raise ValueError("Invalid execution class")
    if layers == 0:
        if config.get("kv_offload",False) is not False:
            raise ValueError("CPU configuration has non-neutral KV placement")
        return {"kind":"cpu"}
    gpu, link = observed_gpu_identity(meta,row)
    if gpu is None or link is None:
        raise ValueError("GPU execution identity or link unavailable")
    return {"kind":"gpu","mapping":gpu,"link":link}


class LocalProfileStore:
    """Versioned extension of the authoritative local SQLite database.

    Creation is explicit; existing run/experiment rows and schema version
    remain unchanged. No historical run is imported automatically.
    """
    def __init__(self, database):
        self.database = database
        self.db = database.db
        with self.transaction():
            for sql in DDL:
                self.db.execute(sql)
            self.db.execute("INSERT OR IGNORE INTO local_profile_schema VALUES(1)")
            if [r[0] for r in self.db.execute("SELECT version FROM local_profile_schema")] != [1]:
                raise RuntimeError("Unsupported local profile schema")

    @contextmanager
    def transaction(self):
        if self.db.in_transaction:
            raise RuntimeError("Do not nest profile transactions")
        self.db.execute("BEGIN IMMEDIATE")
        try:
            yield
            self.db.commit()
        except BaseException:
            self.db.rollback()
            raise

    def _row(self,run_id,experiment_id):
        if type(experiment_id) is not int or experiment_id <= 0:
            raise ValueError("Invalid experiment ID")
        r = self.db.execute("SELECT * FROM experiments WHERE id=? AND run_id=?",
                            (experiment_id,run_id)).fetchone()
        if r is None:
            raise ValueError("Missing local source experiment")
        row = dict(r)
        row["config"] = json.loads(row["config"])
        row["data"] = json.loads(row["data"])
        if not isinstance(row["config"],dict) or not isinstance(row["data"],dict):
            raise ValueError("Malformed local experiment")
        row["key"] = row["config_key"]
        return row

    def _source(self,run_id,experiment_id,reference_id,objective):
        # Reuse the engine's exact qualification, not a caller's pass flag.
        from autotune import final_validation_pass
        run = self.database.run(run_id)
        if not run or run["status"] != "completed":
            raise ValueError("Only completed locally recorded runs are eligible")
        meta = run["metadata"]
        if not isinstance(meta,dict):
            raise ValueError("Malformed run metadata")
        identity = identity_consistent(meta)
        if (identity is None or meta.get("signature") != run["signature"]
                or _synthetic(meta)):
            raise ValueError("Unverified local measurement identity")
        row = self._row(run_id,experiment_id)
        ref = self._row(run_id,reference_id)
        primary = [r for r in meta.get("references",[])
                   if isinstance(r,dict) and r.get("primary") is True]
        if (len(primary) != 1 or primary[0].get("key") != ref["key"]
                or row["signature"] != run["signature"] or ref["signature"] != run["signature"]
                or _synthetic(row,row["data"],ref,ref["data"])
                or not final_validation_pass(ref,ref)
                or not final_validation_pass(row,ref)):
            raise ValueError("Missing comparable primary reference or complete qualification")
        # A GPU final cannot silently reuse an unverified initial mapping.
        execution = _execution(meta,row)
        _execution(meta,ref)
        scope = {"schema":SCHEMA,"scope":SCOPE,"measurement":identity["signature"],
                 "execution":execution,"objective":objective}
        score,lower,upper = _bounds(row["data"],objective)
        if not all(math.isfinite(x) and x>0 for x in (score,lower,upper)):
            raise ValueError("Non-finite profile evidence")
        # This digest stays local; it is not an export or hardware fingerprint.
        evidence = digest({"scope":scope,"signature":run["signature"],
                           "candidate":row,"reference":ref})
        return meta,row,{"context":digest(scope),"measurement":identity["signature"],
                         "evidence":evidence,"score":score,"lower":lower,"upper":upper}

    def _checked_source(self,p):
        if p["state"] != "eligible" or p["objective"] not in OBJECTIVES:
            raise ValueError("Ineligible local profile")
        meta,row,x = self._source(p["run_id"],p["experiment_id"],p["reference_id"],p["objective"])
        if p["profile"] != _profile_id(x) or any(p[k] != value for k,value in x.items()):
            raise ValueError("Local profile does not match the recorded source")
        return meta,row

    def _current(self,context):
        current = self.db.execute("SELECT profile FROM local_profile_incumbents WHERE context=?",
                                  (context,)).fetchone()
        last = self.db.execute("""SELECT current,reason FROM local_profile_history
            WHERE context=? ORDER BY id DESC LIMIT 1""",(context,)).fetchone()
        profile = current[0] if current else None
        if not last and self.db.execute("SELECT 1 FROM local_profiles WHERE context=? LIMIT 1",
                                        (context,)).fetchone():
            raise ValueError("Missing local profile history")
        if (profile != (last[0] if last else None)
                or (last and last[0] is None and last[1] != "quarantine")):
            raise ValueError("Local profile history disagrees with the incumbent")
        return profile

    def admit(self,run_id,experiment_id,reference_id,objective):
        """Explicitly index one complete engine-qualified final observation.

        A new candidate must strictly dominate the incumbent's observed range.
        The initial profile and every promotion retain evidence and history.
        """
        if objective not in OBJECTIVES:
            raise ValueError("Unsupported objective")
        with self.transaction():
            _,_,x = self._source(run_id,experiment_id,reference_id,objective)
            profile = _profile_id(x)
            old = self._current(x["context"])
            if old is not None:
                incumbent = self.db.execute("SELECT * FROM local_profiles WHERE profile=? AND context=?",
                                            (old,x["context"])).fetchone()
                if not incumbent:
                    raise ValueError("Missing local incumbent")
                self._checked_source(incumbent)
            self.db.execute("""INSERT OR IGNORE INTO local_profiles VALUES(
                ?,?,?,?,?,?,?,?,?,?,?,'eligible')""",
                (profile,x["context"],x["measurement"],objective,run_id,experiment_id,
                 reference_id,x["evidence"],x["score"],x["lower"],x["upper"]))
            stored = self.db.execute("SELECT * FROM local_profiles WHERE profile=?",(profile,)).fetchone()
            if (not stored or stored["state"] != "eligible" or stored["objective"] != objective
                    or (stored["run_id"],stored["experiment_id"],stored["reference_id"]) !=
                       (run_id,experiment_id,reference_id)
                    or any(stored[k] != value for k,value in x.items())):
                raise ValueError("Missing, inconsistent or quarantined local profile")
            if old is not None and x["lower"] <= incumbent["upper"]:
                return {"profile":profile,"promoted":False,"context":x["context"]}
            self.db.execute("""INSERT INTO local_profile_incumbents VALUES(?,?)
                ON CONFLICT(context) DO UPDATE SET profile=excluded.profile""",(x["context"],profile))
            self.db.execute("""INSERT INTO local_profile_history(context,previous,current,reason)
                VALUES(?,?,?,'strict-observed-range-improvement')""",
                (x["context"],old,profile))
            return {"profile":profile,"promoted":True,"context":x["context"]}

    def candidates(self,manifest,space,topology,objective):
        """Read only: return candidates for fresh guarded local activation.

        Recheck source qualification, compatibility and effective domain.
        Absence/staleness is not a license to run inference.
        """
        if objective not in OBJECTIVES:
            raise ValueError("Unsupported objective")
        identity = identity_consistent(manifest)
        if identity is None or _synthetic(manifest):
            return []
        rows = self.db.execute("""SELECT p.* FROM local_profile_incumbents i
             JOIN local_profiles p ON p.profile=i.profile AND p.context=i.context
             WHERE p.measurement=? AND p.objective=? AND p.state='eligible'
             ORDER BY p.score DESC,p.profile LIMIT 128""",(identity["signature"],objective)).fetchall()
        found = []
        for r in rows:
            p = dict(r)
            try:
                if self._current(p["context"]) != p["profile"]:
                    continue
                meta,row = self._checked_source(p)
                if not compatible_execution(meta,manifest,row)[0]:
                    continue
                effective,_ = project_configuration(row["config"],space,topology)
                found.append({"profile":p["profile"],"config":effective,"score":p["score"],
                              "objective":objective,"scope":SCOPE,"requires_fresh_guarded_activation":True})
            except _INVALID_SOURCE:
                continue
        return found

    def quarantine(self,profile):
        """Preserve invalidated evidence and restore prior promoted profile."""
        with self.transaction():
            p = self.db.execute("SELECT context FROM local_profiles WHERE profile=?",(profile,)).fetchone()
            if not p:
                raise ValueError("Unknown local profile")
            context = p[0]
            self.db.execute("UPDATE local_profiles SET state='quarantined' WHERE profile=?",(profile,))
            try:
                current = self._current(context)
            except ValueError:
                # Preserve the refusal without inventing a transition for a damaged index.
                return
            if current != profile:
                return
            previous = None
            for candidate in self.db.execute("""SELECT p.* FROM local_profile_history h
              JOIN local_profiles p ON p.profile=h.current AND p.context=h.context
              WHERE h.context=? AND p.state='eligible' ORDER BY h.id DESC""",(context,)):
                try:
                    self._checked_source(candidate)
                except _INVALID_SOURCE:
                    continue
                previous = candidate["profile"]
                break
            if previous:
                self.db.execute("UPDATE local_profile_incumbents SET profile=? WHERE context=?",(previous,context))
            else:
                self.db.execute("DELETE FROM local_profile_incumbents WHERE context=?",(context,))
            self.db.execute("""INSERT INTO local_profile_history(context,previous,current,reason)
                VALUES(?,?,?,'quarantine')""",(context,profile,previous))
