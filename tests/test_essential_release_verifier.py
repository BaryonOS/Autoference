"""The release check only verifies, with the stable interface: docs/architecture/essential-release-trust.md."""

import re
import unittest
from pathlib import Path

try:
    import tomllib
except ImportError:  # Python 3.10
    tomllib = None

ROOT = Path(__file__).resolve().parents[1]
CRATE = ROOT / "native/release-trust"


@unittest.skipUnless(tomllib, "Reading the manifests needs Python 3.11 or later")
class ReleaseVerifier(unittest.TestCase):
    def test_the_library_is_locked_without_experimental_parts(self) -> None:
        manifest = tomllib.loads((CRATE / "Cargo.toml").read_text("utf-8"))
        del manifest["package"]
        self.assertEqual(manifest, {
            "dependencies": {"aws-lc-rs": {"version": "=1.20.0", "default-features": False,
                                           "features": ["non-fips", "prebuilt-nasm"]}},
            "dev-dependencies": {"serde_json": "=1.0.157"}})

    def test_the_locked_source_is_built(self) -> None:
        settings = tomllib.loads((ROOT / ".cargo/config.toml").read_text("utf-8"))
        self.assertEqual(settings["env"]["AWS_LC_SYS_USE_SYSTEM"], {"value": "0", "force": True})

    def test_only_this_crate_uses_the_library_and_only_to_verify(self) -> None:
        files = [path for folder in ("native", "essential/src-tauri")
                 for path in (ROOT / folder).rglob("*") if path.suffix == ".rs" or path.name == "Cargo.toml"]
        users = {path.relative_to(ROOT).as_posix() for path in files
                 if "target" not in path.parts and re.search(r"aws[-_]lc", path.read_text("utf-8"))}
        self.assertEqual(users, {"native/release-trust/Cargo.toml", "native/release-trust/src/lib.rs"})
        lines = [line for line in (CRATE / "src/lib.rs").read_text("utf-8").splitlines() if "aws_lc" in line]
        self.assertEqual(lines, ["use aws_lc_rs::signature::{UnparsedPublicKey, ML_DSA_65};"])


if __name__ == "__main__":
    unittest.main()
