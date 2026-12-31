"""Independent offline Ed25519 test vector; never a release trust root."""
import base64
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

FIXTURE = Path(__file__).resolve().parents[1] / "native/contracts/tests/fixtures/release-test-v1.json"
DOMAIN = b"autoference:essential:release-test:v1\0"
MLDSA_FIXTURE = FIXTURE.with_name("release-test-mldsa65-v1.json")
MLDSA_DOMAIN = b"autoference:essential:release-test:mldsa65:v1\0"


def openssl_has_mldsa():
    listed = shutil.which("openssl") and subprocess.run(
        ["openssl", "list", "-signature-algorithms"], capture_output=True, timeout=15, check=False).stdout
    return b"ML-DSA-65" in (listed or b"")


class ReleaseSignatureFixtureTests(unittest.TestCase):
    def setUp(self):
        self.vector = json.loads(FIXTURE.read_text(encoding="utf-8"))
        self.manifest = self.vector["manifest"].encode("ascii")
        self.artifact = bytes.fromhex(self.vector["artifact_hex"])
        self.signature = bytes.fromhex(self.vector["signature_hex"])
        self.key = self.vector["public_key_pem"].encode("ascii")

    def test_exact_canonical_bytes_and_artifact(self):
        self.assertEqual(self.vector["purpose"], "generated-software-fixture-only-not-a-trusted-release-key")
        parsed = json.loads(self.manifest)
        self.assertEqual(json.dumps(parsed, sort_keys=True, separators=(",", ":"), ensure_ascii=True).encode("ascii"), self.manifest)
        self.assertEqual(len(self.artifact), parsed["artifact_size_bytes"])
        self.assertEqual(hashlib.sha256(self.artifact).hexdigest(), parsed["artifact_sha256"])
        self.assertEqual(hashlib.sha256(DOMAIN + self.manifest).hexdigest(), self.vector["signing_message_sha256"])
        self.assertEqual(len(self.signature), 64)

    def verify(self, message, signature, key):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "key.pem").write_bytes(key)
            (root / "message").write_bytes(message)
            (root / "signature").write_bytes(signature)
            return subprocess.run(
                [shutil.which("openssl"), "pkeyutl", "-verify", "-pubin", "-inkey", str(root / "key.pem"),
                 "-rawin", "-in", str(root / "message"), "-sigfile", str(root / "signature")],
                capture_output=True, timeout=15, check=False,
            ).returncode

    @unittest.skipUnless(shutil.which("openssl"), "offline OpenSSL unavailable")
    def test_valid_signature(self):
        self.assertEqual(self.verify(DOMAIN + self.manifest, self.signature, self.key), 0)

    @unittest.skipUnless(shutil.which("openssl"), "offline OpenSSL unavailable")
    def test_mutated_signature_and_manifest_are_refused(self):
        self.assertNotEqual(self.verify(DOMAIN + self.manifest, bytes([self.signature[0] ^ 1]) + self.signature[1:], self.key), 0)
        changed = self.manifest.replace(b'"sequence":2', b'"sequence":3')
        self.assertNotEqual(changed, self.manifest)
        self.assertNotEqual(self.verify(DOMAIN + changed, self.signature, self.key), 0)

    @unittest.skipUnless(shutil.which("openssl"), "offline OpenSSL unavailable")
    def test_other_domain_is_refused(self):
        self.assertNotEqual(self.verify(b"autoference:research:fixture:v1\0" + self.manifest, self.signature, self.key), 0)
        self.assertNotEqual(self.verify(self.manifest, self.signature, self.key), 0)

    def test_mldsa_vector_has_the_standard_sizes(self):
        vector = json.loads(MLDSA_FIXTURE.read_text(encoding="utf-8"))
        self.assertEqual(vector["purpose"], self.vector["purpose"])
        self.assertEqual((vector["algorithm"], vector["manifest_from"]), ("ML-DSA-65", FIXTURE.name))
        self.assertEqual(len(bytes.fromhex(vector["signature_hex"])), 3309)
        key = base64.b64decode("".join(vector["public_key_pem"].splitlines()[1:-1]), validate=True)
        self.assertEqual(len(key), 22 + 1952)

    @unittest.skipUnless(openssl_has_mldsa(), "needs OpenSSL 3.5 or newer")
    def test_mldsa_signature_and_refusals(self):
        vector = json.loads(MLDSA_FIXTURE.read_text(encoding="utf-8"))
        key, signature = vector["public_key_pem"].encode("ascii"), bytes.fromhex(vector["signature_hex"])
        message = MLDSA_DOMAIN + self.manifest
        self.assertEqual(self.verify(message, signature, key), 0)
        with tempfile.TemporaryDirectory() as directory:
            private = Path(directory) / "other"
            subprocess.run(["openssl", "genpkey", "-algorithm", "ML-DSA-65", "-out", str(private)],
                           check=True, capture_output=True, timeout=15)
            other = subprocess.run(["openssl", "pkey", "-in", str(private), "-pubout"],
                                   check=True, capture_output=True, timeout=15).stdout
        changed = message.replace(b'"sequence":2', b'"sequence":3')
        self.assertNotEqual(changed, message)
        # A signature that is right for its own key and message must still not pass here.
        self.assertEqual(self.verify(DOMAIN + self.manifest, self.signature, self.key), 0)
        for name, refused in {
            "changed signature": (message, bytes([signature[0] ^ 1]) + signature[1:], key),
            "short signature": (message, signature[:-1], key),
            "changed manifest": (changed, signature, key),
            "Ed25519 domain": (DOMAIN + self.manifest, signature, key),
            "other key": (message, signature, other),
            "Ed25519 signature": (DOMAIN + self.manifest, self.signature, key),
            "Ed25519 key": (message, signature, self.key),
        }.items():
            with self.subTest(name):
                self.assertNotEqual(self.verify(*refused), 0)


if __name__ == "__main__":
    unittest.main()
