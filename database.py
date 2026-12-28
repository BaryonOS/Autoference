"""SQLite is authoritative, one durable transaction per experiment transition."""
import sqlite3,json,time
SCHEMA_VERSION=1

class Database:
    def __init__(self,path):
        self.db=sqlite3.connect(path,timeout=10); self.db.row_factory=sqlite3.Row
        self.db.execute('PRAGMA journal_mode=WAL'); self.db.execute('PRAGMA synchronous=FULL')
        self.db.execute('PRAGMA foreign_keys=ON')
        version=self.db.execute('PRAGMA user_version').fetchone()[0]
        if version not in (0,SCHEMA_VERSION):
            self.db.close()
            raise RuntimeError(f'Unsupported research database schema {version}')
        self.db.executescript('''BEGIN IMMEDIATE;
        CREATE TABLE IF NOT EXISTS runs(id TEXT PRIMARY KEY, signature TEXT, started REAL, ended REAL, status TEXT, metadata TEXT);
        CREATE TABLE IF NOT EXISTS experiments(id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT, signature TEXT, phase TEXT, category TEXT, config_key TEXT, config TEXT, started REAL, ended REAL, status TEXT, data TEXT);
        CREATE TABLE IF NOT EXISTS interrupted_experiments(experiment_id INTEGER PRIMARY KEY REFERENCES experiments(id) ON DELETE CASCADE);
        CREATE INDEX IF NOT EXISTS exp_signature ON experiments(signature,status,phase,config_key);
        CREATE TABLE IF NOT EXISTS research_checkpoints(run_id TEXT NOT NULL, sequence INTEGER NOT NULL, signature TEXT NOT NULL, created REAL NOT NULL, data TEXT NOT NULL, PRIMARY KEY(run_id,sequence));
        CREATE TABLE IF NOT EXISTS research_campaigns(id TEXT PRIMARY KEY, measurement_signature TEXT NOT NULL, created REAL NOT NULL, metadata TEXT NOT NULL);
        CREATE TABLE IF NOT EXISTS campaign_sessions(run_id TEXT PRIMARY KEY REFERENCES runs(id), campaign_id TEXT NOT NULL REFERENCES research_campaigns(id), source_kind TEXT NOT NULL);
        CREATE INDEX IF NOT EXISTS campaign_members ON campaign_sessions(campaign_id,run_id);
        CREATE INDEX IF NOT EXISTS exp_run_status ON experiments(run_id,status,id);
        PRAGMA user_version=1;
        COMMIT;''')
    def integrity_check(self,deadline=None):
        """Refuse a corrupt or unverified database; never silently replace it."""
        if deadline is not None:
            self.db.set_progress_handler(lambda: int(time.monotonic()>=deadline),1000)
        try:
            result=[r[0] for r in self.db.execute('PRAGMA quick_check(1)')]
            if result!=['ok']: raise RuntimeError('Research database integrity check failed')
            if self.db.execute('PRAGMA foreign_key_check').fetchone() is not None:
                raise RuntimeError('Research database contains broken campaign references')
        finally:
            self.db.set_progress_handler(None,0)
    def campaign(self,cid):
        row=self.db.execute('SELECT * FROM research_campaigns WHERE id=?',(cid,)).fetchone()
        return dict(row,metadata=json.loads(row['metadata'])) if row else None
    def campaign_for_run(self,rid):
        row=self.db.execute('SELECT campaign_id FROM campaign_sessions WHERE run_id=?',(rid,)).fetchone()
        return row[0] if row else None
    def recover(self):
        with self.db:
            # Keep provenance separate from the immutable measurement payload.
            self.db.execute("INSERT INTO interrupted_experiments SELECT id FROM experiments WHERE status='running'")
            self.db.execute("UPDATE experiments SET status='abandoned',ended=?,data=CASE WHEN data='{}' OR data IS NULL THEN ? ELSE data END WHERE status='running'",(time.time(),json.dumps({'reason':'interrupted_session'})))
            # Native v1 can stop between a durable receipt and the ledger verdict.
            # Keep completed observations and the raw payload of any pending verdict.
            for rid,raw,closed in self.db.execute("""SELECT id,CAST(metadata AS BLOB),status='abandoned' FROM runs WHERE
                    (status='running' OR (status='abandoned' AND ended IS NOT NULL AND EXISTS(
                        SELECT 1 FROM experiments WHERE run_id=runs.id AND status IN ('provisional','pending_ok','pending_negative'))))
                    AND typeof(metadata)='text' AND length(CAST(metadata AS BLOB))<=1048576"""):
                try:
                    meta=json.loads(raw)
                except (ValueError,RecursionError):
                    continue
                if (isinstance(meta,dict) and type(meta.get('native_screen_version')) is int
                        and meta['native_screen_version']==1 and meta.get('session_id')==rid
                        and meta.get('campaign_source_kind')=='fresh'):
                    uncertain="""run_id=? AND phase IN ('screen','final') AND
                        (status IN ('provisional','pending_ok','pending_negative') OR
                         (?=0 AND ended IS NULL AND status IN ('ok','negative')))"""
                    self.db.execute("INSERT INTO interrupted_experiments SELECT id FROM experiments WHERE "+uncertain,(rid,closed))
                    self.db.execute("UPDATE experiments SET status='abandoned',ended=COALESCE(ended,?) WHERE "+uncertain,(time.time(),rid,closed))
            self.db.execute("UPDATE runs SET status='abandoned',ended=? WHERE status='running'",(time.time(),))
    def new_run(self,rid,sig,meta,campaign_id=None,measurement_signature=None,source_kind='fresh'):
        # Run, campaign creation and membership are one atomic transaction.
        with self.db:
            if campaign_id is not None:
                if not measurement_signature:
                    raise ValueError('Campaign requires a measurement signature')
                current=self.campaign(campaign_id)
                if current is None:
                    self.db.execute('INSERT INTO research_campaigns VALUES(?,?,?,?)',
                        (campaign_id,measurement_signature,time.time(),
                         json.dumps({'origin_session_id':rid,'source_kind':source_kind})))
                elif current['measurement_signature']!=measurement_signature:
                    raise RuntimeError('Campaign measurement identity does not match')
            self.db.execute('INSERT INTO runs VALUES(?,?,?,NULL,?,?)',(rid,sig,time.time(),'running',json.dumps(meta,default=str)))
            if campaign_id is not None:
                self.db.execute('INSERT INTO campaign_sessions VALUES(?,?,?)',(rid,campaign_id,source_kind))
    def end_run(self,rid,status):
        with self.db: self.db.execute('UPDATE runs SET ended=?,status=? WHERE id=?',(time.time(),status,rid))
    def start(self,rid,sig,phase,category,key,config):
        with self.db:
            return self.db.execute('INSERT INTO experiments(run_id,signature,phase,category,config_key,config,started,status,data) VALUES(?,?,?,?,?,?,?,?,?)',(rid,sig,phase,category,key,json.dumps(config),time.time(),'running','{}')).lastrowid
    def finish(self,id,status,data):
        with self.db: self.db.execute('UPDATE experiments SET ended=?,status=?,data=? WHERE id=?',(time.time(),status,json.dumps(data,default=str),id))
    def iter_rows(self,sig=None,rid=None,status=None):
        q="""SELECT experiments.*,experiment_id AS recovered FROM experiments
             LEFT JOIN interrupted_experiments ON experiment_id=experiments.id WHERE 1=1"""
        args=[]
        if sig: q+=' AND signature=?'; args.append(sig)
        if rid: q+=' AND run_id=?'; args.append(rid)
        if status: q+=' AND status=?'; args.append(status)
        for r in self.db.execute(q+' ORDER BY id',args):
            x=dict(r); x['config']=json.loads(x['config']); x['data']=json.loads(x['data']); x['key']=x['config_key']
            if x.pop('recovered') is not None and x['status']=='abandoned':
                x['recovery_reason']='interrupted_session'
            yield x
    def rows(self,sig=None,rid=None,status=None):
        return list(self.iter_rows(sig,rid,status))
    def run(self,rid):
        row=self.db.execute('SELECT * FROM runs WHERE id=?',(rid,)).fetchone()
        return dict(row,metadata=json.loads(row['metadata'])) if row else None
    def runs(self,campaign_id=None):
        q='SELECT runs.* FROM runs'; args=[]
        if campaign_id is not None:
            q+=' JOIN campaign_sessions ON campaign_sessions.run_id=runs.id WHERE campaign_sessions.campaign_id=?'
            args.append(campaign_id)
        out=[]
        for r in self.db.execute(q+' ORDER BY runs.started,runs.id',args):
            x=dict(r); x['metadata']=json.loads(x['metadata']); out.append(x)
        return out
    def checkpoint(self,rid,signature,data):
        """Append a durable checkpoint; experiment transactions remain authoritative."""
        with self.db:
            sequence=self.db.execute('SELECT COALESCE(MAX(sequence),0)+1 FROM research_checkpoints WHERE run_id=?',(rid,)).fetchone()[0]
            self.db.execute('INSERT INTO research_checkpoints VALUES(?,?,?,?,?)',(rid,sequence,signature,time.time(),json.dumps(data,default=str)))
        return sequence
    def checkpoints(self,rid):
        return [dict(r, data=json.loads(r['data'])) for r in self.db.execute('SELECT * FROM research_checkpoints WHERE run_id=? ORDER BY sequence',(rid,))]
    def close(self): self.db.close()
