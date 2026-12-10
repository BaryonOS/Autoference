"""Offline regression tests, no release or hardware acceptance."""
import base64
from contextlib import redirect_stderr
import hashlib
import json
import io
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

from tools.essential_release_evidence_fixture import DOMAIN, exercise, main, message, observe
from tools.essential_release_manifest import TARGET, build_manifest, manifest_bytes
from tools.essential_release_sbom import build_sbom


@unittest.skipUnless(sys.version_info >= (3, 11), "SBOM requires TOML parser")
class EvidenceFixtureTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.source = "a" * 40
        self.artifact = self.root / "Autoference Essential_0.1.0_amd64.deb"
        self.artifact.write_bytes(b"not a real deb; isolated package byte fixture")
        self.metadata = self.root / "metadata"
        self.metadata.mkdir()
        for path, name in (("essential/src-tauri/Cargo.lock", "autoference-essential"),
                           ("native/Cargo.lock", "autoference-core")):
            file = self.root / path
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_text(f'version = 4\n[[package]]\nname = "{name}"\nversion = "0.1.0"\n')
        npm = {"lockfileVersion": 3, "packages": {
            "": {"name": "autoference-essential-ui", "version": "0.1.0"},
            "node_modules/fixture": {"version": "1.0.0", "resolved": "https://registry.npmjs.org/fixture/-/fixture-1.0.0.tgz",
                                     "integrity": "sha512-" + base64.b64encode(b"x" * 64).decode()},
        }}
        (self.root / "essential/package-lock.json").write_text(json.dumps(npm))
        self.manifest = manifest_bytes(build_manifest(self.root, self.artifact, self.source, TARGET))
        self.bom = (json.dumps(build_sbom(self.root, self.source), sort_keys=True, indent=2, ensure_ascii=True) + "\n").encode("ascii")
        (self.metadata / "manifest.json").write_bytes(self.manifest)
        (self.metadata / "build-inputs.cdx.json").write_bytes(self.bom)

    def observed(self):
        return observe(self.root, self.artifact, self.metadata, self.source)

    def test_exact_package_and_sbom_bytes(self):
        self.assertEqual(self.observed(), (self.manifest, self.bom))
        self.assertEqual(message(*self.observed()), DOMAIN + hashlib.sha256(self.manifest).digest() + hashlib.sha256(self.bom).digest())

    def test_changed_package_and_lockfile_refused(self):
        original = self.artifact.read_bytes()
        self.artifact.write_bytes(b"changed")
        with self.assertRaises(ValueError):
            self.observed()
        self.artifact.write_bytes(original)
        lock = self.root / "native/Cargo.lock"
        lock.write_bytes(lock.read_bytes() + b"\n")
        with self.assertRaises(ValueError):
            self.observed()

    def test_changed_metadata_refused_even_when_json_equivalent(self):
        for name, raw in (("manifest.json", self.manifest), ("build-inputs.cdx.json", self.bom)):
            path = self.metadata / name
            path.write_bytes(raw + b"\n")
            with self.assertRaises(ValueError):
                self.observed()
            path.write_bytes(raw)

    def test_empty_oversize_and_mismatched_lock_input_refused(self):
        with patch("tools.essential_release_evidence_fixture.MAX_PACKAGE", 1):
            with self.assertRaises(ValueError):
                self.observed()
        original = self.artifact.read_bytes()
        self.artifact.write_bytes(b"")
        with self.assertRaises(ValueError):
            self.observed()
        self.artifact.write_bytes(original)
        bom = build_sbom(self.root, self.source)
        for row in bom["metadata"]["properties"]:
            if row["name"] == "autoference:lock-sha256:native/Cargo.lock":
                row["value"] = "0" * 64
        with patch("tools.essential_release_evidence_fixture.build_sbom", return_value=bom):
            with self.assertRaisesRegex(ValueError, "disagree"):
                self.observed()

    @unittest.skipUnless(shutil.which("openssl"), "offline OpenSSL unavailable")
    def test_ephemeral_signature_and_six_negative_cases(self):
        report = exercise(*self.observed())
        self.assertEqual(report["scope"], "ephemeral-software-only-build-evidence-signature-test-v1")
        self.assertTrue(report["valid_signature_verified"])
        self.assertEqual(report["negative_cases_refused"], sorted(["changed_manifest", "changed_sbom", "changed_signature", "wrong_public_key", "wrong_domain", "missing_domain"]))
        self.assertEqual(report["manifest_sha256"], hashlib.sha256(self.manifest).hexdigest())
        self.assertEqual(report["sbom_sha256"], hashlib.sha256(self.bom).hexdigest())
        self.assertNotIn("PRIVATE KEY", json.dumps(report))

    def test_cli_refusal_does_not_log_private_paths(self):
        argv = ["fixture", "--root", str(self.root), "--artifact", str(self.artifact),
                "--metadata", str(self.metadata), "--source-commit", self.source]
        output = io.StringIO()
        with patch("sys.argv", argv), patch(
                "tools.essential_release_evidence_fixture.observe",
                side_effect=OSError("private runner or key path: " + str(self.root))
        ), redirect_stderr(output), self.assertRaises(SystemExit) as exc:
            main()
        self.assertEqual(exc.exception.code, 1)
        self.assertNotIn(str(self.root), output.getvalue())
        self.assertIn("failed or refused", output.getvalue())

    @unittest.skipUnless(shutil.which("openssl"), "offline OpenSSL unavailable")
    def test_abnormal_verifier_exit_is_not_a_valid_negative(self):
        observed = self.observed()
        real_run = subprocess.run
        verifications = 0

        def interrupted(args, **kwargs):
            nonlocal verifications
            if "-verify" in args:
                verifications += 1
                if verifications == 2:
                    return subprocess.CompletedProcess(args, -9)
            return real_run(args, **kwargs)

        with patch("tools.essential_release_evidence_fixture.subprocess.run", side_effect=interrupted):
            with self.assertRaisesRegex(ValueError, "Unexpected offline verification"):
                exercise(*observed)

    @unittest.skipUnless(shutil.which("openssl"), "offline OpenSSL unavailable")
    def test_final_positive_control_refuses_lost_verification(self):
        observed = self.observed()
        real_run = subprocess.run
        verifications = 0

        def unavailable_after_first(args, **kwargs):
            nonlocal verifications
            if "-verify" in args:
                verifications += 1
                if verifications > 1:
                    return subprocess.CompletedProcess(args, 1)
            return real_run(args, **kwargs)

        with patch("tools.essential_release_evidence_fixture.subprocess.run",
                   side_effect=unavailable_after_first):
            with self.assertRaisesRegex(ValueError, "positive control failed"):
                exercise(*observed)


if __name__ == "__main__":
    unittest.main()
