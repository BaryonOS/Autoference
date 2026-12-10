"""Development-only Debian rebuild diagnostics on one Linux CI runner."""
import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import time

from tools.essential_package_lifecycle import BINARY
from tools.essential_package_reassembly import inspect, require_linux_user, run_dpkg, snapshot
from tools.essential_package_rebuild_diff import compare as compare_archives
from tools.essential_rebuild_paths import build_flag, section_evidence
from tools.essential_release_manifest import LOCKFILES, file_record

SCHEDULE = (("a", "first"), ("b", "second"), ("b", "first"), ("a", "second"))
FIXED_SCHEDULE = (("a", "first"), ("a", "second"))
ARCHIVES = {"control": "--ctrl-tarfile", "data": "--fsys-tarfile"}
TRIAL_SECONDS = 32 * 60


def compare(first, second):
    a, b = first["executable"], second["executable"]
    left, right = a["sections"], b["sections"]
    common = left.keys() & right.keys()
    content = sorted(name for name in common if left[name]["sha256"] != right[name]["sha256"])
    return {
        "package_equal": first["package"]["sha256"] == second["package"]["sha256"],
        "executable_equal": a["sha256"] == b["sha256"],
        "first_only_sections": sorted(left.keys() - right.keys()),
        "second_only_sections": sorted(right.keys() - left.keys()),
        "different_section_hashes": content,
        "different_section_metadata_only": sorted(
            name for name in common if left[name] != right[name] and name not in content),
    }


def run_trial(repository, runner_temp, *, fixed_path=False):
    require_linux_user()
    revision = subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=repository, text=True, timeout=30).strip()
    epoch = int(subprocess.check_output(
        ["git", "show", "-s", "--format=%ct", revision],
        cwd=repository, text=True, timeout=30))
    if epoch <= 0:
        raise ValueError("Invalid source epoch")

    schedule = FIXED_SCHEDULE if fixed_path else SCHEDULE
    builds = {}
    lockfiles = {}
    deadline = time.monotonic() + TRIAL_SECONDS
    with (
        tempfile.TemporaryDirectory(prefix="essential-checkout-a-", dir=repository.parent) as a,
        tempfile.TemporaryDirectory(prefix="essential-checkout-b-", dir=runner_temp) as b,
        tempfile.TemporaryDirectory(prefix="essential-checkout-target-", dir=runner_temp) as work,
    ):
        locations = {"a": Path(a) / "source", "b": Path(b) / "source"}
        target = Path(work) / "target"
        for path, position in schedule:
            checkout = locations[path]
            print(f"Building checkout {path}, {position} in round", file=sys.stderr, flush=True)
            subprocess.run(
                ["git", "clone", "--quiet", "--no-hardlinks", "--no-checkout", str(repository), str(checkout)],
                check=True, stdout=sys.stderr, timeout=120)
            subprocess.run(
                ["git", "checkout", "--quiet", "--detach", revision],
                cwd=checkout, check=True, stdout=sys.stderr, timeout=120)
            env = dict(os.environ, CARGO_TARGET_DIR=str(target), CARGO_INCREMENTAL="0",
                       CARGO_ENCODED_RUSTFLAGS=build_flag(checkout, os.environ),
                       SOURCE_DATE_EPOCH=str(epoch), TZ="UTC")
            app = checkout / "essential"
            subprocess.run(["npm", "ci", "--ignore-scripts", "--no-audit", "--no-fund"],
                           cwd=app, env=env, check=True, stdout=sys.stderr, timeout=180)
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise ValueError("Debian checkout trial exceeded its time budget")
            subprocess.run(
                ["npm", "run", "tauri", "--", "build", "--ci", "--no-sign",
                 "--config", "src-tauri/tauri.package-dev.conf.json", "--bundles", "deb", "--", "--locked"],
                cwd=app, env=env, check=True, stdout=sys.stderr, timeout=remaining)
            subprocess.run(["git", "diff", "--exit-code", "--", *LOCKFILES],
                           cwd=checkout, check=True, stdout=sys.stderr, timeout=30)
            observed_locks = {name: file_record(checkout / name) for name in LOCKFILES}
            if lockfiles and observed_locks != lockfiles:
                raise ValueError("Lockfile digests differ between crossover builds")
            lockfiles = observed_locks
            packages = list((target / "release" / "bundle" / "deb").glob("*.deb"))
            if len(packages) != 1:
                raise ValueError("Expected one Debian package in the clean target")
            label = f"{path}-{position}"
            with tempfile.TemporaryDirectory(dir=work, prefix="observed-") as observed:
                stage = Path(observed)
                package = stage / "development.deb"
                package_hash = snapshot(packages[0], package)
                inspect(package, stage / "audit", epoch)
                run_dpkg(["--extract", package, stage], epoch)
                executable = stage / BINARY
                if fixed_path:
                    for name, flag in ARCHIVES.items():
                        with (Path(work) / f"{label}-{name}.tar").open("xb") as output:
                            run_dpkg([flag, package], epoch, stdout=output)
                builds[label] = {
                    "package": {"sha256": package_hash, "size_bytes": package.stat().st_size},
                    "executable": section_evidence(executable, file_record(executable)["sha256"]),
                }
            shutil.rmtree(checkout)
            shutil.rmtree(target)
        if fixed_path:
            archives = {
                name: compare_archives(Path(work) / f"a-first-{name}.tar",
                                       Path(work) / f"a-second-{name}.tar",
                                       control=name == "control")
                for name in ARCHIVES
            }
    report = {
        "source_commit": revision,
        "source_date_epoch": epoch,
        "lockfiles": lockfiles,
        "build_sequence": list(builds),
        "builds": builds,
    }
    if fixed_path:
        return {
            **report,
            "scope": "unsigned-development-debian-fixed-path-archives-v1",
            "checkout_locations": {"a": "workspace-parent"},
            "fixed_path_contrast": compare(builds["a-first"], builds["a-second"]),
            "uncompressed_archives": archives,
        }
    return {
        **report,
        "scope": "unsigned-development-debian-checkout-crossover-v1",
        "checkout_locations": {"a": "workspace-parent", "b": "runner-temp"},
        "path_contrasts_at_same_position": {
            position: compare(builds[f"a-{position}"], builds[f"b-{position}"])
            for position in ("first", "second")
        },
        "order_contrasts_at_same_path": {
            path: compare(builds[f"{path}-first"], builds[f"{path}-second"])
            for path in ("a", "b")
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--runner-temp", type=Path, required=True)
    parser.add_argument("--fixed-path", action="store_true",
                        help="Build twice at one path and compare the uncompressed package archives")
    args = parser.parse_args()
    try:
        report = run_trial(Path.cwd(), args.runner_temp.resolve(strict=True), fixed_path=args.fixed_path)
    except (OSError, ValueError, subprocess.SubprocessError):
        parser.exit(1, "Debian checkout trial failed or refused incomplete evidence\n")
    print(json.dumps(report, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
