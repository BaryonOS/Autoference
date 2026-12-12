"""Compare trusted, uncompressed Debian tar streams without extracting them.

Development evidence only. Compare exact archive bytes and explain observed
member-level differences without normalizing or publishing package contents.
"""
import argparse
import hashlib
import json
from pathlib import Path
import stat
import tarfile

from tools.essential_package_lifecycle import audit_members, audit_payload

MAX_BYTES = 128 * 1024 * 1024
MAX_MEMBERS = 1024
BLOCK = 1024 * 1024


def digest(stream, limit):
    hashed = hashlib.sha256()
    count = 0
    while True:
        chunk = stream.read(min(BLOCK, limit - count + 1))
        if not chunk:
            return count, hashed.hexdigest()
        count += len(chunk)
        if count > limit:
            raise ValueError("Archive byte limit exceeded")
        hashed.update(chunk)


def scan(path, *, control):
    path = Path(path)
    if not stat.S_ISREG(path.lstat().st_mode):
        raise ValueError("Expected a regular uncompressed tar file")
    with path.open("rb") as stream:
        size = stream.seek(0, 2)
        if not 0 < size <= MAX_BYTES:
            raise ValueError("Archive size outside fixture bounds")
        stream.seek(0)
        observed, raw = digest(stream, MAX_BYTES)
        if observed != size:
            raise ValueError("Archive size changed during observation")
        stream.seek(0)
        with tarfile.open(fileobj=stream, mode="r:") as archive:
            members = []
            total = 0
            for member in archive:
                if len(members) >= MAX_MEMBERS:
                    raise ValueError("Archive member limit exceeded")
                if (member.type not in (tarfile.REGTYPE, tarfile.AREGTYPE, tarfile.DIRTYPE)
                        or member.sparse is not None or not 0 <= member.size <= MAX_BYTES
                        or (member.isdir() and member.size != 0)):
                    raise ValueError("Unsupported archive member type or size")
                total += member.size
                if total > MAX_BYTES:
                    raise ValueError("Archive content limit exceeded")
                members.append(member)
            audit_members(members, control=control)
            records = {}
            for member in members:
                name = member.name.removeprefix("./") or "."
                if name in records:
                    raise ValueError("Duplicate normalized archive member")
                record = {field: getattr(member, field) for field in
                          ("mode", "uid", "gid", "uname", "gname", "mtime", "size")}
                record["type"] = "directory" if member.isdir() else "file"
                # Compare extended headers but do not disclose their values.
                record["pax_headers"] = member.pax_headers
                if member.isfile():
                    with archive.extractfile(member) as content:
                        payload = content.read()
                    if len(payload) != member.size:
                        raise ValueError("Truncated archive member")
                    audit_payload(name, payload)
                    record["sha256"] = hashlib.sha256(payload).hexdigest()
                records[name] = record
        stream.seek(0)
        if digest(stream, MAX_BYTES) != (observed, raw):
            raise ValueError("Archive changed during observation")
    return raw, records


def compare(first, second, *, control=False):
    first_hash, a = scan(first, control=control)
    second_hash, b = scan(second, control=control)
    differences = []
    for name in sorted(a.keys() & b.keys()):
        fields = sorted(field for field in a[name].keys() | b[name].keys()
                        if a[name].get(field) != b[name].get(field))
        if fields:
            differences.append({"member": name, "changed_fields": fields})
    added = sorted(b.keys() - a.keys())
    removed = sorted(a.keys() - b.keys())
    order_equal = list(a) == list(b)
    byte_equal = first_hash == second_hash
    return {"scope": "unsigned-development-archive-diagnostic-v1",
            "archive": "control" if control else "data",
            "first_sha256": first_hash, "second_sha256": second_hash,
            "archive_byte_equal": byte_equal, "member_order_equal": order_equal,
            "added_members": added, "removed_members": removed,
            "changed_members": differences,
            "unexplained_raw_difference": not byte_equal and order_equal
            and not (added or removed or differences)}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("first", type=Path)
    parser.add_argument("second", type=Path)
    parser.add_argument("--control", action="store_true")
    args = parser.parse_args()
    try:
        result = compare(args.first, args.second, control=args.control)
    except (OSError, ValueError, tarfile.TarError) as error:
        parser.exit(1, f"Archive diagnosis failed: {error}\n")
    print(json.dumps(result, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
