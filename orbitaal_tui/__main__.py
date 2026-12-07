"""Opt-in local Orbitaal application. Existing inference CLI remains unchanged."""
import argparse
from pathlib import Path
import sys
import tempfile
from .records import Records
from .core import Preferences, safe_text
from .demo import populate

def main(argv=None):
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--db", type=Path, default=Path.home()/"ai/autotuner-results/experiments.sqlite3")
    parser.add_argument("--demo", action="store_true", help="Isolated synthetic replay; never real research")
    parser.add_argument("--demo-state", choices=("active","validation","completed","incomplete","unsafe","interrupted"), default="active")
    parser.add_argument("--plain", action="store_true", help="Read-only standard-library listing")
    parser.add_argument("--theme", choices=("dark","light","contrast"), default="dark")
    parser.add_argument("--ascii", action="store_true", help="ASCII status and selection marks")
    args=parser.parse_args(argv)
    if args.demo:
        with tempfile.TemporaryDirectory(prefix="autoference-synthetic-") as directory:
            path=Path(directory)/"experiments.sqlite3"
            populate(path)
            return run(args,path)
    return run(args,args.db)

def run(args,path):
    records=Records(path)
    if args.plain or not (sys.stdin.isatty() and sys.stdout.isatty()):
        if args.demo:
            print("SIMULATED — no empirical research")
        try:
            rows,more=records.runs()
            print("BaryonOS / Autoference | local sessions (read only)")
            for row in rows:
                print(safe_text(row["id"]),safe_text(row["status"]),safe_text(row["signature"]))
            if more: print("Additional sessions are available in the interactive browser.")
            return 0
        except (OSError,ValueError) as exc:
            print(safe_text(exc),file=sys.stderr)
            return 2
        except Exception as exc:
            import sqlite3
            if not isinstance(exc,sqlite3.Error): raise
            print(safe_text(exc),file=sys.stderr)
            return 2
    try:
        from .app import OrbitaalApp
    except ModuleNotFoundError as exc:
        if exc.name not in {"textual","rich"}: raise
        print("Orbitaal requires the optional dependencies. Install explicitly with: "
              "python -m pip install -r requirements-orbitaal.txt; or use --plain.",file=sys.stderr)
        return 2
    OrbitaalApp(records,Preferences(theme=args.theme,ascii_only=args.ascii),
                demo=args.demo,demo_state=args.demo_state).run()
    return 0

if __name__=="__main__":
    raise SystemExit(main())
