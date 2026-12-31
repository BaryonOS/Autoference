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
# These packages leave their text out. The file has it from the same project, or the standard
# text of a licence that the package offers.
MISSING = {
    # https://github.com/dropbox/rust-alloc-no-stdlib/blob/0a81fd6928ea/LICENSE
    "alloc-stdlib": "alloc-stdlib.txt",
    # https://github.com/OpenByteDev/dlopen2/blob/cc80e4a0a90d/LICENSE
    "dlopen2": "dlopen2.txt", "dlopen2_derive": "dlopen2.txt",
    # https://github.com/wravery/webview2-rs/blob/edc2caf88617/LICENSE
    "webview2-com": "webview2-com.txt", "webview2-com-macros": "webview2-com.txt",
    "webview2-com-sys": "webview2-com.txt",
    # https://github.com/madsmtm/objc2/blob/ee9a7ada2131/LICENSE-MIT.txt
    **dict.fromkeys(("block2", "dispatch2", "objc2", "objc2-app-kit", "objc2-core-foundation",
                     "objc2-core-graphics", "objc2-encode", "objc2-exception-helper", "objc2-foundation",
                     "objc2-io-kit", "objc2-io-surface", "objc2-quartz-core", "objc2-web-kit"), "objc2.txt"),
    "libappindicator-sys": "Apache-2.0.txt",
    "selectors": "MPL-2.0.txt",
}
# These packages carry compiled files. The texts named here belong to those files.
COMPILED = {
    # WebView2Loader 1.0.3800.47: https://www.nuget.org/packages/Microsoft.Web.WebView2/1.0.3800.47/License
    "webview2-com-sys": ("webview2-loader.txt",),
}
BINARY = frozenset({".a", ".dll", ".dylib", ".exe", ".lib", ".o", ".obj", ".so"})
# A licence outside this list needs a look before it goes into a package.
KNOWN = frozenset({"0BSD", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "CC0-1.0", "ISC", "LLVM-exception",
                   "MIT", "MIT-0", "MPL-2.0", "Unicode-3.0", "Unlicense", "Zlib"})
CODE = frozenset({".c", ".cc", ".cpp", ".h", ".html", ".js", ".json", ".py", ".rs", ".sh", ".toml", ".yml"})
TEXT = re.compile(r"(?i)(licen[sc]e|copying|copyright|notice|unlicense)")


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


def texts(package: dict, kept: Path = KEPT) -> list[str]:
    name = f'{package["name"]} {package["version"]}'
    licence = package["license"] or ""
    unknown = set(re.split(r"[\s/()]+", licence)) - KNOWN - {"AND", "OR", "WITH", ""}
    if unknown or not licence:
        raise Refused(f"{name}: licence {licence!r} is not on the list")
    folder = Path(package["manifest_path"]).parent
    # Also below the top: a library can carry other people's work in a folder.
    files = sorted(path for path in folder.rglob("*") if path.is_file() and path.suffix.lower() not in CODE
                   and (TEXT.match(path.name) or path.parent.name.lower() in ("licenses", "licences")))
    found = [path.read_text("utf-8", "replace") for path in files]
    if not any(path.parent == folder for path in files):
        if package["name"] not in MISSING:
            raise Refused(f"{name}: no licence text in the package")
        found.append((kept / MISSING[package["name"]]).read_text("utf-8"))
    if any(path.suffix.lower() in BINARY for path in folder.rglob("*")):
        if package["name"] not in COMPILED:
            raise Refused(f"{name}: compiled files in the package; look whose they are")
        found += [(kept / file).read_text("utf-8") for file in COMPILED[package["name"]]]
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
    except (Refused, OSError, subprocess.CalledProcessError) as error:
        print(f"Licence texts refused: {error}", file=sys.stderr)
        return 1
    options.output.parent.mkdir(parents=True, exist_ok=True)
    options.output.write_text(text, "utf-8", newline="\n")
    print(f"{len(packages)} packages for {target}, {len(text.encode())} bytes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
