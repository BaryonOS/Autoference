"""Bounded checkout-path remapping and executable diagnostics for Linux CI.

No application runtime dependency. Inspect trusted build outputs without running
or rewriting them, and report counts rather than actual filesystem paths.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import struct

REMAPPED = "/autoference-source"
MAX_BINARY = 64 * 1024 * 1024
MAX_SECTIONS = 256
MAX_DISPLAYED_SECTION_NAME = 80
MAX_SECTION_NAME_TABLE = 1024 * 1024
SECTION_HEADER = struct.Struct("<IIQQQQIIQQ")
SHT_STRTAB = 3
SHT_NOBITS = 8
AMBIENT_FLAGS = ("RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_RUSTFLAGS",
                 "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS")


def checked_prefix(root):
    value = str(root)
    if (not root.is_absolute() or root == root.parent or ".." in root.parts or not value.isascii()
            or any(ord(char) < 32 or ord(char) == 127 for char in value)
            or "=" in value or value == REMAPPED or value.startswith(REMAPPED + "/")):
        raise ValueError("Unsupported checkout directory")
    return value


def checkout_root(path):
    root = Path(path)
    if not root.is_absolute():
        raise ValueError("Expected an absolute checkout directory")
    root = root.resolve(strict=True)
    if not root.is_dir():
        raise ValueError("Unsupported checkout directory")
    return checked_prefix(root)


def remap_flag(path):
    # One argument for CARGO_ENCODED_RUSTFLAGS, including spaces in the prefix.
    return f"--remap-path-prefix={checkout_root(path)}={REMAPPED}"


def build_flag(path, environ):
    # Cargo chooses one flag source by precedence. Never silently replace an
    # already specified compiler flag source in this controlled CI trial.
    if any(name in environ for name in AMBIENT_FLAGS):
        raise ValueError("Ambient Rust compiler flags are not supported in this trial")
    checkout = remap_flag(path)
    if "CARGO_HOME" in environ:
        cargo = environ["CARGO_HOME"]
    elif "HOME" in environ:
        cargo = Path(environ["HOME"]) / ".cargo"
    else:
        return checkout
    configured = checked_prefix(Path(cargo))
    try:
        resolved = checkout_root(cargo)
    except (OSError, RuntimeError):
        raise ValueError("Cargo home must resolve to an existing directory") from None
    if resolved == checkout_root(path):
        raise ValueError("Cargo home must differ from the checkout")
    # Rust can see either spelling. Keep the specific checkout mapping last.
    flags = [f"--remap-path-prefix={prefix}=/autoference-cargo"
             for prefix in dict.fromkeys((configured, resolved))]
    return "\x1f".join([*flags, checkout])


def read_executable(path):
    path = Path(path)
    if not stat.S_ISREG(path.lstat().st_mode):
        raise ValueError("Expected a regular executable build output")
    with path.open("rb") as stream:
        data = stream.read(MAX_BINARY + 1)
    # This is a scope check, not a complete ELF parser or runtime validation.
    if (not 64 <= len(data) <= MAX_BINARY or data[:7] != b"\x7fELF\x02\x01\x01"
            or int.from_bytes(data[18:20], "little") != 62):
        raise ValueError("Expected bounded ELF64 little-endian x86-64 output")
    return data


def observe(path, prefixes):
    data = read_executable(path)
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


def section_evidence(path, expected_sha256):
    data = read_executable(path)
    digest = hashlib.sha256(data).hexdigest()
    if digest != expected_sha256.lower():
        raise ValueError("Executable does not match the recorded rebuild digest")

    object_type = struct.unpack_from("<H", data, 16)[0]
    table_offset = struct.unpack_from("<Q", data, 40)[0]
    header_size, count, names_index = struct.unpack_from("<HHH", data, 58)
    if (object_type not in (2, 3) or header_size != SECTION_HEADER.size
            or not 1 < count <= MAX_SECTIONS or not 0 < names_index < count
            or table_offset < 64 or table_offset + count * header_size > len(data)):
        raise ValueError("Unsupported or incomplete ELF section table")

    headers = [
        SECTION_HEADER.unpack_from(data, table_offset + index * header_size)
        for index in range(count)
    ]
    _, names_type, _, _, names_start, names_size, *_ = headers[names_index]
    names_end = names_start + names_size
    if (names_type != SHT_STRTAB or not 0 < names_size <= MAX_SECTION_NAME_TABLE
            or names_end > len(data) or data[names_start] != 0 or data[names_end - 1] != 0):
        raise ValueError("Invalid ELF section name table")

    spans = sorted((offset, offset + size) for _, kind, _, _, offset, size, *_ in headers[1:]
                   if kind not in (0, SHT_NOBITS) and size)
    previous_end = 0
    for start, end in spans:
        if start < previous_end or end > len(data):
            raise ValueError("Overlapping or out-of-range ELF section bytes")
        previous_end = end

    sections = {}
    occurrences = {}
    view = memoryview(data)
    for name_offset, kind, _, address, offset, size, *_ in headers[1:]:
        if kind == 0:
            continue
        start = names_start + name_offset
        end = data.find(b"\0", start, names_end)
        if end < 0:
            raise ValueError("Invalid ELF section name")
        raw_name = data[start:end]
        # Keep names within the public metadata boundary while still hashing
        # sections with long names, nonportable names or no name.
        if not raw_name:
            name = "@unnamed"
        elif len(raw_name) <= MAX_DISPLAYED_SECTION_NAME and re.fullmatch(rb"[A-Za-z0-9_.$+-]+", raw_name):
            name = raw_name.decode("ascii")
        else:
            name = "@" + hashlib.sha256(raw_name).hexdigest()
        ordinal = occurrences.get(name, 0) + 1
        occurrences[name] = ordinal
        # The input name pattern excludes "#", so ordinal keys cannot collide
        # with real section names. Match repeated names in section-table order.
        key = name if ordinal == 1 else f"{name}#{ordinal}"
        file_backed = kind != SHT_NOBITS
        if file_backed and offset + size > len(data):
            raise ValueError("Out-of-range ELF section bytes")
        sections[key] = {
            "type": kind, "address": address, "offset": offset if file_backed else None,
            "size_bytes": size,
            "sha256": hashlib.sha256(view[offset:offset + size]).hexdigest() if file_backed else None,
        }
    return {"sha256": digest, "size_bytes": len(data), "sections": sections}


def compare_sections(first, second, first_sha256, second_sha256):
    return {"scope": "unsigned-development-executable-sections-v1",
            "first": section_evidence(first, first_sha256),
            "second": section_evidence(second, second_sha256)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    flag = commands.add_parser("flag")
    flag.add_argument("root", type=Path)
    probe = commands.add_parser("compare")
    for name in ("first", "second", "first_root", "second_root"):
        probe.add_argument(name, type=Path)
    sections = commands.add_parser("sections")
    for name in ("first", "second"):
        sections.add_argument(name, type=Path)
    for name in ("first_sha256", "second_sha256"):
        sections.add_argument(name)
    args = parser.parse_args()
    try:
        if args.command == "flag":
            print(build_flag(args.root, os.environ))
            return
        if args.command == "compare":
            report = compare(args.first, args.second, args.first_root, args.second_root)
        else:
            report = compare_sections(args.first, args.second, args.first_sha256, args.second_sha256)
        print(json.dumps(report, indent=2, sort_keys=True))
    except (OSError, ValueError):
        # Avoid publishing local filesystem names from OS errors.
        parser.exit(1, "Release build-path probe refused an invalid or unavailable input\n")


if __name__ == "__main__":
    main()
