#!/usr/bin/env python3
"""Write the licence texts of everything that is compiled into the Essential app, for its packages.

Reads only what cargo already fetched and the texts that come with the Rust compiler. It
stops when a component has no text or an unknown licence, so that nobody forgets one.
"""
from __future__ import annotations

import argparse
import hashlib
import html
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "essential/src-tauri/Cargo.toml"
OUTPUT = ROOT / "essential/src-tauri/gen/THIRD-PARTY-LICENCES.txt"
KEPT = ROOT / "essential/licences"
# These exact packages leave their text out. The file has it from the same project, or the
# standard text of a licence that the package offers. A newer version needs a new look.
MISSING = {
    # https://github.com/dropbox/rust-alloc-no-stdlib/blob/0a81fd6928ea/LICENSE
    "alloc-stdlib 0.3.0": "alloc-stdlib.txt",
    # https://github.com/OpenByteDev/dlopen2/blob/cc80e4a0a90d/LICENSE
    "dlopen2 0.8.2": "dlopen2.txt", "dlopen2_derive 0.4.3": "dlopen2.txt",
    # https://github.com/wravery/webview2-rs/blob/edc2caf88617/LICENSE
    "webview2-com 0.39.1": "webview2-com.txt", "webview2-com-macros 0.8.1": "webview2-com.txt",
    "webview2-com-sys 0.39.1": "webview2-com.txt",
    # https://github.com/madsmtm/objc2/blob/ee9a7ada2131/LICENSE-MIT.txt, added after these versions
    **dict.fromkeys(("block2 0.6.2", "dispatch2 0.3.1", "objc2 0.6.5", "objc2-app-kit 0.3.2",
                     "objc2-core-foundation 0.3.2", "objc2-core-graphics 0.3.2", "objc2-encode 4.1.0",
                     "objc2-exception-helper 0.1.1", "objc2-foundation 0.3.2", "objc2-io-kit 0.3.2",
                     "objc2-io-surface 0.3.2", "objc2-quartz-core 0.3.2", "objc2-web-kit 0.3.2"), "objc2.txt"),
    "libappindicator-sys 0.10.0": "Apache-2.0.txt",
    "selectors 0.41.0": "MPL-2.0.txt",
}
# These packages carry compiled files. The texts named here belong to those files.
COMPILED = {
    # WebView2Loader 1.0.3800.47: https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.3800.47/License
    "webview2-com-sys 0.39.1": ("webview2-loader.txt",),
}
# These exact packages ask for more than one licence at once, and a person or reviewer saw that
# the package has the text of each.
SEVERAL = frozenset({"brotli 9.1.5", "dpi 0.1.2", "unicode-ident 1.0.27"})
BINARY = re.compile(r"(?i)\.(?:a|dll|dylib|exe|lib|o|obj|so(?:\.\d+)*)$")
# A licence outside this list needs a look before it goes into a package.
KNOWN = frozenset({"0BSD", "Apache-2.0", "BSD-3-Clause", "CC0-1.0", "ISC", "LLVM-exception",
                   "MIT", "MIT-0", "MPL-2.0", "Unicode-3.0", "Unlicense", "Zlib"})
CODE = frozenset({".c", ".cc", ".cpp", ".h", ".html", ".js", ".json", ".py", ".rs", ".sh", ".toml", ".yml"})
# Stands beside the program in the Windows package: tauri.package-windows.conf.json.
WINDOWS = """Microsoft Visual C++ runtime: vcruntime140.dll and vcruntime140_1.dll
  Copyright (c) Microsoft Corporation. All rights reserved. Not open source.
  Unchanged from the redistributable files of Visual Studio 2026.
  Terms: https://visualstudio.microsoft.com/license-terms/
  List: https://learn.microsoft.com/en-us/visualstudio/releases/2026/redistribution"""
TEXT = re.compile(r"(?i)(licen[sc]e|copying|copyright|notice|unlicense|third.?party)")
TERMS = re.compile(r"(?i)licen[sc]e|permission|redistribut")
# Some files carry the licence of other people's work only as a comment.
SOURCE = frozenset({".c", ".cc", ".cpp", ".h", ".js", ".m", ".rs"})
COMMENTS = re.compile(r"/\*.*?\*/|(?:^[ \t]*(?://[^\n]*)?\n)+", re.M | re.S)
MARKS = re.compile(r"(?m)^[ \t]*(?://[/!]?|/?\*+/?) ?")
FULL = re.compile(r"(?i)permission is hereby granted|permission to (?:use|copy)|redistribution and use in")


class Refused(Exception):
    pass


def compiled_in(metadata: dict) -> list[dict]:
    """The packages from elsewhere that the app contains; not those that only build or test it."""
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    seen, todo = set(), [metadata["resolve"]["root"]]
    while todo:
        here = todo.pop()
        if here not in seen:
            seen.add(here)
            todo += [dep["pkg"] for dep in nodes[here]["deps"] if any(kind["kind"] is None for kind in dep["dep_kinds"])]
    return sorted((packages[one] for one in seen if packages[one]["source"]),
                  key=lambda package: (package["name"], package["version"]))


def comments(folder: Path) -> list[str]:
    """The comments in the source code that hold a whole licence."""
    found = []
    for path in sorted(folder.rglob("*")):
        inside = path.relative_to(folder).parts
        if path.suffix.lower() in SOURCE and path.is_file() and inside[0] not in ("benches", "examples", "tests"):
            blocks = COMMENTS.findall(path.read_text("utf-8", "replace").replace("\r\n", "\n"))
            found += [MARKS.sub("", block) for block in blocks if FULL.search(" ".join(MARKS.sub("", block).split()))]
    return found


