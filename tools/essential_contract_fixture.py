"""CI only: disposable fixture written by the existing Python profile store."""
import pathlib
import sqlite3
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]
sys.path[:0] = [str(ROOT), str(ROOT / "tests")]
from test_local_knowledge import LocalProfileTests


def create_fixture(destination):
    destination = pathlib.Path(destination)
    if destination.exists():
        raise FileExistsError("Refusing to overwrite fixture")
    destination.parent.mkdir(parents=True, exist_ok=True)
    case = LocalProfileTests()
    case.setUp()
    try:
        first, _ = case.admit("fixture-first", 20.)
        better, _ = case.admit("fixture-better", 30.)
        case.store.quarantine(better["profile"])
        assert case.db.db.execute("SELECT profile FROM local_profile_incumbents").fetchone()[0] == first["profile"]
        # The source records are disposable fabricated test records, not
        # empirical evidence. Never publish or reuse this fixture for research.
        with sqlite3.connect(destination) as target:
            case.db.db.backup(target)
            target.execute("PRAGMA journal_mode=DELETE")
    finally:
        case.doCleanups()


if __name__ == "__main__":
    create_fixture(sys.argv[1])
