"""Persistent, offline reference pipeline for collective learning.

The only admitted protocol is the generated fixture protocol. The shared
scientific transport/admission protocol must be reviewed separately. This
module cannot read private research runs, submit network requests, or
publish a production model. Its fixture tables are deliberately isolated
from the engine's empirical records.
"""
import argparse
from contextlib import contextmanager
import hashlib
import json
from pathlib import Path
import secrets
import sqlite3

from . import baseline as b

SCHEMA = "collective-fixture-pipeline-v1"
LEASE_MAX_SECONDS = 3600
SQL = (
    "CREATE TABLE IF NOT EXISTS collective_fixture_schema(version INTEGER PRIMARY KEY CHECK(version=1))",
    """CREATE TABLE IF NOT EXISTS collective_fixture_cells(
        cell TEXT PRIMARY KEY, descriptor TEXT NOT NULL,
        state TEXT NOT NULL CHECK(state IN ('leased','complete','rejected','review')),
        lease_hash TEXT NOT NULL, expires INTEGER NOT NULL,
        receipt TEXT UNIQUE)""",
    """CREATE TABLE IF NOT EXISTS collective_fixture_results(
        receipt TEXT PRIMARY KEY, cell TEXT NOT NULL UNIQUE REFERENCES collective_fixture_cells(cell),
        payload TEXT NOT NULL)""",
    """CREATE TABLE IF NOT EXISTS collective_fixture_models(
        dataset TEXT PRIMARY KEY, artifact TEXT NOT NULL, payload TEXT NOT NULL)""",
    """CREATE TABLE IF NOT EXISTS collective_fixture_profiles(
        profile TEXT PRIMARY KEY, context TEXT NOT NULL,
        cell TEXT NOT NULL REFERENCES collective_fixture_cells(cell),
        lower REAL NOT NULL, upper REAL NOT NULL, evidence TEXT NOT NULL,
        state TEXT NOT NULL CHECK(state IN ('eligible','quarantined')))""",
    """CREATE TABLE IF NOT EXISTS collective_fixture_incumbents(
        context TEXT PRIMARY KEY, profile TEXT NOT NULL REFERENCES collective_fixture_profiles(profile))""",
    """CREATE TABLE IF NOT EXISTS collective_fixture_profile_history(
        id INTEGER PRIMARY KEY, context TEXT NOT NULL, previous TEXT,
        current TEXT, reason TEXT NOT NULL)""",
)


def payload(row):
    b.validate((row,))
    # Canonical wire form; normalize numerically equivalent representations.
    return {"schema": SCHEMA, "source": "generated_fixture", "group": row.group,
            "split": row.split, "x": [float(x) for x in row.x],
            "outcome": row.outcome, "target": None if row.target is None else float(row.target)}


def decode(value):
    """Reject unknown fields; there is no generic user-data ingestion path."""
    if (type(value) is not dict or set(value) !=
            {"schema","source","group","split","x","outcome","target"}
            or value["schema"] != SCHEMA or value["source"] != "generated_fixture"
            or type(value["x"]) is not list):
        raise ValueError("Unsupported or non-minimized fixture payload")
    row = b.Fixture(value["group"],value["split"],tuple(value["x"]),
                    value["outcome"],value["target"],value["source"])
    b.validate((row,))
    return row


def descriptor(row):
    p = payload(row)
    # Study group and split are not scientific identity or device identifiers.
    return {"schema": SCHEMA, "domain": "generated-inference-fixture",
            "protocol": b.SCHEMA, "objective": "fixture-score-max",
            "hardware": p["x"][:3], "parameters": p["x"][3:]}


def cell_key(row):
    return b.digest(descriptor(row))


def context_key(row):
    d = descriptor(row)
    del d["parameters"]
    return b.digest(d)


def _clock(now):
    if type(now) is not int or now < 0:
        raise ValueError("Invalid fixture clock")
    return now


def _lease_digest(token):
    if (type(token) is not str or len(token) != 64
            or any(c not in "0123456789abcdef" for c in token)):
        raise ValueError("Invalid lease token")
    return hashlib.sha256(token.encode("ascii")).hexdigest()