def texts(package: dict, kept: Path = KEPT) -> list[str]:
    name = f'{package["name"]} {package["version"]}'
    licence = package["license"] or ""
    unknown = set(re.split(r"[\s/()]+", licence)) - KNOWN - {"AND", "OR", "WITH", ""}
    if unknown or not licence:
        raise Refused(f"{name}: licence {licence!r} is not on the list")
    if "AND" in licence.split() and name not in SEVERAL:
        raise Refused(f"{name}: {licence} asks for several texts; look whether the package has each")
    folder = Path(package["manifest_path"]).parent
    # Also below the top: a library can carry other people's work in a folder.
    files = sorted(path for path in folder.rglob("*") if path.is_file() and path.suffix.lower() not in CODE
                   and (TEXT.search(path.name) or path.parent.name.lower() in ("licenses", "licences")))
    found = [path.read_text("utf-8", "replace") for path in files]
    # Only a name that begins with the word counts as the package's own text: no template, no checker.
    if not any(path.parent == folder and TEXT.match(path.name) and TERMS.search(text) for path, text in zip(files, found)):
        if name not in MISSING:
            raise Refused(f"{name}: no licence text in the package")
        found.append((kept / MISSING[name]).read_text("utf-8"))
    found += comments(folder)
    if any(BINARY.search(path.name) for path in folder.rglob("*")):
        if name not in COMPILED:
            raise Refused(f"{name}: compiled files in the package; look whose they are")
        found += [(kept / file).read_text("utf-8") for file in COMPILED[name]]
    return [text.replace("\r\n", "\n").strip() for text in found if text.strip()]


def document(packages: list[dict], rust: str, version: str, kept: Path = KEPT) -> str:
    owners: dict[str, list[str]] = {}
    bodies: dict[str, str] = {}
    lines = []
    for package in packages:
        name = f'{package["name"]} {package["version"]}'
        numbers = []
        for text in texts(package, kept):
            key = hashlib.sha256(" ".join(text.split()).encode()).hexdigest()
            bodies.setdefault(key, text)
            owners.setdefault(key, []).append(name)
            numbers.append(list(bodies).index(key) + 1)
        source = f'https://crates.io/crates/{package["name"]}/{package["version"]}'
        lines.append(f'{name}\n  Licence: {package["license"]}\n  Source: {source}\n'
                     f'  Texts: {", ".join(map(str, sorted(set(numbers))))}')
    rule = "=" * 78
    parts = ["Autoference Essential contains the software below, made by others.\n"
             "Each part names its licence, where its source code is, and the numbers of its texts.\n"
             "A text can also be about files in such a part that this app does not use.",
             "\n\n".join(lines)]
    parts += [f"{rule}\nText {number}: {', '.join(sorted(set(owners[key])))}\n{rule}\n\n{text}"
              for number, (key, text) in enumerate(bodies.items(), 1)]
    parts.append(f"{rule}\nThe Rust standard library ({version})\n{rule}\n\n{rust}")
    return "\n\n".join(parts) + "\n"


def plain(page: str) -> str:
    """The text of the page that comes with the compiler."""
    page = re.sub(r"(?s)<(head|style|script)\b.*?</\1>", "", page)
    return re.sub(r"\n\s*\n\s*\n+", "\n\n", html.unescape(re.sub(r"<[^>]+>", "", page))).strip()


def packaged(folder: Path, expected: Path = OUTPUT) -> None:
    """Refuse an unpacked package without exactly these texts and our own licence."""
    for name, source in ((expected.name, expected), ("LICENCE.txt", ROOT / "LICENSE")):
        found = [path for path in folder.rglob(name) if path.is_file()]
        if len(found) != 1 or found[0].read_bytes() != source.read_bytes():
            raise Refused(f"the package does not carry {name} as built")


def run(*command: str) -> str:
    return subprocess.run(command, check=True, capture_output=True, encoding="utf-8", cwd=ROOT).stdout.strip()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", help="Rust target; without it, that of this computer")
    parser.add_argument("--output", type=Path, default=OUTPUT)
    parser.add_argument("--packaged", type=Path, help="check this unpacked package instead of writing the file")
    options = parser.parse_args()
    if options.packaged:
        try:
            packaged(options.packaged)
        except (Refused, OSError) as error:
            print(f"Licence texts refused: {error}", file=sys.stderr)
            return 1
        print("The package carries the licence texts")
        return 0
    version = run("rustc", "-vV")
    target = options.target or re.search(r"^host: (.+)$", version, re.M)[1]
    try:
        metadata = json.loads(run("cargo", "metadata", "--locked", "--format-version", "1", "--manifest-path", str(APP),
                                  "--filter-platform", target))
        rust = Path(run("rustc", "--print", "sysroot")) / "share/doc/rust/COPYRIGHT-library.html"
        packages = compiled_in(metadata)
        text = document(packages, plain(rust.read_text("utf-8")), version.splitlines()[0])
        if target.endswith("-windows-msvc"):
            text += f"\n{'=' * 78}\n{WINDOWS}\n"
    except (Refused, OSError, subprocess.CalledProcessError) as error:
        print(f"Licence texts refused: {error}", file=sys.stderr)
        return 1
    options.output.parent.mkdir(parents=True, exist_ok=True)
    options.output.write_text(text, "utf-8", newline="\n")
    print(f"{len(packages)} packages for {target}, {len(text.encode())} bytes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
