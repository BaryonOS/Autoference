"""The packages carry the licence text of everything that is compiled into the app."""

import json
import tempfile
import unittest
from pathlib import Path

from tools.essential_package_licences import COMPILED, KEPT, MISSING, OUTPUT, ROOT, WINDOWS, Refused, compiled_in, document, packaged, plain, texts

CONFIG = ROOT / "essential/src-tauri/tauri.package-dev.conf.json"


class LicenceTexts(unittest.TestCase):
    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)

    def package(self, name: str, licence: str | None = "MIT", **files: str) -> dict:
        folder = self.root / name
        folder.mkdir()
        for file, text in files.items():
            (folder / file).write_text(text, "utf-8")
        return {"id": name, "name": name, "version": "1.0.0", "license": licence, "source": "registry",
                "manifest_path": str(folder / "Cargo.toml")}

    def test_only_what_is_compiled_in_counts(self) -> None:
        def node(name, **needs):
            return {"id": name, "deps": [{"pkg": other, "dep_kinds": [{"kind": kind}]} for other, kind in needs.items()]}
        packages = [dict(self.package(name), source=None if name == "app" else "registry")
                    for name in ("app", "used", "deep", "builder", "tester")]
        nodes = [node("app", used=None, builder="build", tester="dev"), node("used", deep=None),
                 node("deep"), node("builder"), node("tester")]
        found = compiled_in({"packages": packages, "resolve": {"root": "app", "nodes": nodes}})
        self.assertEqual([package["name"] for package in found], ["deep", "used"])

    def test_a_missing_text_or_unknown_licence_stops_the_build(self) -> None:
        for name, licence, files in (("bare", "MIT", {}), ("empty", "MIT", {"LICENSE": " "}),
                                     ("owner", "MIT", {"COPYRIGHT": "Copyright 2026 A"}), ("dlopen2", "MIT", {}),
                                     ("strange", "GPL-3.0-only", {"LICENSE": "licence"}),
                                     ("compiled", "MIT", {"LICENSE": "licence", "part.lib": ""}),
                                     ("template", "MIT", {".license_template": "// SPDX-License-Identifier: MIT"}),
                                     ("checker", "MIT", {"check-license.txt": "runs the license check"}),
                                     ("shared", "MIT", {"LICENSE": "licence", "libpart.so.1.2": ""}),
                                     ("several", "MIT AND ISC", {"LICENSE": "licence"}),
                                     ("mixed", "MIT AND SSPL-1.0", {"LICENSE": "licence"}), ("silent", None, {"LICENSE": "licence"})):
            with self.subTest(name), self.assertRaises(Refused):
                texts(self.package(name, licence, **files))

    def test_a_licence_in_a_comment_is_taken_along(self) -> None:
        lines = "// Copyright A\n\n//! Redistribution and\n//! use in source and binary forms\nfn a() {}\n// plain\n"
        package = self.package("commented", LICENSE="Own licence")
        folder = self.root / "commented"
        (folder / "a.rs").write_text(lines, "utf-8")
        (folder / "b.c").write_text("int a; /* Permission is hereby\n * granted, free */", "utf-8")
        (folder / "tests").mkdir()
        (folder / "tests/c.rs").write_text(lines, "utf-8")
        self.assertEqual(texts(package), ["Own licence", "Copyright A\n\nRedistribution and\nuse in source and binary forms",
                                          "Permission is hereby\ngranted, free */"])

    def test_a_file_name_may_end_in_the_word(self) -> None:
        package = self.package("named", LICENSE="Own licence", **{"MIT-LICENSE": "Second licence"})
        self.assertEqual(texts(package), ["Own licence", "Second licence"])

    def test_every_text_is_written_once_with_its_owners(self) -> None:
        packages = [self.package("one", LICENSE="Shared  licence\r\n"), self.package("two", LICENSE="Shared licence", NOTICE="Own notice")]
        text = document(packages, "Rust text", "rustc 1")
        self.assertEqual(text.count("Shared"), 1)
        for part in ("Text 1: one 1.0.0, two 1.0.0", "Texts: 1, 2", "Own notice", "Rust text", "https://crates.io/crates/two/1.0.0"):
            self.assertIn(part, text)

    def test_the_kept_texts_are_whole_and_used(self) -> None:
        self.assertEqual({path.name for path in KEPT.iterdir()}, {*MISSING.values(), *sum(COMPILED.values(), ())})
        for path in KEPT.iterdir():
            self.assertRegex(path.read_text("utf-8"), r"(?i)copyright|Mozilla Public License", path.name)

    def test_the_page_of_the_compiler_becomes_text(self) -> None:
        self.assertEqual(plain("<head><title>x</title></head><h1>A &amp; B</h1>\n\n\n\n<p>C</p>"), "A & B\n\nC")

    def test_a_package_without_the_exact_texts_is_refused(self) -> None:
        built = self.root / "THIRD-PARTY-LICENCES.txt"
        built.write_text("texts", "utf-8")
        inside = self.root / "unpacked/resources"
        inside.mkdir(parents=True)
        (inside / "LICENCE.txt").write_bytes((ROOT / "LICENSE").read_bytes())
        for content in (None, "older texts"):
            if content:
                (inside / built.name).write_text(content, "utf-8")
            with self.assertRaises(Refused):
                packaged(inside.parent, built)
        (inside / built.name).write_text("texts", "utf-8")
        packaged(inside.parent, built)

    def test_the_packages_carry_both_files(self) -> None:
        config = json.loads(CONFIG.read_text("utf-8"))
        carried = {(CONFIG.parent / name).resolve(): target for name, target in config["bundle"]["resources"].items()}
        self.assertEqual(carried, {OUTPUT: "THIRD-PARTY-LICENCES.txt", ROOT / "LICENSE": "LICENCE.txt"})


    def test_the_runtime_in_the_windows_package_is_named(self) -> None:
        config = json.loads((CONFIG.parent / "tauri.package-windows.conf.json").read_text("utf-8"))
        for name in config["bundle"]["resources"].values():
            self.assertIn(name, WINDOWS)


if __name__ == "__main__":
    unittest.main()
