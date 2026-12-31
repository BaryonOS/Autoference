"""The release check only verifies, with the stable interface: docs/architecture/essential-release-trust.md."""

import re
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CRATE = ROOT / "native/release-trust"


class ReleaseVerifier(unittest.TestCase):
    def test_the_library_is_locked_without_experimental_parts(self) -> None:
        manifest = tomllib.loads((CRATE / "Cargo.toml").read_text("utf-8"))
        self.assertEqual(manifest["dependencies"], {"aws-lc-rs": {
            "version": "=1.20.0", "default-features": False, "features": ["non-fips", "prebuilt-nasm"]}})

    def test_only_this_crate_uses_the_library_and_only_to_verify(self) -> None:
        files = [path for folder in ("native", "essential/src-tauri")
                 for path in (ROOT / folder).rglob("*") if path.suffix == ".rs" or path.name == "Cargo.toml"]
        users = {path.relative_to(ROOT).as_posix() for path in files
                 if "target" not in path.parts and re.search(r"aws[-_]lc", path.read_text("utf-8"))}
        self.assertEqual(users, {"native/release-trust/Cargo.toml", "native/release-trust/src/lib.rs"})
        used = re.findall(r"aws_lc_rs::[^;]+", (CRATE / "src/lib.rs").read_text("utf-8"))
        self.assertEqual(used, ["aws_lc_rs::signature::{UnparsedPublicKey, ML_DSA_65}"])


if __name__ == "__main__":
    unittest.main()
