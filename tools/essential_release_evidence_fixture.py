"""Offline development-only Ed25519 exercise over observed build evidence.

Uses trusted, quiescent CI output paths and a disposable key. Not a release
signature format, runtime verifier, trust root, publication or signing authority.
"""
import argparse
import hashlib
import json
from pathlib import Path
import shutil
import stat
import subprocess
import tempfile

from tools.essential_release_manifest import LOCKFILES, TARGET, build_manifest, manifest_bytes
from tools.essential_release_sbom import build_sbom

DOMAIN = b"autoference:essential:build-evidence-test:v1\0"
MAX_METADATA = 8 * 1024 * 1024
MAX_PACKAGE = 64 * 1024 * 1024


def require_file(path: Path, limit: int) -> None:
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or not 0 < info.st_size <= limit:
        raise ValueError("Expected a nonempty bounded regular fixture input")


def matches_bytes(path: Path, expected: bytes) -> None:
    require_file(path, MAX_METADATA)
    with path.open("rb") as stream:
        if stream.read(len(expected) + 1) != expected:
            raise ValueError("Development evidence does not match observed input")


def observe(root: Path, artifact: Path, metadata: Path, source: str) -> tuple[bytes, bytes]:
    require_file(artifact, MAX_PACKAGE)
    for relative in LOCKFILES:
        require_file(root / relative, MAX_METADATA)
    manifest = build_manifest(root, artifact, source, TARGET)
    bom = build_sbom(root, source)
    props = {row["name"]: row["value"] for row in bom["metadata"]["properties"]}
    for row in manifest["lockfiles"]:
        if props.get("autoference:lock-sha256:" + row["path"]) != row["sha256"]:
            raise ValueError("Manifest and SBOM disagree on locked input bytes")
    manifest_raw = manifest_bytes(manifest)
    bom_raw = (json.dumps(bom, sort_keys=True, indent=2, ensure_ascii=True) + "\n").encode("ascii")
    matches_bytes(metadata / "manifest.json", manifest_raw)
    matches_bytes(metadata / "build-inputs.cdx.json", bom_raw)
    return manifest_raw, bom_raw


def message(manifest: bytes, bom: bytes) -> bytes:
    return DOMAIN + hashlib.sha256(manifest).digest() + hashlib.sha256(bom).digest()


def exercise(manifest: bytes, bom: bytes) -> dict:
    executable = shutil.which("openssl")
    if executable is None:
        raise ValueError("OpenSSL unavailable for offline signature fixture")
    with tempfile.TemporaryDirectory(prefix="essential-evidence-test-") as directory:
        root = Path(directory)
        private, public = root / "fixture.pem", root / "public.pem"
        wrong_private, wrong_public = root / "other.pem", root / "other-public.pem"
        payload, signature = root / "message", root / "signature"

        def run(*args, check=True):
            return subprocess.run([executable, *map(str, args)], check=check,
                                  capture_output=True, timeout=15).returncode

        for key, pin in ((private, public), (wrong_private, wrong_public)):
            run("genpkey", "-algorithm", "ED25519", "-out", key)
            run("pkey", "-in", key, "-pubout", "-out", pin)
        signed = message(manifest, bom)
        payload.write_bytes(signed)
        run("pkeyutl", "-sign", "-rawin", "-inkey", private, "-in", payload, "-out", signature)
        original = signature.read_bytes()
        if len(original) != 64:
            raise ValueError("Unexpected Ed25519 signature size")

        def verify(data, sig=original, key=public):
            payload.write_bytes(data)
            signature.write_bytes(sig)
            status = run("pkeyutl", "-verify", "-pubin", "-inkey", key, "-rawin", "-in", payload,
                         "-sigfile", signature, check=False)
            if status not in (0, 1):
                raise ValueError("Unexpected offline verification process status")
            return status == 0

        if not verify(signed):
            raise ValueError("Offline build-evidence signature failed")
        negatives = {
            "changed_manifest": message(manifest + b"\n", bom),
            "changed_sbom": message(manifest, bom + b"\n"),
            "wrong_domain": b"wrong-domain\0" + signed[len(DOMAIN):],
            "missing_domain": signed[len(DOMAIN):],
        }
        if (any(verify(data) for data in negatives.values())
                or verify(signed, bytes([original[0] ^ 1]) + original[1:])
                or verify(signed, key=wrong_public)):
            raise ValueError("Offline build-evidence signature accepted altered input")
        # A negative result is not meaningful if the verification tool or
        # fixture became unavailable after the initial positive control.
        if not verify(signed):
            raise ValueError("Offline build-evidence signature positive control failed")
        # Only the results are returned: no key material or signature persists.
        return {
            "scope": "ephemeral-software-only-build-evidence-signature-test-v1",
            "manifest_sha256": hashlib.sha256(manifest).hexdigest(),
            "sbom_sha256": hashlib.sha256(bom).hexdigest(),
            "message_sha256": hashlib.sha256(signed).hexdigest(),
            "valid_signature_verified": True,
            "negative_cases_refused": sorted([*negatives, "changed_signature", "wrong_public_key"]),
        }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--artifact", type=Path, required=True)
    parser.add_argument("--metadata", type=Path, required=True)
    parser.add_argument("--source-commit", required=True)
    args = parser.parse_args()
    try:
        observed = observe(args.root, args.artifact, args.metadata, args.source_commit)
        print(json.dumps(exercise(*observed), sort_keys=True, indent=2))
    except (OSError, ValueError, TypeError, KeyError, subprocess.SubprocessError):
        # OS/subprocess exceptions can include runner paths, including the
        # private temporary key directory. Keep public CI logs path-free.
        parser.exit(1, "Build-evidence signature fixture failed or refused its inputs\n")


if __name__ == "__main__":
    main()
