"""Lockfile-scope SBOM fixtures; not physical or installed-package evidence."""
import base64
import json
from pathlib import Path
import sys
import tempfile
import unittest

from tools.essential_release_sbom import CARGO_LOCKS, NPM_LOCK, build_sbom


REGISTRY = 'registry+https://github.com/rust-lang/crates.io-index'


@unittest.skipUnless(sys.version_info >= (3, 11), "SBOM tool uses Python 3.11+ TOML parser")
class EssentialReleaseSbomTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.commit = "a" * 40
        self.crate = (
            '[[package]]\nname = "fixture-crate"\nversion = "1.2.3"\n'
            f'source = "{REGISTRY}"\nchecksum = "{"b" * 64}"\n'
        )
        self.write(CARGO_LOCKS[0], 'version = 4\n[[package]]\nname = "autoference-essential"\n'
                   'version = "0.1.0"\n' + self.crate)
        self.write(CARGO_LOCKS[1], 'version = 4\n[[package]]\nname = "autoference-core"\n'
                   'version = "0.1.0"\n' + self.crate)
        self.npm = {
            "lockfileVersion": 3,
            "packages": {
                "": {"name": "autoference-essential-ui", "version": "0.1.0"},
                "node_modules/@fixture/tool": {
                    "version": "2.0.0", "resolved": "https://registry.npmjs.org/@fixture/tool/-/tool-2.0.0.tgz",
                    "integrity": "sha512-" + base64.b64encode(b"\x12" * 64).decode(),
                    "dev": True, "optional": True,
                },
            },
        }
        self.write_npm()

    def write(self, relative, content):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, encoding="utf-8")

    def write_npm(self):
        self.write(NPM_LOCK, json.dumps(self.npm))

    def bom(self, commit=None):
        return build_sbom(self.root, self.commit if commit is None else commit)

    def test_deterministic_scoped_deduplicated_inventory(self):
        bom = self.bom()
        self.assertEqual(bom, self.bom())
        self.assertEqual(bom["bomFormat"], "CycloneDX")
        self.assertEqual(bom["specVersion"], "1.5")
        self.assertEqual(bom["metadata"]["component"]["name"], "autoference-essential")
        components = {component["bom-ref"]: component for component in bom["components"]}
        self.assertEqual(len(components), 4)
        crate = components["pkg:cargo/fixture-crate@1.2.3"]
        self.assertEqual(crate["hashes"], [{"alg": "SHA-256", "content": "b" * 64}])
        self.assertEqual({p["value"] for p in crate["properties"]}, set(CARGO_LOCKS))
        npm = components["pkg:npm/%40fixture/tool@2.0.0"]
        self.assertEqual(npm["hashes"], [{"alg": "SHA-512", "content": "12" * 64}])
        self.assertNotIn(str(self.root), json.dumps(bom))
        self.assertIn({"name": "autoference:scope", "value": "locked-build-inputs-all-platforms"},
                      bom["metadata"]["properties"])

    def test_distinct_versions_retained(self):
        lock = self.root / CARGO_LOCKS[1]
        lock.write_text(lock.read_text().replace('version = "1.2.3"', 'version = "1.2.4"'))
        refs = {component["bom-ref"] for component in self.bom()["components"]}
        self.assertIn("pkg:cargo/fixture-crate@1.2.3", refs)
        self.assertIn("pkg:cargo/fixture-crate@1.2.4", refs)

    def test_conflicting_checksums_refused(self):
        path = self.root / CARGO_LOCKS[1]
        path.write_text(path.read_text().replace("b" * 64, "c" * 64))
        with self.assertRaises(ValueError):
            self.bom()

    def test_unknown_crate_origin_refused(self):
        path = self.root / CARGO_LOCKS[1]
        path.write_text(path.read_text().replace(REGISTRY, "git+https://example.invalid/repo"))
        with self.assertRaises(ValueError):
            self.bom()

    def test_invalid_npm_integrity_and_registry_refused(self):
        package = self.npm["packages"]["node_modules/@fixture/tool"]
        package["integrity"] = "sha512-YQ=="
        self.write_npm()
        with self.assertRaises(ValueError):
            self.bom()
        package["integrity"] = "sha512-" + base64.b64encode(b"\x12" * 64).decode()
        package["resolved"] = "https://example.invalid/package.tgz"
        self.write_npm()
        with self.assertRaises(ValueError):
            self.bom()

    def test_missing_root_lockfile_and_bad_commit_refused(self):
        with self.assertRaises(ValueError):
            self.bom("a" * 39)
        (self.root / CARGO_LOCKS[0]).write_text('version = 4\n' + self.crate)
        with self.assertRaises(ValueError):
            self.bom()
        (self.root / CARGO_LOCKS[0]).unlink()
        with self.assertRaises(OSError):
            self.bom()


if __name__ == "__main__":
    unittest.main()
