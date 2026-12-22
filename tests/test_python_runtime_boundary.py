"""The product runtime stays Rust-native: the recorded Python may only shrink (ADR-010)."""

import copy
import io
import json
from pathlib import Path
import subprocess
import sys
import tarfile
import tempfile
import unittest
import zipfile

from tools import python_runtime_boundary as boundary

ROOT = Path(__file__).resolve().parents[1]


@unittest.skipUnless(boundary.tomllib, "The source check needs Python 3.11 or later")
class PythonRuntimeBoundaryTests(unittest.TestCase):
    def setUp(self):
        self.record = boundary.load((ROOT / boundary.RECORD).read_text(encoding="utf-8"))
        self.repository = boundary.repository()
        self.tracked, self.pyproject, self.requirements = (
            self.repository[name] for name in ("tracked", "pyproject", "requirements"))

    def source(self, record=None, **changes):
        boundary.check_source(record or self.record, **{**self.repository, **changes})

    def refused(self, text, **changes):
        with self.assertRaisesRegex(boundary.Refused, text):
            self.source(**changes)

    def test_repository_matches_the_record(self):
        self.source(base=self.record)

    def test_new_python_outside_development_tooling_is_refused(self):
        for path in ("service.py", "essential/helper.py", "native/core/build.py", "orbitaal_tui/extra.py",
                     "notebooks/study.ipynb", "collective/learning/new.py", "x/LOUD.PY", "x/tool.pyz", "x/a.whl"):
            self.refused("New Python outside development tooling", tracked=self.tracked + [path])
        self.refused("New Python outside development tooling: bin/run", scripts={"bin/run"})
        self.source(tracked=self.tracked + ["tools/new_check.py", "tests/test_new_check.py"])

    def test_removed_python_must_leave_the_record(self):
        self.refused("no longer exists", tracked=[path for path in self.tracked if path != "legacy.py"])

    def test_dependencies_and_entry_points_cannot_be_added(self):
        project = copy.deepcopy(self.pyproject)
        project["project"]["dependencies"] = ["requests"]
        self.refused("required dependencies", pyproject=project)
        project = copy.deepcopy(self.pyproject)
        project["project"]["optional-dependencies"]["extra"] = ["Pillow>=13"]
        self.refused("direct_dependencies differs.*pillow", pyproject=project)
        project = copy.deepcopy(self.pyproject)
        project["project"]["scripts"] = {"autoference": "autotune:main"}
        self.refused("console_scripts differs", pyproject=project)
        name = self.record["requirement_files"][0]
        self.refused("direct_dependencies differs.*textual-image",
                     requirements={name: self.requirements[name] + "\ntextual_image[textual]==0.14.4\n"})
        self.refused("may not include", requirements={name: "-r other.txt\n"})
        self.refused("Requirement files differ", requirements=dict(self.requirements, **{"requirements-new.txt": ""}))

    def test_other_ways_to_declare_python_are_refused(self):
        for path in ("Pipfile", "setup.cfg", "essential/pyproject.toml", "uv.lock", "environment.yml"):
            self.refused("Unrecorded Python package declaration", tracked=self.tracked + [path])
        for path in ("requirements.in", "requirements/base.txt", "reqs/extra-requirements.txt"):
            self.assertTrue(boundary.REQUIREMENT_FILE.fullmatch(path), path)
        self.assertIsNone(boundary.REQUIREMENT_FILE.fullmatch("native/core/src/requirements.rs"))
        for table, value in (("dynamic", ["dependencies"]), ("entry-points", {"x": {"a": "b:c"}})):
            project = copy.deepcopy(self.pyproject)
            project["project"][table] = value
            self.refused("outside the recorded tables", pyproject=project)
        self.refused("outside the recorded tables", pyproject=dict(self.pyproject, **{"dependency-groups": {"a": []}}))
        self.assertTrue(self.repository["cargo_locks"])
        self.refused("embeds Python: native/Cargo.lock",
                     cargo_locks={"native/Cargo.lock": '[[package]]\nname = "pyo3-ffi"\nversion = "0.1.0"\n'})
        self.refused("packaged module", pyproject=dict(self.pyproject, tool={"setuptools": {"py-modules": ["other"]}}))

    def test_a_python_shebang_is_recognized(self):
        for head in (b"#!/usr/bin/env python3\n", b"#! /usr/bin/python3.12 -I\nx", b"#!C:\\Python312\\python.exe\r\n"):
            self.assertTrue(boundary.python_script(head), head)
        for head in (b"#!/bin/sh\npython3 x\n", b"\x7fELF python", b""):
            self.assertFalse(boundary.python_script(head), head)

    def test_the_record_may_only_shrink(self):
        fewer = dict(self.record, resolved_distributions=self.record["resolved_distributions"][1:])
        self.source(base=fewer)
        for name in boundary.SHRINKING:
            smaller = copy.deepcopy(self.record)
            if not smaller[name]:
                continue
            smaller[name] = smaller[name][1:]
            with self.assertRaisesRegex(boundary.Refused, name + " may only shrink"):
                self.source(base=smaller)

    def test_record_layout_is_strict(self):
        text = json.dumps(self.record)
        for broken in (text.replace("-v1", "-v2"), json.dumps(dict(self.record, extra=[])),
                       json.dumps(dict(self.record, product_files=list(reversed(self.record["product_files"])))),
                       json.dumps(dict(self.record, console_scripts=[1]))):
            with self.assertRaises(boundary.Refused):
                boundary.load(broken)

    def test_resolved_environment_cannot_gain_a_distribution(self):
        allowed = self.record["resolved_distributions"]
        boundary.check_environment(self.record, ["pip", "Typing_Extensions", "PyYAML", *allowed])
        with self.assertRaisesRegex(boundary.Refused, "pillow"):
            boundary.check_environment(self.record, [*allowed, "Pillow"])
        with self.assertRaisesRegex(boundary.Refused, "no distributions"):
            boundary.check_environment(self.record, [])

    def test_release_packages_contain_no_python(self):
        clean = {"usr/bin/autoference-essential": b"\x7fELF", "usr/bin": None,
                 "usr/share/doc/autoference-essential/copyright": b"", "Contents/Resources/pythonic-notes.txt": b"python"}
        boundary.check_members(clean)
        for name in ("usr/lib/app/helper.py", "usr/lib/app/__pycache__/x", "Contents/Frameworks/Python.framework/Python",
                     "app/python3.12", "app\\python312.dll", "lib/libpython3.12.so.1.0", "lib/site-packages/a/b",
                     "x/rich-15.0.0.dist-info/METADATA", "bundle/tool.pyc", "wheels/a.whl", "bin/python3.12-minimal",
                     "app/python312._pth", "app/pythonw.exe", "app/base_library.zip", "app/x.cpython-312-x86_64-linux-gnu.so"):
            with self.assertRaisesRegex(boundary.Refused, "Python in a release package", msg=name):
                boundary.check_members({**clean, name: b""})
        with self.assertRaisesRegex(boundary.Refused, "Python in a release package: usr/bin/run"):
            boundary.check_members({**clean, "usr/bin/run": b"#!/usr/bin/env python3\n"})
        with self.assertRaisesRegex(boundary.Refused, "cannot be judged"):
            boundary.check_members({**clean, "usr/lib/data.bin": b"PK\x03\x04rest"})
        nested = io.BytesIO()
        with tarfile.open(fileobj=nested, mode="w") as archive:
            archive.addfile(tarfile.TarInfo("helper.py"))
        for head in (nested.getvalue(), b"\x1f\x8b\x08rest", b"\x28\xb5\x2f\xfdrest"):
            with self.assertRaisesRegex(boundary.Refused, "Archive inside"):
                boundary.check_members({**clean, "usr/lib/data.bin": head[:boundary.HEAD]})
        # A listing without the product proves nothing about the product.
        for members in ({}, {"a": None}, {"essential.msi": b"x"}, {"autoference-essential": None}):
            with self.assertRaisesRegex(boundary.Refused, "product executable is not"):
                boundary.check_members(members)
        boundary.check_members({"PFiles\\Autoference\\Autoference-Essential.exe": b"MZ"})
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "app" / "bin").mkdir(parents=True)
            (root / "app" / "bin" / "autoference-essential").write_bytes(b"\x7fELF")
            self.assertEqual(boundary.check_package(root / "app"), 2)
            with zipfile.ZipFile(root / "bundle.zip", "w") as archive:
                archive.writestr("App.app/Contents/MacOS/autoference-essential", "x")
            self.assertEqual(boundary.check_package(root / "bundle.zip"), 1)
            (root / "app" / "bin" / "hook").write_text("#!/usr/bin/python3\n")
            with self.assertRaisesRegex(boundary.Refused, "Python in a release package: bin/hook"):
                boundary.check_package(root / "app")
            (root / "installer.msi").write_bytes(b"opaque")
            with self.assertRaisesRegex(boundary.Refused, "Unreadable"):
                boundary.check_package(root / "installer.msi")

            def debian(relations, member):
                payload = io.BytesIO()
                with tarfile.open(fileobj=payload, mode="w") as archive:
                    archive.addfile(tarfile.TarInfo(member), io.BytesIO())

                def run(command, **_):
                    out = relations if "-f" in command else payload.getvalue()
                    return subprocess.CompletedProcess(command, 0, out, "")
                return run
            package = root / "essential.deb"
            package.write_bytes(b"!<arch>\n")
            self.assertEqual(boundary.check_package(package, debian("libwebkit2gtk-4.1-0, libgtk-3-0\n", "./usr/bin/autoference-essential")), 1)
            with self.assertRaisesRegex(boundary.Refused, "depends on a Python"):
                boundary.check_package(package, debian("libgtk-3-0, python3 (>= 3.10)\n", "./usr/bin/autoference-essential"))
            with self.assertRaisesRegex(boundary.Refused, "Python in a release package"):
                boundary.check_package(package, debian("libgtk-3-0\n", "./usr/lib/app/x.py"))

    def test_an_unusable_base_is_refused(self):
        tool = [sys.executable, str(ROOT / "tools" / "python_runtime_boundary.py"), "source", "--base"]
        for base in ("", "0" * 39 + "1"):
            result = subprocess.run([*tool, base], capture_output=True, text=True)
            self.assertEqual(result.returncode, 1, result.stdout)
            self.assertIn("Base commit unavailable", result.stderr)


if __name__ == "__main__":
    unittest.main()
