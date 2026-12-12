"""Software-only, unprivileged Debian package unpack/remove preservation probe.

Use only trusted development build outputs. Do not configure dependencies, run
package executables, invoke maintainer scripts, or touch the host package DB.
"""
import argparse
import hashlib
import io
import os
from pathlib import Path, PurePosixPath
import stat
import shutil
import subprocess
import tarfile
import tempfile

PACKAGE = "autoference-essential"
BINARY = "usr/bin/autoference-essential"
APP_PREFIXES = (
    "usr/lib/autoference-essential/",
    "usr/lib/Autoference Essential/",
    "usr/share/autoference-essential/",
    "usr/share/Autoference Essential/",
    "usr/share/doc/autoference-essential/",
)
APP_NAMES = ("autoference-essential", "Autoference Essential")
SENTINELS = (
    "home/fixture/ai/autotuner-results/experiments.sqlite3",
    "home/fixture/.ollama/models/blobs/synthetic-model",
    "home/fixture/.cache/huggingface/hub/synthetic-model",
    "home/fixture/.local/share/org.baryonos.autoference/preferences.sqlite3",
    "home/fixture/unrelated.txt",
)


def approved_file(name):
    if name == BINARY or name.startswith(APP_PREFIXES):
        return True
    path = PurePosixPath(name)
    if path.parent.as_posix() == "usr/share/applications":
        return path.suffix == ".desktop" and path.stem in APP_NAMES
    return (name.startswith("usr/share/icons/hicolor/")
            and path.stem in APP_NAMES and path.suffix in (".png", ".svg", ".xpm"))


def audit_members(members, *, control=False):
    files = set()
    dirs = set()
    for entry, member in enumerate(members, 1):
        # A pinned file digest authenticates only the payload, never its archive headers.
        audit_payload("metadata", repr((member.name, member.uname, member.gname, member.pax_headers)).encode())
        name = member.name.removeprefix("./")
        if member.mode & 0o6022 or not (member.isfile() or member.isdir()):
            raise ValueError("Privileged, writable or nonregular package archive member")
        if name in ("", ".") and member.isdir():
            continue
        if (not name or any(part in ("", ".", "..") for part in name.split("/"))
                or "\\" in name or any(not 32 <= ord(char) <= 126 for char in name)):
            raise ValueError("Unsafe package archive path")
        if name in files or name in dirs:
            raise ValueError("Duplicate package archive path")
        if member.isdir():
            dirs.add(name)
        else:
            if control:
                if name not in ("control", "md5sums"):
                    raise ValueError("Unexpected control file or maintainer script")
            elif not approved_file(name):
                raise ValueError(f"Unexpected installation file at archive entry {entry}")
            files.add(name)
    if control:
        if dirs or "control" not in files:
            raise ValueError("Unexpected control archive layout")
    else:
        if BINARY not in files:
            raise ValueError("Application executable missing")
        parents = {parent.as_posix() for name in files for parent in PurePosixPath(name).parents}
        if not dirs <= parents:
            raise ValueError("Unexpected installation directory")
    return files


def command(args, env=None):
    return subprocess.run(args, check=True, stdout=subprocess.PIPE,
                          stderr=subprocess.PIPE, env=env, timeout=30).stdout


BLOCK = 1024 * 1024
PRIVATE_PREFIXES = (b"/home/", b"/users/", b"/root/.cargo/")


def digest(stream, limit, *, member_name=None):
    """Hash a bounded stream and check member contents without exposing paths."""
    hashed = hashlib.sha256()
    count = 0
    tail = b""
    matched = False
    while True:
        chunk = stream.read(min(BLOCK, limit - count + 1))
        if not chunk:
            break
        count += len(chunk)
        if count > limit:
            raise ValueError("Archive byte limit exceeded")
        hashed.update(chunk)
        if member_name is not None and not matched:
            # Normalize both UTF-16 byte orders before carrying the prefix overlap.
            data = tail + chunk.replace(b"\0", b"").lower().replace(b"\\", b"/")
            matched = any(prefix in data for prefix in PRIVATE_PREFIXES)
            tail = data[-max(map(len, PRIVATE_PREFIXES)):]
    checksum = hashed.hexdigest()
    if member_name is not None:
        if count != limit:
            raise ValueError("Truncated archive member")
        # This pinned Tauri media plugin embeds its upstream hosted runner Cargo path.
        if matched and not (member_name.endswith("/libgsttauriasset.so") and checksum ==
                            "7e94585bd146e20022df4fee574f10967840bae9ded3b5099a13b182cdb0d2f8"):
            raise ValueError("Private build path in package")
    return count, checksum


