"""Deterministic unsigned development package evidence; not an update verifier.

This CI/developer tool operates on explicitly selected, trusted build outputs.
It is not shipped with Essential and does not sign, install, or publish anything.
"""
import argparse
import hashlib
import json
from pathlib import Path
import re
import stat

LOCKFILES = (
    "essential/package-lock.json",
    "essential/src-tauri/Cargo.lock",
    "native/Cargo.lock",
)
TARGET = "x86_64-unknown-linux-gnu"
SCHEMA = "autoference-essential-development-package-v1"


def file_record(path: Path) -> dict:
    if not stat.S_ISREG(path.lstat().st_mode):
        raise ValueError("Expected a regular file, not a link or directory")
    digest = hashlib.sha256()
    size = 0
    with path.open("rb") as stream:
        while chunk := stream.read(1024 * 1024):
            digest.update(chunk)
            size += len(chunk)
    if path.stat().st_size != size:
        raise ValueError("File size changed during observation")
    return {"size_bytes": size, "sha256": digest.hexdigest()}


def build_manifest(root: Path, artifact: Path, source_commit: str, target: str) -> dict:
    if re.fullmatch(r"[0-9a-f]{40}", source_commit) is None:
        raise ValueError("Expected a complete lowercase source commit SHA")
    if target != TARGET:
        raise ValueError("Unsupported development manifest target")
    if re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9 ._+-]{0,199}\.deb", artifact.name) is None:
        raise ValueError("Expected a safe Debian package basename")
    package = file_record(artifact)
    if package["size_bytes"] == 0:
        raise ValueError("Empty package")
    return {
        "schema": SCHEMA,
        "channel": "unsigned-development",
        "source_commit": source_commit,
        "target": target,
        "artifact": {"name": artifact.name, **package},
        "lockfiles": [
            {"path": relative, **file_record(root / relative)}
            for relative in LOCKFILES
        ],
    }


def manifest_bytes(manifest: dict) -> bytes:
    return (json.dumps(manifest, sort_keys=True, indent=2, ensure_ascii=True) + "\n").encode("ascii")


def checksum_bytes(manifest: dict) -> bytes:
    artifact = manifest["artifact"]
    return f'{artifact["sha256"]}  {artifact["name"]}\n'.encode("ascii")


def verify_manifest(expected: Path, observed: dict) -> None:
    canonical = manifest_bytes(observed)
    with expected.open("rb") as stream:
        # Exact byte equality also rejects trailing bytes, alternate representations,
        # missing fields and metadata changes. It does NOT authenticate the source.
        if stream.read(len(canonical) + 1) != canonical:
            raise ValueError("Package or build-input manifest mismatch")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--artifact", type=Path, required=True)
    parser.add_argument("--source-commit", required=True)
    parser.add_argument("--target", required=True)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--checksum", action="store_true")
    mode.add_argument("--verify", type=Path)
    args = parser.parse_args()
    try:
        observed = build_manifest(args.root, args.artifact, args.source_commit, args.target)
        if args.verify is not None:
            verify_manifest(args.verify, observed)
            print("Unsigned development manifest matches observed bytes")
        else:
            import sys
            sys.stdout.buffer.write(checksum_bytes(observed) if args.checksum else manifest_bytes(observed))
    except (OSError, ValueError) as error:
        parser.exit(1, f"Development manifest failed: {error}\n")


if __name__ == "__main__":
    main()
