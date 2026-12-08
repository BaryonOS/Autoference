"""Read-only, paged local SQLite inspection. Never instantiate Database/recover."""
from contextlib import contextmanager
from pathlib import Path
import sqlite3
import time
import json
import os
import stat

PAGE_SIZE = 50
DETAIL_LIMIT = 16000
MAX_REPORT_BYTES = 8*1024*1024
QUERY_SECONDS = .35

class Records:
    def __init__(self, path):
        self.path = Path(path).expanduser().resolve()

    @contextmanager
    def connect(self):
        if not self.path.is_file():
            raise FileNotFoundError("No local research database found")
        conn = sqlite3.connect(self.path.as_uri() + "?mode=ro", uri=True, timeout=.25)
        conn.row_factory = sqlite3.Row
        deadline = time.monotonic() + QUERY_SECONDS
        try:
            conn.execute("PRAGMA query_only=ON")
            conn.set_progress_handler(lambda: int(time.monotonic() >= deadline), 1000)
            yield conn
        finally:
            conn.close()

    def _query(self, sql, args):
        with self.connect() as conn:
            return [dict(row) for row in conn.execute(sql, args)]

    @staticmethod
    def _paging(offset, newest):
        if type(offset) is not int or offset < 0 or offset > 2**63 - PAGE_SIZE - 1:
            raise ValueError("Invalid page offset")
        return ("DESC" if newest else "ASC", (PAGE_SIZE + 1, offset))

    def runs(self, search="", offset=0, newest=True):
        order, page = self._paging(offset, newest)
        s = "%" + str(search)[:160] + "%"
        rows = self._query(
            "SELECT id, substr(signature,1,128) AS signature, started, ended, status "
            "FROM runs WHERE id LIKE ? OR status LIKE ? OR signature LIKE ? "
            f"ORDER BY started {order}, id {order} LIMIT ? OFFSET ?", (s,s,s,*page))
        return rows[:PAGE_SIZE], len(rows) > PAGE_SIZE

    def experiments(self, search="", offset=0, newest=True, *, run_id=None, final_only=False, status=None):
        order, page = self._paging(offset, newest)
        s = "%" + str(search)[:160] + "%"
        where = ["(CAST(id AS TEXT) LIKE ? OR run_id LIKE ? OR status LIKE ? OR category LIKE ? OR phase LIKE ?)"]
        args = [s] * 5
        if run_id is not None:
            where.append("run_id=?")
            args.append(run_id)
        if final_only:
            where.append("phase='final'")
        if status is not None:
            where.append("status=?"); args.append(status)
        rows = self._query(
            "SELECT id, run_id, phase, category, status, started, ended FROM experiments WHERE "
            + " AND ".join(where) + f" ORDER BY id {order} LIMIT ? OFFSET ?", (*args,*page))
        return rows[:PAGE_SIZE], len(rows) > PAGE_SIZE

    def campaigns(self, search="", offset=0, newest=True):
        order,page=self._paging(offset,newest)
        s="%"+str(search)[:160]+"%"
        try:
            rows=self._query("SELECT id, substr(measurement_signature,1,128) AS signature, created "
                             "FROM research_campaigns WHERE id LIKE ? OR measurement_signature LIKE ? "
                             f"ORDER BY created {order}, id {order} LIMIT ? OFFSET ?",(s,s,*page))
        except sqlite3.OperationalError as exc:
            if "no such table: research_campaigns" in str(exc): return [],False
            raise
        return rows[:PAGE_SIZE],len(rows)>PAGE_SIZE

    def checkpoints(self, search="", offset=0, newest=True):
        order,page=self._paging(offset,newest)
        q="%"+str(search)[:160]+"%"
        try:
            rows=self._query("SELECT run_id,sequence,substr(signature,1,128) AS signature,created FROM research_checkpoints "
                             "WHERE run_id LIKE ? OR CAST(sequence AS TEXT) LIKE ? OR signature LIKE ? "
                             f"ORDER BY created {order},run_id {order},sequence {order} LIMIT ? OFFSET ?",(q,q,q,*page))
        except sqlite3.OperationalError as exc:
            if "no such table: research_checkpoints" in str(exc): return [],False
            raise
        return rows[:PAGE_SIZE],len(rows)>PAGE_SIZE

    def detail(self, kind, identity):
        if kind == "runs":
            sql = ("SELECT id, signature, started, ended, status, substr(metadata,1,?) AS metadata, "
                   "length(metadata) AS metadata_length FROM runs WHERE id=?")
            args = (DETAIL_LIMIT, identity)
        elif kind == "experiments":
            sql = ("SELECT id, run_id, signature, phase, category, config_key, started, ended, status, "
                   "substr(config,1,?) AS config, length(config) AS config_length, "
                   "substr(data,1,?) AS data, length(data) AS data_length FROM experiments WHERE id=?")
            args = (DETAIL_LIMIT, DETAIL_LIMIT, identity)
        elif kind=="campaigns":
            sql=("SELECT id,measurement_signature AS signature,created AS started,substr(metadata,1,?) AS metadata,"
                 "length(metadata) AS metadata_length FROM research_campaigns WHERE id=?")
            args=(DETAIL_LIMIT,identity)
        elif kind=="checkpoints":
            rid,seq=identity
            sql=("SELECT run_id,sequence,signature,created AS started,substr(data,1,?) AS data,"
                 "length(data) AS data_length FROM research_checkpoints WHERE run_id=? AND sequence=?")
            args=(DETAIL_LIMIT,rid,seq)
        else:
            raise ValueError("Unknown record kind")
        rows = self._query(sql,args)
        return rows[0] if rows else None


    def experiment_evidence(self,identity):
        """Selected JSON fields from one transaction, independently bounded."""
        keys=("metrics","final_metrics","reason","quality","qualification","guard","stage_reasons",
              "stage_durations_seconds","evidence","spread","validation_schedule","allocation_estimate")
        # Fixed field names, never a user-supplied SQL identifier.
        fields=",".join("substr(json_extract(data,'$."+k+"'),1,16000) AS "+k for k in keys)
        row=self._query("SELECT "+fields+" FROM experiments WHERE id=?",(identity,))
        if not row:return {}
        out={}
        for k,v in row[0].items():
            if v is None:continue
            if isinstance(v,str):
                if len(v)>=16000:out[k]="[field preview exceeds limit]";continue
                try:out[k]=json.loads(v)
                except (ValueError,RecursionError):out[k]=v
            else:out[k]=v
        return out

    def report(self,identity):
        """Read the engine's own same-session selection, never rerank observations."""
        row=self.detail("runs",identity)
        if row is None:raise ValueError("Unknown local session")
        if row.get("status")=="running":raise ValueError("Final report not yet committed")
        if not isinstance(identity,str) or not identity or Path(identity).name!=identity or identity in {".",".."}:
            raise ValueError("Invalid run directory identity")
        root=self.path.parent.resolve()
        directory=root/identity
        if directory.is_symlink() or directory.resolve().parent!=root:
            raise ValueError("Run directory is not a direct local research record")
        def read(name):
            fd=os.open(directory/name,os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
            try:
                if not stat.S_ISREG(os.fstat(fd).st_mode):raise ValueError("Report is not a regular file")
                with os.fdopen(fd,"rb") as handle:
                    fd=None;raw=handle.read(MAX_REPORT_BYTES+1)
                if len(raw)>MAX_REPORT_BYTES:raise ValueError("Report exceeds bounded preview; inspect the original file")
                value=json.loads(raw)
                if not isinstance(value,dict):raise ValueError("Invalid report object")
                return value
            finally:
                if fd is not None:os.close(fd)
        manifest=read("manifest.json")
        selection=read("selection.json")
        if manifest.get("signature")!=row["signature"] or selection.get("status")!=row["status"]:
            raise ValueError("Stored manifest/selection identity differs from the committed run")
        if bool(manifest.get("synthetic"))!=bool(selection.get("synthetic")):
            raise ValueError("Synthetic provenance differs between report files")
        if selection.get("session_id") not in (None,identity):
            raise ValueError("Selection belongs to another session")
        return {"run":row,"manifest":manifest,"selection":selection,"directory":str(directory)}
