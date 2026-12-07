"""SQLite is authoritative, one durable transaction per experiment transition."""
import sqlite3,json,time
class Database:
    def __init__(self,path):
        self.db=sqlite3.connect(path,timeout=10); self.db.row_factory=sqlite3.Row
        self.db.execute('PRAGMA journal_mode=WAL'); self.db.execute('PRAGMA synchronous=FULL')
        self.db.executescript('''CREATE TABLE IF NOT EXISTS runs(id TEXT PRIMARY KEY, signature TEXT, started REAL, ended REAL, status TEXT, metadata TEXT);
        CREATE TABLE IF NOT EXISTS experiments(id INTEGER PRIMARY KEY AUTOINCREMENT, run_id TEXT, signature TEXT, phase TEXT, category TEXT, config_key TEXT, config TEXT, started REAL, ended REAL, status TEXT, data TEXT);
        CREATE INDEX IF NOT EXISTS exp_signature ON experiments(signature,status,phase,config_key);
        CREATE TABLE IF NOT EXISTS research_checkpoints(run_id TEXT NOT NULL, sequence INTEGER NOT NULL, signature TEXT NOT NULL, created REAL NOT NULL, data TEXT NOT NULL, PRIMARY KEY(run_id,sequence));'''); self.db.commit()
    def recover(self):
        with self.db:
            self.db.execute("UPDATE experiments SET status='abandoned',ended=?,data=? WHERE status='running'",(time.time(),json.dumps({'reason':'Vorige sessie onderbroken; processtatus niet aangenomen'})))
            self.db.execute("UPDATE runs SET status='abandoned',ended=? WHERE status='running'",(time.time(),))
    def new_run(self,rid,sig,meta):
        with self.db: self.db.execute('INSERT INTO runs VALUES(?,?,?,NULL,?,?)',(rid,sig,time.time(),'running',json.dumps(meta,default=str)))
    def end_run(self,rid,status):
        with self.db: self.db.execute('UPDATE runs SET ended=?,status=? WHERE id=?',(time.time(),status,rid))
    def start(self,rid,sig,phase,category,key,config):
        with self.db:
            return self.db.execute('INSERT INTO experiments(run_id,signature,phase,category,config_key,config,started,status,data) VALUES(?,?,?,?,?,?,?,?,?)',(rid,sig,phase,category,key,json.dumps(config),time.time(),'running','{}')).lastrowid
    def finish(self,id,status,data):
        with self.db: self.db.execute('UPDATE experiments SET ended=?,status=?,data=? WHERE id=?',(time.time(),status,json.dumps(data,default=str),id))
    def rows(self,sig=None,rid=None):
        q='SELECT * FROM experiments WHERE 1=1'; args=[]
        if sig: q+=' AND signature=?'; args.append(sig)
        if rid: q+=' AND run_id=?'; args.append(rid)
        out=[]
        for r in self.db.execute(q+' ORDER BY id',args):
            x=dict(r); x['config']=json.loads(x['config']); x['data']=json.loads(x['data']); x['key']=x['config_key']; out.append(x)
        return out
    def runs(self):
        out=[]
        for r in self.db.execute('SELECT * FROM runs ORDER BY started,id'):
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
