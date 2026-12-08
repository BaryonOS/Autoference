"""Software-only fixtures for release metadata; not real package/install evidence."""
import hashlib
from pathlib import Path
import tempfile
import unittest

from tools.essential_release_manifest import (
    LOCKFILES,
    TARGET,
    build_manifest,
    checksum_bytes,
    manifest_bytes,
    verify_manifest,
)


class EssentialReleaseManifestTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        for relative in LOCKFILES:
            path = self.root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(relative.encode("ascii"))
        self.package = self.root / "Autoference Essential_0.1.0_amd64.deb"
        self.package.write_bytes(b"synthetic package bytes")
        self.commit = "a" * 40
        self.expected = self.root / "manifest.json"

    def manifest(self, **overrides):
        args = dict(root=self.root, artifact=self.package, source_commit=self.commit, target=TARGET)
        args.update(overrides)
        return build_manifest(**args)

    def test_deterministic_and_checksum_compatible(self):
        observed = self.manifest()
        self.assertEqual(observed["channel"], "unsigned-development")
        digest = hashlib.sha256(self.package.read_bytes()).hexdigest()
        self.assertEqual(observed["artifact"]["sha256"], digest)
        self.assertEqual(checksum_bytes(observed), f"{digest}  {self.package.name}\n".encode("ascii"))
        self.assertEqual(manifest_bytes(observed), manifest_bytes(self.manifest()))
        self.assertNotIn(str(self.root).encode(), manifest_bytes(observed))
        self.expected.write_bytes(manifest_bytes(observed))
        verify_manifest(self.expected, self.manifest())

    def test_changed_package_same_length_rejected(self):
        self.expected.write_bytes(manifest_bytes(self.manifest()))
        self.package.write_bytes(b"x" * self.package.stat().st_size)
        with self.assertRaises(ValueError):
            verify_manifest(self.expected, self.manifest())

    def test_changed_lockfile_rejected(self):
        self.expected.write_bytes(manifest_bytes(self.manifest()))
        (self.root / LOCKFILES[0]).write_bytes(b"changed")
        with self.assertRaises(ValueError):
            verify_manifest(self.expected, self.manifest())

    def test_source_mismatch_and_trailing_bytes_rejected(self):
        self.expected.write_bytes(manifest_bytes(self.manifest()))
        with self.assertRaises(ValueError):
            verify_manifest(self.expected, self.manifest(source_commit="b" * 40))
        self.expected.write_bytes(self.expected.read_bytes() + b"\n")
        with self.assertRaises(ValueError):
            verify_manifest(self.expected, self.manifest())

    def test_invalid_source_target_and_name_rejected(self):
        for commit in ("a" * 39, "A" * 40, "g" * 40):
            with self.subTest(commit=commit), self.assertRaises(ValueError):
                self.manifest(source_commit=commit)
        with self.assertRaises(ValueError):
            self.manifest(target="aarch64-unknown-linux-gnu")
        for name in ("bad\nname.deb", "bad\\name.deb", "-bad.deb", " bad.deb"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                self.manifest(artifact=self.root / name)

    def test_missing_empty_and_nonregular_inputs_rejected(self):
        self.package.write_bytes(b"")
        with self.assertRaises(ValueError):
            self.manifest()
        self.package.unlink()
        with self.assertRaises(OSError):
            self.manifest()
        self.package.mkdir()
        with self.assertRaises(ValueError):
            self.manifest()
        self.package.rmdir()
        self.package.write_bytes(b"package")
        (self.root / LOCKFILES[-1]).unlink()
        with self.assertRaises(OSError):
            self.manifest()

    def test_symlink_rejected_when_supported(self):
        link = self.root / "link.deb"
        try:
            link.symlink_to(self.package)
        except (OSError, NotImplementedError):
            self.skipTest("Local platform does not permit symlink creation")
        with self.assertRaises(ValueError):
            self.manifest(artifact=link)


if __name__ == "__main__":
    unittest.main()