class FixtureStore:
    """One SQLite authority; no network effects and no participant identity."""
    def __init__(self, connection):
        self.db = connection
        self.db.execute("PRAGMA foreign_keys=ON")
        with self.transaction():
            for sql in SQL:
                self.db.execute(sql)
            self.db.execute("INSERT OR IGNORE INTO collective_fixture_schema VALUES(1)")
            if list(map(tuple,self.db.execute("SELECT version FROM collective_fixture_schema"))) != [(1,)]:
                raise RuntimeError("Unsupported fixture store version")

    @contextmanager
    def transaction(self):
        if self.db.in_transaction:
            raise RuntimeError("Do not nest store transactions")
        self.db.execute("BEGIN IMMEDIATE")
        try:
            yield
            self.db.commit()
        except BaseException:
            self.db.rollback()
            raise

    def claim(self, row, *, now, ttl=300):
        now = _clock(now)
        if type(ttl) is not int or not 1 <= ttl <= LEASE_MAX_SECONDS:
            raise ValueError("Invalid lease duration")
        key = cell_key(row)
        content = b.canonical(descriptor(row))
        token = secrets.token_hex(32)
        with self.transaction():
            old = self.db.execute(
                "SELECT descriptor,state,expires FROM collective_fixture_cells WHERE cell=?", (key,)
            ).fetchone()
            if old:
                if old[0] != content:
                    raise RuntimeError("Conflicting canonical descriptor")
                if old[1] != "leased" or old[2] > now:
                    return None
                self.db.execute("UPDATE collective_fixture_cells SET lease_hash=?,expires=? WHERE cell=?",
                                (_lease_digest(token),now+ttl,key))
            else:
                self.db.execute("INSERT INTO collective_fixture_cells VALUES(?,?,'leased',?,?,NULL)",
                                (key,content,_lease_digest(token),now+ttl))
        return token

    def submit(self, value, token, *, now):
        """Atomic submission; exact receipt retries are idempotent."""
        now = _clock(now)
        row = decode(value)
        key = cell_key(row)
        data = b.canonical(payload(row))
        receipt = b.digest(payload(row))
        lease_hash = _lease_digest(token)
        with self.transaction():
            old = self.db.execute(
                "SELECT descriptor,state,lease_hash,expires,receipt FROM collective_fixture_cells WHERE cell=?",
                (key,)).fetchone()
            if not old or old[0] != b.canonical(descriptor(row)) or old[2] != lease_hash:
                raise ValueError("Missing or stale reservation")
            if old[4] is not None:
                saved = self.db.execute("SELECT payload FROM collective_fixture_results WHERE receipt=?",
                                        (old[4],)).fetchone()
                if old[4] == receipt and saved and saved[0] == data:
                    return receipt
                raise ValueError("Conflicting submission")
            if old[1] != "leased" or old[3] <= now:
                raise ValueError("Expired reservation")
            state = {"ok":"complete","rejected":"rejected","failed":"review",
                     "interrupted":"review"}[row.outcome]
            self.db.execute("INSERT INTO collective_fixture_results VALUES(?,?,?)",(receipt,key,data))
            self.db.execute("UPDATE collective_fixture_cells SET state=?,receipt=? WHERE cell=?",
                            (state,receipt,key))
        return receipt

    def rows(self):
        rows = [decode(json.loads(r[0])) for r in self.db.execute(
            "SELECT payload FROM collective_fixture_results ORDER BY cell")]
        return b.validate(rows)

    def train_if_changed(self):
        """Use a frozen stored snapshot; keep prior candidate artifacts immutable."""
        rows = self.rows()
        dataset = b.digest([payload(row) for row in rows])
        old = self.db.execute("SELECT artifact,payload FROM collective_fixture_models WHERE dataset=?",
                              (dataset,)).fetchone()
        if old:
            value = b.verify_snapshot(json.loads(old[1]))
            if value["sha256"] != old[0]:
                raise RuntimeError("Stored artifact identity mismatch")
            return value, False
        value = b.snapshot(rows)
        encoded = b.canonical(value)
        with self.transaction():
            old = self.db.execute("SELECT artifact,payload FROM collective_fixture_models WHERE dataset=?",
                                  (dataset,)).fetchone()
            if old:
                if old[0] != value["sha256"] or old[1] != encoded:
                    raise RuntimeError("Conflicting training artifacts")
                return value, False
            # Different snapshots may yield identical fitted content (e.g. a
            # failed attempt); retain the distinct input snapshot as lineage.
            self.db.execute("INSERT INTO collective_fixture_models VALUES(?,?,?)",
                            (dataset,value["sha256"],encoded))
        return value, True

    def qualify_fixture_profile(self, receipt, *, lower, upper):
        """Fixture-only incumbent contract. Never qualifies actual inference.

        The exact synthetic observation is the only allowed reference. A
        real quality/stability/uncertainty gate is NOT supplied by this API.
        """
        with self.transaction():
            item = self.db.execute(
                "SELECT cell,payload FROM collective_fixture_results WHERE receipt=?",(receipt,)
            ).fetchone()
            if not item:
                raise ValueError("Missing source observation")
            row = decode(json.loads(item[1]))
            if (row.outcome != "ok" or type(lower) not in (int,float)
                    or type(upper) not in (int,float) or not 0 < lower <= row.target <= upper <= 10000):
                raise ValueError("Fixture qualification failed")
            context = context_key(row)
            profile = b.digest({"schema":SCHEMA,"receipt":receipt,"lower":float(lower),"upper":float(upper)})
            self.db.execute("INSERT OR IGNORE INTO collective_fixture_profiles VALUES(?,?,?,?,?,?,'eligible')",
                            (profile,context,item[0],lower,upper,receipt))
            status = self.db.execute("SELECT state FROM collective_fixture_profiles WHERE profile=?",(profile,)).fetchone()
            if status[0] != "eligible":
                raise ValueError("Profile is quarantined")
            old = self.db.execute("""SELECT p.profile,p.upper,p.state
                FROM collective_fixture_incumbents i JOIN collective_fixture_profiles p
                ON p.profile=i.profile WHERE i.context=?""",(context,)).fetchone()
            # Strict non-overlap is a fixture decision rule, not a statistical guarantee.
            if old and (old[2] != "eligible" or lower <= old[1]):
                return profile, False
            self.db.execute("""INSERT INTO collective_fixture_incumbents VALUES(?,?)
                ON CONFLICT(context) DO UPDATE SET profile=excluded.profile""",(context,profile))
            self.db.execute("""INSERT INTO collective_fixture_profile_history(context,previous,current,reason)
                VALUES(?,?,?,'fixture-strict-improvement')""",(context,old[0] if old else None,profile))
            return profile, True

    def incumbent(self, row):
        r = self.db.execute("""SELECT p.profile,p.cell,p.lower,p.upper,p.evidence
            FROM collective_fixture_incumbents i JOIN collective_fixture_profiles p
            ON p.profile=i.profile WHERE i.context=? AND p.state='eligible'""",
            (context_key(row),)).fetchone()
        return tuple(r) if r else None

    def quarantine(self, profile):
        """Invalidate and restore an earlier eligible incumbent, or abstain."""
        with self.transaction():
            p = self.db.execute("SELECT context,state FROM collective_fixture_profiles WHERE profile=?",
                                (profile,)).fetchone()
            if not p:
                raise ValueError("Unknown profile")
            self.db.execute("UPDATE collective_fixture_profiles SET state='quarantined' WHERE profile=?",(profile,))
            current = self.db.execute("SELECT profile FROM collective_fixture_incumbents WHERE context=?",
                                      (p[0],)).fetchone()
            if current and current[0] == profile:
                previous = self.db.execute("""SELECT h.current FROM collective_fixture_profile_history h
                    JOIN collective_fixture_profiles p ON h.current=p.profile
                    WHERE h.context=? AND p.state='eligible' ORDER BY h.id DESC LIMIT 1""",(p[0],)).fetchone()
                if previous:
                    self.db.execute("UPDATE collective_fixture_incumbents SET profile=? WHERE context=?",
                                    (previous[0],p[0]))
                else:
                    self.db.execute("DELETE FROM collective_fixture_incumbents WHERE context=?",(p[0],))
                self.db.execute("""INSERT INTO collective_fixture_profile_history(context,previous,current,reason)
                    VALUES(?,?,?,'quarantine')""",(p[0],profile,previous[0] if previous else None))


def demo(path):
    # The demo is restricted to an explicitly named fixture database and
    # never opens the engine's private evidence database.
    path = Path(path)
    if not path.name.endswith(".fixture.sqlite3"):
        raise ValueError("Use a dedicated .fixture.sqlite3 database")
    with sqlite3.connect(path) as db:
        db.execute("PRAGMA synchronous=FULL")
        db.execute("PRAGMA journal_mode=WAL")
        store = FixtureStore(db)
        inserted = 0
        for row in b.generated():
            token = store.claim(row,now=100)
            if token:
                store.submit(payload(row),token,now=101)
                inserted += 1
        value, trained = store.train_if_changed()
        return {"source":"generated_fixture","production_eligible":False,
                "inserted":inserted,"trained":trained,"artifact":value["sha256"],
                "observations":len(store.rows())}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db",required=True,type=Path)
    print(b.canonical(demo(parser.parse_args().db)))
