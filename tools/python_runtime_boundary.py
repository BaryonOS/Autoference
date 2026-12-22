#!/usr/bin/env python3
"""Refuse new Python in the product runtime (ADR-010).

The product runtime is Rust-native. The Python that still exists is recorded
in one file, and what it lists may only shrink:

  source       tracked Python files, declared dependencies and entry points
  environment  every distribution in a resolved environment, transitive ones included
  package      the members of a built release package or application bundle
"""
import argparse
import io
import json
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys
import tarfile
import zipfile

try:
    import tomllib
except ImportError:  # Python 3.10; the source check needs 3.11 or later.
    tomllib = None

ROOT = Path(__file__).resolve().parents[1]
RECORD = "docs/architecture/python-runtime-boundary.json"
LISTS = ("product_files", "research_files", "requirement_files", "console_scripts",
         "direct_dependencies", "resolved_distributions")
# An upstream release can add a transitive distribution, so that list may grow by a visible edit.
SHRINKING = LISTS[:-1]
# Never shipped and never run by a user of the product.
DEVELOPMENT = ("tests/", "tools/", ".claude/")
# Present in every environment as installer tooling, or the project itself.
INSTALLER = {"pip", "setuptools", "wheel", "autoference"}
PYTHON_SUFFIXES = (".py", ".pyc", ".pyo", ".pyd", ".pyw", ".pyz", ".whl", ".egg")
PYTHON_DIRECTORIES = {"site-packages", "dist-packages", "__pycache__"}
INTERPRETER = re.compile(r"(lib)?python[0-9.]*w?([-._].*)?|.*\.cpython-.*|base_library\.zip")
SOURCE_SUFFIXES = (*PYTHON_SUFFIXES, ".pyx", ".pyi", ".ipynb")
REQUIREMENT_FILE = re.compile(r"(.*/)?([^/]*requirements[^/]*|requirements/.*)\.(txt|in)", re.IGNORECASE)
# Other places that can declare Python dependencies or an installable package.
OTHER_MANIFEST = re.compile(r"(.*/)?(setup\.cfg|pipfile(\.lock)?|pylock.*\.toml|poetry\.lock|uv\.lock|pdm\.lock|"
                            r"environment\.ya?ml|conda.*\.ya?ml)|.+/pyproject\.toml", re.IGNORECASE)
EMBEDDED_PYTHON = re.compile(r'^name = "(pyo3|cpython|python3-sys|rustpython|inline-python)[a-z0-9_-]*"', re.MULTILINE)
HEAD = 512  # Enough of a file to see a shebang or an archive signature.
PACKED = (b"PK\x03\x04", b"\x1f\x8b", b"BZh", b"\xfd7zXZ\x00", b"\x28\xb5\x2f\xfd", b"7z\xbc\xaf\x27\x1c", b"!<arch>\n")
PRODUCT_EXECUTABLE = {"autoference-essential", "autoference-essential.exe"}


class Refused(ValueError):
    pass


def normalized(name):
    """PEP 503 distribution name without extras, markers or a version."""
    return re.sub(r"[-_.]+", "-", re.split(r"[\s\[<>=!~;@]", name.strip(), maxsplit=1)[0]).lower()


def load(text):
    record = json.loads(text)
    if record.get("schema") != "python-runtime-boundary-v1" or set(record) != {"schema", *LISTS}:
        raise Refused("Unknown boundary record layout")
    for name in LISTS:
        values = record[name]
        if (not isinstance(values, list) or not all(isinstance(value, str) and value for value in values)
                or values != sorted(set(values))):
            raise Refused(f"{name} must be a sorted list of distinct names")
    return record


def requirement_names(text):
    names = set()
    for line in text.splitlines():
        line = line.split("#", 1)[0].strip()
        if not line:
            continue
        if line.startswith("-"):
            raise Refused("Requirement files may not include other files or options")
        names.add(normalized(line))
    return names


def python_script(head):
    """Whether the first bytes of a file are a Python shebang."""
    return head.startswith(b"#!") and b"python" in head.split(b"\n", 1)[0].lower()


