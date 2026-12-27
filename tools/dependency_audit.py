#!/usr/bin/env python3
"""CI-only advisory scans of explicit public lockfiles and resolved Python packages."""

import argparse
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
LOCKFILES = (
    "native/Cargo.lock",
    "essential/src-tauri/Cargo.lock",
    "essential/package-lock.json",
    "collective/cloudflare/closed/package-lock.json",
)
PIN = re.compile(r"[A-Za-z0-9][A-Za-z0-9_.-]*==[A-Za-z0-9][A-Za-z0-9_.!+\-]*")


def report_failed(result, lock, root):
    """Report every advisory and block on any finding or scanner failure."""
    if result.returncode not in (0, 1):
        print(f"Advisory scanner failed (exit {result.returncode})", file=sys.stderr)
        return True
    try:
        report = json.loads(result.stdout)
        sources = report["results"]
        if not isinstance(sources, list) or len(sources) != 1:
            raise ValueError("Expected one scanned lockfile")
        source = sources[0]
        origin = source["source"]
        path = Path(origin["path"])
        if (origin["type"] != "lockfile" or
                lock.resolve() not in {(root / path).resolve(), (Path("/") / path).resolve()}):
            raise ValueError("Unexpected scanned source")
        packages = source["packages"]
        if not isinstance(packages, list) or not packages:
            raise ValueError("Empty scan")
        if report.get("experimental_generic_findings"):
            raise ValueError("Unclassified scan findings")
        findings = 0
        failed = False
        for row in packages:
            package = row["package"]
            name, version, ecosystem = (package[k] for k in ("name", "version", "ecosystem"))
            if not all(isinstance(v, str) and v for v in (name, version, ecosystem)):
                raise ValueError("Unidentified package")
            vulnerabilities = row.get("vulnerabilities", [])
            if not isinstance(vulnerabilities, list):
                raise ValueError("Invalid advisory inventory")
            if row.get("license_violations") or package.get("deprecated"):
                failed = True
            for advisory in vulnerabilities:
                identifier = advisory["id"]
                if not isinstance(identifier, str) or not identifier:
                    raise ValueError("Missing advisory identity")
                findings += 1
                print(json.dumps({"advisory": identifier, "package": name,
                                  "version": version, "decision": "BLOCK"}))
        print(f"Audited {len(packages)} packages; {findings} advisory record(s).")
        return failed or findings > 0 or result.returncode != 0
    except (ValueError, KeyError, TypeError, AttributeError) as exc:
        # Report only fixed diagnostic codes, not arbitrary scanner data or paths.
        known = {"Expected one scanned lockfile", "Unexpected scanned source",
                 "Empty scan", "Unclassified scan findings", "Unidentified package",
                 "Invalid advisory inventory", "Missing advisory identity"}
        reason = str(exc) if type(exc) is ValueError and str(exc) in known else type(exc).__name__
        print(f"Advisory report refused: {reason}", file=sys.stderr)
        return True


def python_report_failed(result, lock, expected):
    """The pinned scanner's table output reports the resolved input count."""
    # Unlike its Cargo/npm output, Python all-package JSON does not expose
    # a single lockfile source. No advisory exception applies to Python.
    output = (result.stdout or "") + "\n" + (result.stderr or "")
    counts = re.findall(r"^Scanned (.+) file and found (\d+) packages?\s*$",
                        output, re.MULTILINE)
    matched = (len(counts) == 1 and Path(counts[0][0]).resolve() == lock.resolve()
               and int(counts[0][1]) == expected)
    # This is CI-only: the scanner sees only synthetic public package pins.
    # Retain its complete findings, including any nonzero exit.
    if result.stdout:
        print(result.stdout, end="")
    if result.stderr:
        print(result.stderr, end="", file=sys.stderr)
    if not matched:
        print("Python audit inventory count or source mismatch", file=sys.stderr)
    return result.returncode != 0 or not matched


def audit(root, scanner, python_envs, run=subprocess.run):
    root = root.resolve()
    locks = [root / name for name in LOCKFILES]
    for lock in locks:
        if not lock.is_file() or lock.is_symlink() or not lock.resolve().is_relative_to(root):
            raise ValueError("Missing or unsafe audit lockfile")
    if not python_envs:
        raise ValueError("Missing resolved Python environment")
    with tempfile.TemporaryDirectory(prefix=".autoference-dependency-audit-", dir=root) as temp:
        config = Path(temp) / "osv-scanner.toml"
        config.write_text("# No advisory or package suppression.\n", encoding="utf-8")
        python_counts = {}
        for index, python in enumerate(python_envs):
            installed = run([str(python), "-m", "pip", "list", "--format=freeze",
                             "--exclude", "autoference"], cwd=root,
                            capture_output=True, text=True, check=True, timeout=30)
            pins = installed.stdout.splitlines()
            if not pins or any(PIN.fullmatch(pin) is None for pin in pins):
                raise ValueError("Expected resolved package names and versions, not paths or URLs")
            directory = Path(temp) / str(index)
            directory.mkdir()
            requirements = directory / "requirements.txt"
            requirements.write_text("\n".join(sorted(pins)) + "\n", encoding="utf-8")
            locks.append(requirements)
            python_counts[requirements] = len(pins)
        failed = False
        # Independently scan each input: a failed source cannot hide behind another.
        for lock in locks:
            try:
                flags = ([] if lock in python_counts else ["--format=json", "--all-packages"])
                result = run([str(scanner), "scan", "source", f"--config={config}",
                              f"--lockfile={lock}", *flags],
                             cwd=root, timeout=60, check=False, capture_output=True, text=True)
                if lock in python_counts:
                    failed |= python_report_failed(result, lock, python_counts[lock])
                else:
                    failed |= report_failed(result, lock, root)
            except (OSError, subprocess.TimeoutExpired) as exc:
                print(f"Advisory scan did not complete: {type(exc).__name__}", file=sys.stderr)
                failed = True
        return int(failed)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scanner", type=Path, required=True)
    parser.add_argument("--python", type=Path, action="append", required=True)
    args = parser.parse_args()
    try:
        # Keep venv executable paths intact: resolving their symlinks could select
        # the system interpreter rather than the intended isolated environment.
        return audit(ROOT, args.scanner.resolve(strict=True),
                     [p.absolute() for p in args.python])
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        print(f"Dependency audit refused: {type(exc).__name__}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
