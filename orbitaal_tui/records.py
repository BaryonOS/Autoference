"""Read-only, paged local SQLite inspection. Never instantiate Database/recover."""
from contextlib import contextmanager
from pathlib import Path
import sqlite3
import time

PAGE_SIZE = 50
DETAIL_LIMIT = 16000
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

    def experiments(self, search="", offset=0, newest=True, *, run_id=None, final_only=False):
        order, page = self._paging(offset, newest)
        s = "%" + str(search)[:160] + "%"
        where = ["(CAST(id AS TEXT) LIKE ? OR run_id LIKE ? OR status LIKE ? OR category LIKE ? OR phase LIKE ?)"]
        args = [s] * 5
        if run_id is not None:
            where.append("run_id=?")
            args.append(run_id)
        if final_only:
            where.append("phase='final'")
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
        else:
            raise ValueError("Unknown record kind")
        rows = self._query(sql,args)
        return rows[0] if rows else None
