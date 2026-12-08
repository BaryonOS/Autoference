"""Unprivileged synthetic Debian reassembly tests; never physical release evidence."""
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from tools.essential_package_reassembly import compare, semantic_members

EPOCH = 1700000000


@unittest.skipUnless(sys.platform == "linux" and os.geteuid() != 0 and shutil.which("dpkg-deb")
                     and shutil.which("dpkg-query"), "Requires unprivileged Linux package tools")
class ReassemblyTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)

    def build(self, label, epoch, *, content=b"synthetic executable fixture", script=False,
              name="autoference-essential", arch="amd64"):
        tree = self.root / label
        control = tree / "DEBIAN/control"
        control.parent.mkdir(parents=True)
        control.write_text(f"Package: {name}\nVersion: 0.1.0\nArchitecture: {arch}\n"
                           "Maintainer: fixture <fixture@example.invalid>\nDescription: software fixture\n",
                           encoding="ascii")
        binary = tree / "usr/bin/autoference-essential"
        binary.parent.mkdir(parents=True)
        binary.write_bytes(content)
        binary.chmod(0o755)
        checksum = hashlib.md5(content, usedforsecurity=False).hexdigest()
        (control.parent / "md5sums").write_text(f"{checksum}  usr/bin/autoference-essential\n", encoding="ascii")
        if script:
            hook = control.parent / "postinst"
            hook.write_text("#!/bin/sh\nexit 0\n", encoding="ascii")
            hook.chmod(0o755)
        for path in [*tree.rglob("*"), tree]:
            os.utime(path, (epoch, epoch))
        package = self.root / (label + ".deb")
        subprocess.run(["dpkg-deb", "--root-owner-group", "--build", str(tree), str(package)],
                       check=True, capture_output=True, timeout=30,
                       env={**os.environ, "SOURCE_DATE_EPOCH": str(epoch)})
        return package

    def test_equal_payloads_reassembled_identically_without_mutating_originals(self):
        a = self.build("a", EPOCH - 100)
        b = self.build("b", EPOCH - 50)
        originals = a.read_bytes(), b.read_bytes()
        self.assertNotEqual(*originals)
        report = compare(a, b, EPOCH)
        self.assertFalse(report["original_package_byte_equal"])
        self.assertTrue(report["candidate_package_byte_equal"])
        for side in ("first", "second"):
            self.assertTrue(report[side]["audited_members_preserved"])
            self.assertTrue(report[side]["candidate_timestamps_match"])
            self.assertTrue(report[side]["isolated_lifecycle_passed"])
        self.assertEqual((a.read_bytes(), b.read_bytes()), originals)
        self.assertNotIn(str(self.root), str(report))

    def test_changed_payload_is_not_hidden(self):
        a = self.build("a", EPOCH - 100)
        b = self.build("b", EPOCH - 50, content=b"changed")
        report = compare(a, b, EPOCH)
        self.assertFalse(report["candidate_package_byte_equal"])
        self.assertNotEqual(report["first"]["candidate"]["data"], report["second"]["candidate"]["data"])

    def test_maintainer_script_or_wrong_identity_refused(self):
        good = self.build("good", EPOCH - 100)
        for bad in (self.build("hook", EPOCH, script=True),
                    self.build("name", EPOCH, name="other"),
                    self.build("arch", EPOCH, arch="arm64")):
            with self.subTest(package=bad.name), self.assertRaises(ValueError):
                compare(good, bad, EPOCH)

    def test_invalid_epoch_nonregular_and_oversize_refused(self):
        good = self.build("good", EPOCH)
        for epoch in (0, -1, 2**32, True):
            with self.assertRaises(ValueError):
                compare(good, good, epoch)
        link = self.root / "link.deb"
        link.symlink_to(good)
        with self.assertRaises(OSError):
            compare(link, good, EPOCH)
        with self.assertRaises(ValueError):
            compare(self.root, good, EPOCH)
        with patch("tools.essential_package_reassembly.MAX_PACKAGE", 32):
            with self.assertRaises(ValueError):
                compare(good, good, EPOCH)


class SemanticBoundaryTests(unittest.TestCase):
    def test_unsupported_ownership_modes_and_extended_headers_refused(self):
        base = {"type": "file", "mode": 0o644, "size": 1, "sha256": "a" * 64,
                "uid": 0, "gid": 0, "pax_headers": {}}
        for update in ({"uid": 1}, {"gid": 1}, {"mode": 0o1644}, {"pax_headers": {"xattr": "value"}}):
            with self.assertRaises(ValueError):
                semantic_members({"control": {**base, **update}})
        self.assertEqual(semantic_members({"control": base})["control"]["sha256"], "a" * 64)


if __name__ == "__main__":
    unittest.main()
