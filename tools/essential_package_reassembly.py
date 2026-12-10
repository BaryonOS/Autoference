"""Prospective Debian packaging-only reproducibility trial on trusted CI outputs.

Keep the original packages untouched. Reassemble separate temporary candidates
with fixed timestamps, then verify their audited payloads and private lifecycle.
Neither candidate is published, installed on the host, or executed.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import stat
import subprocess
import sys
import tarfile
import tempfile

from tools.essential_package_lifecycle import PACKAGE, exercise
from tools.essential_package_rebuild_diff import MAX_BYTES, digest, scan

MAX_PACKAGE = 64 * 1024 * 1024
DPKG = "/usr/bin/dpkg-deb"


def require_linux_user():
    if sys.platform != "linux" or os.geteuid() == 0:
        raise ValueError("Requires an unprivileged Linux fixture user")


def snapshot(source, target):
    # These are trusted, caller-selected build outputs, not arbitrary uploads.
    fd = os.open(source, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    try:
        before = os.fstat(fd)
        if not stat.S_ISREG(before.st_mode) or not 0 < before.st_size <= MAX_PACKAGE:
            raise ValueError("Expected a bounded regular package")
        with os.fdopen(fd, "rb", closefd=False) as stream:
            data = stream.read(MAX_PACKAGE + 1)
        after = os.fstat(fd)
        if (len(data) != before.st_size
                or (before.st_size, before.st_mtime_ns, before.st_ctime_ns)
                != (after.st_size, after.st_mtime_ns, after.st_ctime_ns)):
            raise ValueError("Package changed during observation")
    finally:
        os.close(fd)
    with target.open("xb") as output:
        output.write(data)
    return hashlib.sha256(data).hexdigest()


def run_dpkg(args, epoch, *, stdout=subprocess.DEVNULL):
    # Single-threaded CI fixture. Limit decompressed tar output and each child
    # file, with an independent timeout and a narrow environment.
    import resource

    def limit_file():
        soft, hard = resource.getrlimit(resource.RLIMIT_FSIZE)
        cap = min([MAX_BYTES] + [n for n in (soft, hard) if n != resource.RLIM_INFINITY])
        resource.setrlimit(resource.RLIMIT_FSIZE, (cap, cap))

    return subprocess.run([DPKG, *map(str, args)], check=True, stdout=stdout,
                          stderr=subprocess.DEVNULL, timeout=30, umask=0o022,
                          env={"PATH": "/usr/bin:/bin", "LC_ALL": "C", "TZ": "UTC",
                               "SOURCE_DATE_EPOCH": str(epoch)}, preexec_fn=limit_file)


def semantic_members(records):
    result = {}
    for name, row in records.items():
        if row["uid"] != 0 or row["gid"] != 0 or row["pax_headers"] or row["mode"] & ~0o777:
            raise ValueError("Unsupported ownership, mode or extended archive metadata")
        if name == ".":
            if row["type"] != "directory":
                raise ValueError("Invalid archive root")
            continue  # dpkg may add a root directory header during assembly.
        result[name] = {field: row.get(field) for field in ("type", "mode", "size", "sha256")}
    return result


def inspect(package, directory, epoch):
    directory.mkdir()
    hashes, inventory, timestamps = {}, {}, []
    for name, flag, control in (("control", "--ctrl-tarfile", True), ("data", "--fsys-tarfile", False)):
        tar = directory / (name + ".tar")
        with tar.open("xb") as output:
            run_dpkg([flag, package], epoch, stdout=output)
        hashes[name], records = scan(tar, control=control)
        inventory[name] = semantic_members(records)
        timestamps.extend(row["mtime"] for row in records.values())
        tar.unlink()
    for field, expected in (("Package", PACKAGE), ("Architecture", "amd64")):
        observed = run_dpkg(["--field", package, field], epoch, stdout=subprocess.PIPE).stdout
        if observed.strip() != expected.encode("ascii"):
            raise ValueError("Unexpected Debian package identity")
    if not stat.S_ISREG(package.lstat().st_mode):
        raise ValueError("Expected regular package")
    with package.open("rb") as stream:
        size, hashes["package"] = digest(stream, MAX_PACKAGE)
    if size == 0:
        raise ValueError("Empty package")
    return hashes, inventory, timestamps


def set_stage_times(root, epoch):
    # The source tar streams have already passed the existing layout audit.
    # Only the fresh private extraction tree can be changed.
    for directory, subdirs, files in os.walk(root, topdown=False, followlinks=False):
        for path in [Path(directory) / n for n in (*subdirs, *files)] + [Path(directory)]:
            meta = path.lstat()
            if not (stat.S_ISDIR(meta.st_mode) or stat.S_ISREG(meta.st_mode)):
                raise ValueError("Unexpected staged file type")
            os.utime(path, (epoch, epoch), follow_symlinks=False)


def reassemble(source, root, epoch):
    root.mkdir()
    original = root / "original.deb"
    original_sha = snapshot(source, original)
    before_hash, before_inventory, _ = inspect(original, root / "before", epoch)
    if before_hash["package"] != original_sha:
        raise ValueError("Original snapshot changed")
    stage = root / "stage"
    run_dpkg(["--raw-extract", original, stage], epoch)
    set_stage_times(stage, epoch)
    candidate = root / "candidate.deb"
    run_dpkg(["--root-owner-group", "--deb-format=2.0", "--uniform-compression",
              "-Zgzip", "-z9", "--threads-max=1",
              "--build", stage, candidate], epoch)
    after_hash, after_inventory, timestamps = inspect(candidate, root / "after", epoch)
    if after_inventory != before_inventory:
        raise ValueError("Reassembly changed control or payload semantics")
    if not timestamps or any(value != epoch for value in timestamps):
        raise ValueError("Reassembled archive timestamps differ from the selected epoch")
    exercise(candidate)
    return {"original": before_hash, "candidate": after_hash,
            "audited_members_preserved": True, "candidate_timestamps_match": True,
            "isolated_lifecycle_passed": True}


def compare(first, second, epoch):
    require_linux_user()
    if type(epoch) is not int or not 0 < epoch <= 2**32 - 1:
        raise ValueError("Invalid fixture source epoch")
    with tempfile.TemporaryDirectory(prefix="essential-package-reassembly-") as temporary:
        root = Path(temporary)
        a = reassemble(Path(first), root / "first", epoch)
        b = reassemble(Path(second), root / "second", epoch)
    return {"scope": "unsigned-development-packaging-only-reassembly-v1",
            "source_date_epoch": epoch, "assembly": "dpkg-deb-format2-gzip9-single-thread-root-owner",
            "first": a, "second": b,
            "original_package_byte_equal": a["original"]["package"] == b["original"]["package"],
            "candidate_package_byte_equal": a["candidate"]["package"] == b["candidate"]["package"]}



def bind_rebuild_report(report, rebuild):
    """Refuse inconsistent evidence from the original independent rebuild."""
    if rebuild.get("scope") != "same-runner-clean-directory-development-rebuild":
        raise ValueError("Unexpected original rebuild report scope")
    source = rebuild.get("source_commit")
    if (not isinstance(source, str) or len(source) != 40
            or any(char not in "0123456789abcdef" for char in source)):
        raise ValueError("Invalid original rebuild source")
    for original_name, rebuild_name in (("package", "package"),
                                         ("control", "control_tar"),
                                         ("data", "data_tar")):
        pair = rebuild["components"][rebuild_name]
        a, b = (report[side]["original"][original_name] for side in ("first", "second"))
        if (pair["first_sha256"] != a or pair["second_sha256"] != b
                or pair["equal"] is not (a == b)):
            raise ValueError("Reassembly originals do not bind to raw rebuild digests")
    if rebuild["package_byte_equal"] is not report["original_package_byte_equal"]:
        raise ValueError("Original package equality disagrees")
    return {**report, "source_commit": source}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("first", type=Path)
    parser.add_argument("second", type=Path)
    parser.add_argument("--epoch", type=int, required=True)
    parser.add_argument("--rebuild-report", type=Path)
    args = parser.parse_args()
    try:
        report = compare(args.first, args.second, args.epoch)
        if args.rebuild_report is not None:
            with args.rebuild_report.open("rb") as stream:
                raw = stream.read(65537)
            if len(raw) > 65536:
                raise ValueError("Original rebuild report exceeds fixture limit")
            report = bind_rebuild_report(report, json.loads(raw))
        print(json.dumps(report, indent=2, sort_keys=True))
    except (OSError, ValueError, KeyError, TypeError, AttributeError, subprocess.SubprocessError, tarfile.TarError):
        parser.exit(1, "Isolated package reassembly failed or refused its inputs\n")


if __name__ == "__main__":
    main()
