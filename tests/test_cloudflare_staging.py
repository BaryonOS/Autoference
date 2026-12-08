"""Offline SQLite fixtures for the proposed hosted coordination mechanism.

No network calls, real experiment identities, participant records, or evidence.
"""
import sqlite3
import tempfile
import threading
import unittest
from pathlib import Path

FIXTURES = Path(__file__).resolve().parents[1] / "collective/cloudflare/fixtures"
SCHEMA = (FIXTURES / "coordination.sql").read_text(encoding="utf-8")
CLAIM = (FIXTURES / "claim.sql").read_text(encoding="utf-8")
COMPLETE = (FIXTURES / "complete.sql").read_text(encoding="utf-8")


class CloudflareStagingTests(unittest.TestCase):
    def setUp(self):
        self.db = sqlite3.connect(":memory:")
        self.addCleanup(self.db.close)
        self.db.executescript(SCHEMA)

    def claim(self, lease="a"*64, now=100, expiry=200, cell="fixture-1"):
        return self.db.execute(CLAIM, dict(cell=cell, lease=lease, now=now,
                                          expiry=expiry)).fetchone()

    def complete(self, lease="a"*64, receipt="b"*64, now=101, cell="fixture-1"):
        return self.db.execute(COMPLETE, dict(cell=cell, lease=lease, receipt=receipt,
                                             now=now)).fetchone()

    def test_expiry_and_stale_claim(self):
        self.assertEqual(self.claim(), ("fixture-1",))
        self.assertIsNone(self.claim(lease="c"*64, now=199, expiry=300))
        self.assertIsNone(self.complete(now=200))
        self.assertEqual(self.claim(lease="c"*64, now=200, expiry=300), ("fixture-1",))
        self.assertIsNone(self.complete(now=201))
        self.assertEqual(self.complete(lease="c"*64, now=201), ("fixture-1",))

    def test_completed_cell_and_receipt_replay(self):
        self.assertIsNone(self.complete())
        self.claim()
        self.assertEqual(self.complete(), ("fixture-1",))
        self.assertEqual(self.complete(now=999), ("fixture-1",))
        self.assertIsNone(self.complete(receipt="d"*64))
        self.assertIsNone(self.claim(lease="c"*64, now=999, expiry=1000))
        self.assertEqual(self.db.execute("SELECT COUNT(*) FROM fixture_cells").fetchone()[0], 1)

    def test_invalid_claims(self):
        self.assertIsNone(self.claim(expiry=100))
        self.assertIsNone(self.claim(expiry=3701))
        with self.assertRaises(sqlite3.IntegrityError):
            self.claim(cell="real-scientific-key")
        with self.assertRaises(sqlite3.IntegrityError):
            self.claim(lease="not-a-digest")

    def test_atomic_competing_claims_across_connections(self):
        with tempfile.TemporaryDirectory() as d:
            path = Path(d) / "fixture.sqlite3"
            with sqlite3.connect(path) as db:
                db.executescript(SCHEMA)
            barrier = threading.Barrier(2)
            result = []
            errors = []

            def contender(lease):
                try:
                    with sqlite3.connect(path, timeout=5) as conn:
                        barrier.wait(timeout=5)
                        won = conn.execute(CLAIM, dict(cell="fixture-race", lease=lease,
                                                     now=100, expiry=200)).fetchone()
                        result.append(bool(won))
                except Exception as exc:
                    errors.append(exc)

            threads = [threading.Thread(target=contender, args=(c*64,)) for c in ("a","b")]
            for t in threads:
                t.start()
            for t in threads:
                t.join(timeout=10)
            self.assertFalse(any(t.is_alive() for t in threads))
            self.assertEqual(errors, [])
            self.assertEqual(sorted(result), [False, True])
