#!/usr/bin/env python3
"""CI-only advisory scans of explicit public lockfiles and resolved Python packages."""

import argparse
import datetime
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
    """Report every finding; only a specific reviewed INFO notice is nonblocking."""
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
                # Issue 73: RustSec explicitly classifies this as unmaintained,
                # not an exploitable vulnerability. No scanner-side suppression.
                # Any changed package, version, severity, alias or classification
                # fails closed, and release risk remains independently gated.
                affected = advisory.get("affected", [])
                known_info = (
                    lock == root / "essential/src-tauri/Cargo.lock"
                    and (name, version, ecosystem) == ("chrono", "0.4.45", "crates.io")
                    and identifier == "RUSTSEC-2026-0543"
                    and not advisory.get("severity") and not advisory.get("aliases")
                    and advisory.get("database_specific", {}).get("cvss") is None
                    and len(affected) == 1
                    and affected[0]["package"]["name"] == name
                    and affected[0]["package"]["ecosystem"] == ecosystem
                    and not affected[0].get("severity")
                    and affected[0]["database_specific"]["informational"] == "unmaintained"
                    and affected[0]["database_specific"].get("cvss") is None
                    and not affected[0]["database_specific"].get("categories")
                    and all(group["ids"] == [identifier] for group in row.get("groups", []))
                )
                print(json.dumps({"advisory": identifier, "package": name,
                                  "version": version,
                                  "decision": "INFO: unmaintained; release review issue #73"
                                  if known_info else "BLOCK"}))
                failed |= not known_info
        print(f"Audited {len(packages)} packages; {findings} advisory record(s).")
        # A nonzero vulnerability exit must have findings, and a clean exit
        # must not conceal reported findings.
        return failed or ((result.returncode == 1) != (findings > 0))
    except (ValueError, KeyError, TypeError, AttributeError) as exc:
        # Report only fixed diagnostic codes, not arbitrary scanner data or paths.
        known = {"Expected one scanned lockfile", "Unexpected scanned source",
                 "Empty scan", "Unclassified scan findings", "Unidentified package",
                 "Invalid advisory inventory", "Missing advisory identity"}
        reason = str(exc) if type(exc) is ValueError and str(exc) in known else type(exc).__name__
        print(f"Advisory report refused: {reason}", file=sys.stderr)
        return True


# Issue 388: dated maintainer review records, not scanner-side suppression.
# Each binds one package, version and advisory and fails closed after its date.
PYTHON_REVIEWED = {
    ("pillow", "13.0.0", "GHSA-rr9w-vmjp-9cg9"): datetime.date(2027, 1, 16),
}


def python_findings_reviewed(detail, today):
    """True only if every JSON finding is an exact, unexpired review record."""
    try:
        sources = json.loads(detail.stdout)["results"]
        if detail.returncode != 1 or not isinstance(sources, list) or len(sources) != 1:
            return False
        findings = 0
        for row in sources[0]["packages"]:
            package = row["package"]
            if package["ecosystem"] != "PyPI":
                return False
            for advisory in row.get("vulnerabilities", []):
                key = (package["name"].lower(), package["version"], advisory["id"])
                until = PYTHON_REVIEWED.get(key)
                if until is None or today > until:
                    return False
                findings += 1
                print(json.dumps({"advisory": key[2], "package": key[0], "version": key[1],
                                  "decision": f"REVIEWED until {until}; issue #388"}))
        return findings > 0
    except (ValueError, KeyError, TypeError, AttributeError):
        return False


def python_report_failed(result, lock, expected, reviewed=False):
    """The pinned scanner's table output reports the resolved input count."""
    # Unlike its Cargo/npm output, Python all-package JSON does not expose
    # a single lockfile source. Exit 1 passes only with reviewed findings.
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
    return result.returncode not in ((0, 1) if reviewed else (0,)) or not matched


def audit(root, scanner, python_envs, run=subprocess.run, today=None):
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
                    reviewed = result.returncode == 1 and python_findings_reviewed(
                        run([str(scanner), "scan", "source", f"--config={config}",
                             f"--lockfile={lock}", "--format=json"],
                            cwd=root, timeout=60, check=False, capture_output=True, text=True),
                        today or datetime.datetime.now(datetime.timezone.utc).date())
                    failed |= python_report_failed(result, lock, python_counts[lock], reviewed)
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
