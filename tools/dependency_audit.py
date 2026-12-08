#!/usr/bin/env python3
"""CI-only advisory scans of explicit public lockfiles and resolved Python packages."""

import argparse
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


def audit(root, scanner, python_envs, run=subprocess.run):
    root = root.resolve()
    locks = [root / name for name in LOCKFILES]
    for lock in locks:
        if not lock.is_file() or lock.is_symlink() or not lock.resolve().is_relative_to(root):
            raise ValueError("Missing or unsafe audit lockfile")
    if not python_envs:
        raise ValueError("Missing resolved Python environment")
    with tempfile.TemporaryDirectory(prefix="autoference-dependency-audit-") as temp:
        config = Path(temp) / "osv-scanner.toml"
        config.write_text("# No advisory or package suppression.\n", encoding="utf-8")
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
        failed = False
        # Independently scan each input: a failed source cannot hide behind another.
        for lock in locks:
            try:
                result = run([str(scanner), "scan", "source", f"--config={config}",
                              f"--lockfile={lock}"], cwd=root, timeout=60, check=False)
                failed |= result.returncode != 0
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
