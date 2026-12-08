"""Bounded checkout-path remapping and executable diagnostics for Linux CI.

No application runtime dependency. Inspect trusted build outputs without running
or rewriting them, and report counts rather than actual filesystem paths.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import stat

REMAPPED = "/autoference-source"
MAX_BINARY = 64 * 1024 * 1024
AMBIENT_FLAGS = ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_RUSTFLAGS",
                 "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS")


def checkout_root(path):
    root = Path(path)
    if not root.is_absolute():
        raise ValueError("Expected an absolute checkout directory")
    root = root.resolve(strict=True)
    value = str(root)
    if (root == root.parent or not root.is_dir() or not value.isascii()
            or any(ord(char) < 32 or ord(char) == 127 for char in value)
            or "=" in value or value == REMAPPED or value.startswith(REMAPPED + "/")):
        raise ValueError("Unsupported checkout directory")
    return value


def remap_flag(path):
    # One argument for CARGO_ENCODED_RUSTFLAGS, including spaces in the prefix.
    return f"--remap-path-prefix={checkout_root(path)}={REMAPPED}"


def build_flag(path, environ):
    # Cargo chooses one flag source by precedence. Never silently replace an
    # already specified compiler flag source in this controlled CI trial.
    if any(name in environ for name in AMBIENT_FLAGS):
        raise ValueError("Ambient Rust compiler flags are not supported in this trial")
    return remap_flag(path)


def observe(path, prefixes):
    path = Path(path)
    if not stat.S_ISREG(path.lstat().st_mode):
        raise ValueError("Expected a regular executable build output")
    with path.open("rb") as stream:
        data = stream.read(MAX_BINARY + 1)
    # This is a scope check, not a complete ELF parser or runtime validation.
    if (not 64 <= len(data) <= MAX_BINARY or data[:7] != b"\x7fELF\x02\x01\x01"
            or int.from_bytes(data[18:20], "little") != 62):
        raise ValueError("Expected bounded ELF64 little-endian x86-64 output")
    return {"sha256": hashlib.sha256(data).hexdigest(), "size_bytes": len(data),
            "path_prefix_occurrences": {
                label: data.count((prefix + "/").encode("ascii"))
                for label, prefix in prefixes.items()
            }}


def compare(first, second, first_root, second_root):
    a, b = checkout_root(first_root), checkout_root(second_root)
    if a == b or a.startswith(b + "/") or b.startswith(a + "/"):
        raise ValueError("Expected disjoint independent checkout directories")
    prefixes = {"first_checkout": a, "second_checkout": b, "remapped": REMAPPED}
    return {"scope": "unsigned-development-executable-path-probe-v1",
            "first": observe(first, prefixes), "second": observe(second, prefixes)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    flag = commands.add_parser("flag")
    flag.add_argument("root", type=Path)
    probe = commands.add_parser("compare")
    for name in ("first", "second", "first_root", "second_root"):
        probe.add_argument(name, type=Path)
    args = parser.parse_args()
    try:
        if args.command == "flag":
            print(build_flag(args.root, os.environ))
        else:
            print(json.dumps(compare(args.first, args.second, args.first_root, args.second_root),
                             indent=2, sort_keys=True))
    except (OSError, ValueError):
        # Avoid publishing local filesystem names from OS errors.
        parser.exit(1, "Release build-path probe refused an invalid or unavailable input\n")


if __name__ == "__main__":
    main()