def audit_payload(name, content):
    digest(io.BytesIO(content), len(content), member_name=name)


def audit_deb(package):
    if not stat.S_ISREG(package.lstat().st_mode):
        raise ValueError("Expected a regular Debian build output")
    for field, expected in (("Package", PACKAGE), ("Architecture", "amd64")):
        value = command(["dpkg-deb", "--field", str(package), field]).decode().strip()
        if value != expected:
            raise ValueError("Unexpected Debian package " + field)
    control = command(["dpkg-deb", "--ctrl-tarfile", str(package)])
    data = command(["dpkg-deb", "--fsys-tarfile", str(package)])
    for payload, is_control in ((control, True), (data, False)):
        with tarfile.open(fileobj=io.BytesIO(payload), mode="r:") as archive:
            files = audit_members(archive, control=is_control)
            for entry in archive.getmembers():
                if entry.isfile():
                    with archive.extractfile(entry) as stream:
                        digest(stream, entry.size, member_name=entry.name)
    return files


def exercise(package):
    if not hasattr(os, "geteuid") or os.geteuid() == 0:
        raise ValueError("Run this fixture as an unprivileged Linux user")
    package = package.absolute()
    if not stat.S_ISREG(package.lstat().st_mode):
        raise ValueError("Expected a regular Debian build output")
    with tempfile.TemporaryDirectory(prefix="essential-package-lifecycle-") as temporary:
        root = Path(temporary)
        snapshot = root / "development-package.deb"
        shutil.copyfile(package, snapshot)
        snapshot.chmod(0o400)
        files = audit_deb(snapshot)
        db = root / "var/lib/dpkg"
        db.mkdir(parents=True)
        (db / "status").touch()
        log = root / "var/log/dpkg.log"
        log.parent.mkdir(parents=True)
        sentinels = {}
        for name in SENTINELS:
            path = root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            data = ("synthetic fixture: " + name).encode("ascii")
            path.write_bytes(data)
            path.chmod(0o600)
            sentinels[path] = data
        env = {"PATH": "/usr/sbin:/usr/bin:/sbin:/bin", "LC_ALL": "C",
               "HOME": str(root / "home/fixture")}
        dpkg = ["/usr/bin/dpkg", "--root=" + str(root), "--log=" + str(log),
                "--force-not-root", "--no-triggers"]
        for action in ("--remove", "--purge"):
            command(dpkg + ["--unpack", str(snapshot)], env)
            status = command(["/usr/bin/dpkg-query", "--admindir=" + str(db),
                              "--showformat=${db:Status-Status}", "--show", PACKAGE], env)
            if status != b"unpacked" or not (root / BINARY).is_file():
                raise ValueError("Expected isolated unpacked package")
            command(dpkg + [action, PACKAGE], env)
            if any((root / name).exists() for name in files):
                raise ValueError("Package-owned files remain after removal")
            for path, data in sentinels.items():
                if (not stat.S_ISREG(path.lstat().st_mode) or path.read_bytes() != data
                        or stat.S_IMODE(path.stat().st_mode) != 0o600):
                    raise ValueError("Synthetic user asset changed")
    return len(files)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    args = parser.parse_args()
    try:
        count = exercise(args.package)
    except (OSError, ValueError, subprocess.SubprocessError, tarfile.TarError) as error:
        parser.exit(1, f"Isolated package lifecycle failed: {error}\n")
    print(f"Audited {count} package files; unprivileged isolated unpack/remove and unpack/purge preserved synthetic assets.")
    print("Not a configured installation, runtime execution, physical platform or production-release test.")


if __name__ == "__main__":
    main()
