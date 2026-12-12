"""Offline checks for accidental disclosure in Git objects. Never print matched data."""
import hashlib
import re
import subprocess
import sys
from pathlib import Path

OID = re.compile(rb"[0-9a-f]{40}")
ZERO = b"0" * 40
LIMIT = 8 * 1024 * 1024
MAIL = re.compile(rb"[\w.+-]{1,64}@[\w.-]{1,253}\.[a-z]{2,}", re.I)
# Exact existing negative tests for network I/O, path chains and a forbidden hostname.
FIXTURES = {
    "7b3af0aac49beb2ba7550b2892becb71eeb1bc2c330ffddc0633c08ed342d3fe",
    "a0446e3e841c6d2da138489508635bdbbe051429ac7fce0db036042aac5b3280",
    "0b64d4836c1f844008b0013f5dafbcbddfb604b2576741d647965b68301857c1",
    "e9b67f43d0ae32a2ef5baddc85833926fa4370c4aba629e3248abec6f8a0d002",
}
RULES = {
    "home path": rb"/(?:home|users|root/\.(?:cargo|cache|config|ssh))/+[^/\s\x00\x22\x27]+",
    "private network": rb"(?<![\d.])(?:10\.\d{1,3}|192\.168|172\.(?:1[6-9]|2\d|3[01]))(?:\.\d{1,3}){2}(?![\d.])",
    "hardware address": rb"\b(?:[a-f0-9]{2}[:-]){5}[a-f0-9]{2}\b",
    "device identity": (
        rb"\bGPU-[0-9a-f]{8}-[0-9a-f-]{27,}|\b(?:hostname|serial_number|machine_id|device_uuid)\s*[:=]\s*[\w.-]{5,}"
        rb"""|\b(?:host[-_]?name|serial[-_]?number|machine[-_]?id|device[-_]?uuid)['"]?\s*[:=]\s*['"]\s*[\w.{}-]"""
    ),
    "credential": (
        rb"-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----|\b(?:gh[pousr]_|github_pat_|sk-(?:proj-)?|hf_)[\w-]{20,}|\bAKIA[A-Z0-9]{16}\b"
        rb"""|\b(?:authorization['"]?\s*[:=]\s*['"]?bearer\s+|(?:api[-_]?key|access[-_]?token)['"]?\s*[:=]\s*['"]?)[\w.+/=-]{20,}"""
    ),
}
PATTERNS = [(name, re.compile(pattern, re.I)) for name, pattern in RULES.items()]
SENSITIVE_FILE = re.compile(rb"(?:^|/)(?:\.env(?:\..*)?|id_rsa|id_ed25519)$|"
                            rb"\.(?:pem|key|p12|pfx|log|gguf|safetensors|sqlite3(?:-wal|-shm)?)$", re.I)


def public_mail(email):
    email = email.lower()
    return email == b"noreply@github.com" or email.endswith((b"@users.noreply.github.com", b".invalid"))


def reason(data):
    raw = data.replace(b"\0", b"")
    normalized = raw.replace(b"\\", b"/")
    for label, pattern in PATTERNS:
        for match in pattern.finditer(normalized):
            # A fixture exemption covers one complete line, never a match
            # that crosses the boundary between two lines.
            if label not in ("private network", "home path", "device identity") or b"\n" in match[0]:
                return label
            start = raw.rfind(b"\n", 0, match.start()) + 1
            end = raw.find(b"\n", match.end())
            line = raw[start:end if end >= 0 else len(raw)]
            if hashlib.sha256(line.strip()).hexdigest() not in FIXTURES:
                return label
    # Historical GitHub messages link its public help desk. Never use it as an identity.
    if b"@" in normalized and any(not public_mail(m[0]) and m[0].lower() != b"support@github.com"
                                  for m in MAIL.finditer(normalized)):
        return "email"
    return None


def check(data):
    issue = reason(data)
    if issue:
        raise Refusal(issue)


class Refusal(Exception):
    pass


def git(*args):
    return subprocess.check_output(["git", "--no-replace-objects", *args],
                                   stderr=subprocess.DEVNULL, timeout=30)