def check_source(record, tracked, pyproject, requirements, base=None, scripts=(), cargo_locks=None):
    """tracked: every tracked path; requirements and cargo_locks: {path: text}; scripts: paths with a Python shebang."""
    listed = set(record["product_files"]) | set(record["research_files"])
    python = {path for path in tracked if path.lower().endswith(SOURCE_SUFFIXES)} | set(scripts)
    new = sorted(path for path in python if not path.startswith(DEVELOPMENT) and path not in listed)
    if new:
        raise Refused("New Python outside development tooling: " + ", ".join(new))
    stale = sorted(listed - python)
    if stale:
        raise Refused("Listed Python no longer exists; remove it from the record: " + ", ".join(stale))
    if set(record["product_files"]) & set(record["research_files"]):
        raise Refused("A file is listed as both product and research")
    manifests = sorted(path for path in tracked if not path.startswith(DEVELOPMENT) and OTHER_MANIFEST.fullmatch(path))
    if manifests:
        raise Refused("Unrecorded Python package declaration: " + ", ".join(manifests))
    embedded = sorted(path for path, text in (cargo_locks or {}).items() if EMBEDDED_PYTHON.search(text))
    if embedded:
        raise Refused("A Rust dependency embeds Python: " + ", ".join(embedded))
    project = pyproject.get("project", {})
    if project.get("dependencies"):
        raise Refused("The Python package may not declare required dependencies")
    if set(project.get("dynamic", [])) - {"version"} or project.get("entry-points") or "dependency-groups" in pyproject:
        raise Refused("pyproject.toml declares dependencies or entry points outside the recorded tables")
    declared = {normalized(name) for names in project.get("optional-dependencies", {}).values() for name in names}
    commands = set(project.get("scripts", {})) | set(project.get("gui-scripts", {}))
    if set(requirements) != set(record["requirement_files"]):
        raise Refused("Requirement files differ from the record")
    for text in requirements.values():
        declared |= requirement_names(text)
    for name, actual in (("direct_dependencies", declared), ("console_scripts", commands)):
        if actual != set(record[name]):
            raise Refused(f"{name} differs from the record: " + ", ".join(sorted(actual ^ set(record[name]))))
    modules = set(pyproject.get("tool", {}).get("setuptools", {}).get("py-modules", []))
    if not {module + ".py" for module in modules} <= set(record["product_files"]):
        raise Refused("A packaged module is not a recorded product file")
    if base is not None:
        for name in SHRINKING:
            grown = sorted(set(record[name]) - set(base[name]))
            if grown:
                raise Refused(f"{name} may only shrink; added: " + ", ".join(grown))


def check_environment(record, distributions):
    if not distributions:
        raise Refused("The environment lists no distributions")
    extra = sorted({normalized(name) for name in distributions} - INSTALLER - set(record["resolved_distributions"]))
    if extra:
        raise Refused("Distribution not in the record: " + ", ".join(extra))


def python_member(name):
    parts = [part.lower() for part in PurePosixPath(name.replace("\\", "/")).parts]
    return any(part.endswith(PYTHON_SUFFIXES) or part.endswith((".dist-info", ".egg-info"))
               or part in PYTHON_DIRECTORIES or INTERPRETER.fullmatch(part) for part in parts)


def packed(head):
    """Zip, gzip, bzip2, xz, zstd, 7z, ar and tar; each can hold files the check does not see."""
    return head.startswith(PACKED) or head[257:262] == b"ustar"


def check_members(members):
    """members: {name: first bytes of a regular file, or None for anything else}."""
    found = sorted(name for name, head in members.items() if python_member(name) or python_script(head or b""))
    if found:
        raise Refused("Python in a release package: " + ", ".join(found[:20]))
    nested = sorted(name for name, head in members.items() if packed(head or b""))
    if nested:
        raise Refused("Archive inside a release package cannot be judged: " + ", ".join(nested[:20]))
    if not any(head is not None and re.split(r"[/\\]", name)[-1].lower() in PRODUCT_EXECUTABLE
               for name, head in members.items()):
        raise Refused("The product executable is not in the release package")


def tar_members(archive):
    return {item.name: archive.extractfile(item).read(HEAD) if item.isreg() else None for item in archive}


