"""Synthetic package-download fixtures, not native package/startup evidence."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import tarfile
import tempfile
import unittest
from unittest import mock

from tools.essential_package_development_bundle import RELEASE, TARGETS, build_bundle


@unittest.skipUnless(shutil.which("git"), "Git is required for checkout binding")
class EssentialDevelopmentBundleTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name) / "source"
        self.root.mkdir()
        subprocess.run(["git", "init", "--quiet", str(self.root)], check=True)
        subprocess.run(["git", "-C", str(self.root), "-c", "user.name=Fixture",
                        "-c", "user.email=fixture@example.invalid", "-c", "commit.gpgsign=false",
                        "commit", "--quiet", "--allow-empty", "-m", "Synthetic source fixture"],
                       check=True)
        self.commit = subprocess.check_output(
            ["git", "-C", str(self.root), "rev-parse", "HEAD"], text=True).strip()
        self.output = Path(self.directory.name) / "download"
        self.config = self.root / "essential/src-tauri/tauri.conf.json"
        self.config.parent.mkdir(parents=True)
        self.config.write_text('{"version":"0.1.0"}', encoding="ascii")

    def artifact(self, relative, data=b"synthetic package bytes"):
        path = self.root / RELEASE / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        return path

    def build(self, platform="Linux", **overrides):
        args = dict(root=self.root, output=self.output, platform=platform, source_commit=self.commit,
                    target=TARGETS.get(platform, ("unsupported",))[0])
        args.update(overrides)
        return build_bundle(**args)

    def test_linux_receipt_checksums_and_allowlisted_files(self):
        package = self.artifact("bundle/deb/Autoference Essential_0.1.0_amd64.deb")
        self.artifact("unrelated-diagnostic.log", b"not for upload")
        receipt = self.build()
        self.assertEqual(receipt["source_commit"], self.commit)
        self.assertEqual(receipt["target"], "x86_64-unknown-linux-gnu")
        self.assertEqual(receipt["package_version"], "0.1.0")
        self.assertIn("Compiler host target: x86_64-unknown-linux-gnu", (self.output / "README.txt").read_text())
        self.assertEqual(receipt["artifacts"], [{"name": package.name,
            "size_bytes": package.stat().st_size,
            "sha256": hashlib.sha256(package.read_bytes()).hexdigest()}])
        self.assertEqual(json.loads((self.output / "development-build.json").read_text()), receipt)
        self.assertEqual({p.name for p in self.output.iterdir()}, {
            package.name, "README.txt", "SOURCE_COMMIT.txt", "development-build.json", "SHA256SUMS"})
        checksums = (self.output / "SHA256SUMS").read_text().splitlines()
        self.assertEqual(len(checksums), 4)
        for line in checksums:
            digest, name = line.split("  ", 1)
            self.assertEqual(digest, hashlib.sha256((self.output / name).read_bytes()).hexdigest())
        other = Path(self.directory.name) / "repeat"
        self.build(output=other)
        for path in self.output.iterdir():
            self.assertEqual(path.read_bytes(), (other / path.name).read_bytes())

    def test_windows_requires_both_msi_and_executable(self):
        self.artifact("bundle/msi/Autoference Essential_0.1.0_x64_en-US.msi")
        with self.assertRaises(OSError):
            self.build(platform="Windows")
        self.assertFalse(self.output.exists())
        self.artifact("autoference-essential.exe", b"synthetic executable")
        receipt = self.build(platform="Windows")
        self.assertEqual(len(receipt["artifacts"]), 2)
        self.assertEqual(receipt["platform"], "Windows")

    @unittest.skipIf(os.name == "nt", "Unix executable permissions are required")
    def test_macos_archive_preserves_executable_mode_and_is_deterministic(self):
        executable = self.artifact("bundle/macos/Autoference Essential.app/Contents/MacOS/autoference-essential")
        executable.chmod(0o755)
        self.artifact("bundle/macos/Autoference Essential.app/Contents/Info.plist", b"synthetic plist")
        receipt = self.build(platform="macOS")
        self.assertEqual(receipt["target"], "aarch64-apple-darwin")
        archive = self.output / receipt["artifacts"][0]["name"]
        with tarfile.open(archive, "r:gz") as contents:
            info = contents.getmember("Autoference Essential.app/Contents/MacOS/autoference-essential")
            self.assertEqual(stat.S_IMODE(info.mode), 0o755)
            self.assertEqual(contents.extractfile(info).read(), executable.read_bytes())
            self.assertTrue(all(not member.issym() and not member.islnk() for member in contents))
        other = Path(self.directory.name) / "repeat"
        self.build(platform="macOS", output=other)
        self.assertEqual(archive.read_bytes(), (other / archive.name).read_bytes())

    def test_missing_empty_and_duplicate_packages_refuse(self):
        directory = self.root / RELEASE / "bundle/deb"
        directory.mkdir(parents=True)
        with self.assertRaises(ValueError):
            self.build()
        package = self.artifact("bundle/deb/one.deb", b"")
        with self.assertRaises(ValueError):
            self.build()
        package.write_bytes(b"first")
        self.artifact("bundle/deb/two.deb", b"second")
        with self.assertRaises(ValueError):
            self.build()
        self.assertFalse(self.output.exists())

    def test_platform_target_mismatch_and_invalid_version_refuse(self):
        self.artifact("bundle/deb/one.deb")
        for target in ("aarch64-unknown-linux-gnu", "x86_64-pc-windows-msvc", "unknown"):
            with self.subTest(target=target), self.assertRaises(ValueError):
                self.build(target=target)
        for config in ({}, {"version": 1}, {"version": "invalid"}, []):
            self.config.write_text(json.dumps(config), encoding="ascii")
            with self.subTest(config=config), self.assertRaises(ValueError):
                self.build()
        self.assertFalse(self.output.exists())

    def test_wrong_source_and_unsupported_platform_refuse(self):
        for source in ("short", "A" * 40, "0" * 40):
            with self.subTest(source=source), self.assertRaises(ValueError):
                self.build(source_commit=source)
        with self.assertRaises(ValueError):
            self.build(platform="Android")
        self.assertFalse(self.output.exists())

    def test_existing_destination_is_unchanged(self):
        self.artifact("bundle/deb/one.deb")
        self.output.mkdir()
        sentinel = self.output / "keep.txt"
        sentinel.write_bytes(b"existing output")
        with self.assertRaises(FileExistsError):
            self.build()
        self.assertEqual(sentinel.read_bytes(), b"existing output")

    def test_copy_corruption_refuses_and_removes_incomplete_bundle(self):
        self.artifact("bundle/deb/one.deb")
        def corrupt(source, destination):
            destination.write_bytes(b"x" * source.stat().st_size)
        with mock.patch("tools.essential_package_development_bundle.shutil.copyfile", side_effect=corrupt):
            with self.assertRaises(ValueError):
                self.build()
        self.assertFalse(self.output.exists())

    def test_linked_package_refuses_when_supported(self):
        target = self.root / "unrelated.txt"
        target.write_bytes(b"must not be uploaded")
        directory = self.root / RELEASE / "bundle/deb"
        directory.mkdir(parents=True)
        try:
            (directory / "linked.deb").symlink_to(target)
        except (OSError, NotImplementedError):
            self.skipTest("Local platform does not allow symlinks")
        with self.assertRaises(ValueError):
            self.build()
        self.assertFalse(self.output.exists())


if __name__ == "__main__":
    unittest.main()