def identity(line):
    address = re.search(rb"<([^<>]+)> \d+ [+-]\d{4}$", line.strip())
    if not address or not public_mail(address[1]):
        raise Refusal("Git email")
    check(line)


def entries(revision=None):
    raw = git("ls-files", "--stage", "-z") if revision is None else git("ls-tree", "-rz", revision)
    for record in raw.split(b"\0"):
        if not record:
            continue
        meta, name = record.split(b"\t", 1)
        mode, second, third = meta.split()
        if mode not in (b"100644", b"100755") or (revision is None and third != b"0"):
            raise Refusal("unsupported Git entry")
        if SENSITIVE_FILE.search(name):
            raise Refusal("private file type")
        check(name)
        yield second if revision is None else third


def scan_blobs(ids):
    # Batch by object ID. Index checks must ignore unstaged working tree content.
    with subprocess.Popen(["git", "--no-replace-objects", "cat-file", "--batch"],
                          stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                          stderr=subprocess.DEVNULL) as reader, reader.stdin, reader.stdout:
        for oid in ids:
            reader.stdin.write(oid + b"\n")
            reader.stdin.flush()
            key, kind, size = reader.stdout.readline().split()
            if key != oid or kind != b"blob" or not 0 <= int(size) <= LIMIT:
                raise Refusal("object type or size")
            data = reader.stdout.read(int(size))
            if len(data) != int(size) or reader.stdout.read(1) != b"\n":
                raise Refusal("incomplete Git object")
            check(data)
        reader.stdin.close()
        if reader.wait(timeout=30):
            raise Refusal("object read")


def outgoing(base, tip):
    if not OID.fullmatch(base):
        raise Refusal("missing publication base")
    if tip == b"HEAD":
        tip = git("rev-parse", "HEAD").strip()
    if not OID.fullmatch(tip):
        raise Refusal("invalid publication target")
    if git("rev-parse", "--is-shallow-repository").strip() != b"false":
        raise Refusal("incomplete Git history")
    # A local tracking branch cannot establish what a different remote has.
    if base != ZERO:
        try:
            git("cat-file", "-e", base + b"^{commit}")
        except subprocess.CalledProcessError:
            base = ZERO
    commits = git("rev-list", tip, *([] if base == ZERO else [b"^" + base])).splitlines()
    for commit in commits or [tip]:
        for line in git("show", "-s", "--format=%ae%n%ce", commit).splitlines():
            if not public_mail(line):
                raise Refusal("Git email")
        check(git("show", "-s", "--format=%an%n%cn%n%B", commit))
        yield from entries(commit)


def pushed():
    for line in sys.stdin.buffer:
        _, tip, ref, base = line.split()
        if tip == ZERO:
            continue
        if not OID.fullmatch(tip):
            raise Refusal("invalid target")
        if ref.startswith(b"refs/tags/"):
            if git("cat-file", "-t", tip).strip() == b"tag":
                tag = git("cat-file", "tag", tip)
                check(tag)
                header = tag.partition(b"\n\n")[0].splitlines()
                if len(header) < 4 or header[1] != b"type commit" or not header[3].startswith(b"tagger "):
                    raise Refusal("tag target or identity")
                identity(header[3])
                tip = header[0].removeprefix(b"object ")
        elif not ref.startswith(b"refs/heads/"):
            raise Refusal("unreviewed ref type")
        check(ref)
        yield from outgoing(base, tip)


def main(args):
    if args == ["index"]:
        for name in ("GIT_AUTHOR_IDENT", "GIT_COMMITTER_IDENT"):
            identity(git("var", name))
        ids = entries()
    elif len(args) == 2 and args[0] == "message":
        check(Path(args[1]).read_bytes())
        return
    elif len(args) == 3 and args[0] == "range":
        ids = outgoing(ZERO if args[1] == "all" else args[1].encode(), args[2].encode())
    elif args == ["push"]:
        ids = pushed()
    else:
        raise Refusal("invalid invocation")
    scan_blobs(set(ids))


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
    except Refusal as exc:
        sys.exit("Publication refused: " + str(exc))
    except (OSError, ValueError, subprocess.SubprocessError):
        sys.exit("Publication refused: incomplete local evidence")