def package_members(path, run=subprocess.run):
    """Members of a directory, a Debian package or an archive, plus Debian relations."""
    path = Path(path)
    if path.is_dir():
        members = {}
        for item in path.rglob("*"):
            regular = item.is_file() and not item.is_symlink()
            with (item.open("rb") if regular else io.BytesIO()) as file:
                members[item.relative_to(path).as_posix()] = file.read(HEAD) if regular else None
        return members, ""
    if path.suffix == ".deb":
        listing = run(["dpkg-deb", "--fsys-tarfile", str(path)], check=True, capture_output=True).stdout
        with tarfile.open(fileobj=io.BytesIO(listing)) as archive:
            members = tar_members(archive)
        fields = run(["dpkg-deb", "-f", str(path), "Pre-Depends", "Depends", "Recommends", "Suggests"],
                     check=True, capture_output=True, text=True).stdout
        return members, fields
    if zipfile.is_zipfile(path):
        with zipfile.ZipFile(path) as archive:
            members = {}
            for item in archive.infolist():
                with (io.BytesIO() if item.is_dir() else archive.open(item)) as file:
                    members[item.filename] = None if item.is_dir() else file.read(HEAD)
            return members, ""
    if tarfile.is_tarfile(path):
        with tarfile.open(path) as archive:
            return tar_members(archive), ""
    raise Refused("Unreadable release package; extract an installer to a directory first")


def check_package(path, run=subprocess.run):
    members, relations = package_members(path, run)
    check_members(members)
    if re.search(r"\bpython", relations, re.IGNORECASE):
        raise Refused("Release package depends on a Python package")
    return len(members)


def git(*args):
    return subprocess.run(["git", "-C", str(ROOT), *args], check=True, capture_output=True, text=True).stdout


def toml(text):
    if tomllib is None:
        raise Refused("The source check needs Python 3.11 or later")
    return tomllib.loads(text)


def repository():
    """Arguments of check_source that describe the checkout, apart from the record and its base."""
    tracked = [path for path in git("ls-files", "-z").split("\0") if path]
    def texts(wanted):
        return {path: (ROOT / path).read_text(encoding="utf-8") for path in tracked if wanted(path)}
    scripts = set()
    for path in tracked:
        file = ROOT / path
        if file.is_file() and not file.is_symlink():
            with file.open("rb") as opened:
                if python_script(opened.read(HEAD)):
                    scripts.add(path)
    return {"tracked": tracked, "scripts": scripts,
            "pyproject": toml((ROOT / "pyproject.toml").read_text(encoding="utf-8")),
            "requirements": texts(lambda path: not path.startswith(DEVELOPMENT) and REQUIREMENT_FILE.fullmatch(path)),
            "cargo_locks": texts(lambda path: PurePosixPath(path).name == "Cargo.lock")}


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    commands = parser.add_subparsers(dest="command", required=True)
    source = commands.add_parser("source")
    source.add_argument("--base", help="Commit whose record the current one may not exceed")
    environment = commands.add_parser("environment")
    environment.add_argument("--python", action="append", required=True)
    package = commands.add_parser("package")
    package.add_argument("paths", nargs="+")
    args = parser.parse_args()
    try:
        if args.command == "package":
            for path in args.paths:
                print(f"No Python among {check_package(path)} members of {Path(path).name}")
            return 0
        record = load((ROOT / RECORD).read_text(encoding="utf-8"))
        if args.command == "environment":
            for python in args.python:
                listing = subprocess.run([python, "-m", "pip", "list", "--format=json", "--disable-pip-version-check"],
                                         check=True, capture_output=True, text=True).stdout
                names = [item["name"] for item in json.loads(listing)]
                check_environment(record, names)
                print(f"{len(names)} distributions within the record")
            return 0
        base = None
        if args.base is not None:
            if subprocess.run(["git", "-C", str(ROOT), "cat-file", "-e", f"{args.base}^{{commit}}"],
                              capture_output=True).returncode:
                raise Refused("Base commit unavailable")
            # The commit that introduces the record has nothing earlier to compare with.
            if RECORD in git("ls-tree", "-r", "--name-only", args.base, "--", RECORD).splitlines():
                base = load(git("show", f"{args.base}:{RECORD}"))
        check_source(record, base=base, **repository())
        print("Python runtime boundary holds" + (" and did not grow" if base else ""))
        return 0
    except (Refused, OSError, subprocess.CalledProcessError, ValueError) as exc:
        print("Python runtime boundary refused: " + str(exc), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
