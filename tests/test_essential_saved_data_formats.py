"""An older version recognises the databases of a newer one: docs/architecture/essential-saved-data-formats.md."""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TEST_MODULE = re.compile(r"^#\[cfg\((?:all\()?test\b[^\n]*\n(?:pub(?:\(\w+\))? )?mod \w+ \{(?:[ \t]*\}|[ \t]*\n.*?^\})", re.M | re.S)
FOLDERS = ("native/storage/src", "native/models/src", "essential/src-tauri/src")


def release_code() -> dict[str, str]:
    files = [path for folder in FOLDERS for path in sorted((ROOT / folder).rglob("*.rs"))]
    # Without the test modules; other test-only items stand between the code of the release.
    return {str(path.relative_to(ROOT)): TEST_MODULE.sub("", path.read_text("utf-8"))
            for path in files if "tests" not in path.relative_to(ROOT).parts and path.name != "tests.rs"}


class SavedDataFormats(unittest.TestCase):
    def test_only_whole_test_modules_are_left_out(self) -> None:
        for module in ("mod tests {}", "mod tests {\n    fn a() {\n    }\n}"):
            code = f"#[cfg(test)]\n{module}\nfn kept() {{\n}}\n"
            self.assertEqual(TEST_MODULE.sub("", code).strip(), "fn kept() {\n}", module)
        self.assertIn("kept", TEST_MODULE.sub("", "#[cfg(test)]\nmod tests {} fn kept() {}\n"))
        # Code on the opening line: nothing is left out, so too much is checked and not too little.
        code = "#[cfg(test)]\nmod tests { fn a() {}\n    fn b() {\n    }\n}\n"
        self.assertEqual(TEST_MODULE.sub("", code), code)

    def test_every_database_can_be_recognised(self) -> None:
        owners: dict[int, str] = {}
        for name, code in release_code().items():
            constants = re.findall(r"const (?:APP_ID|APPLICATION_ID)\s*:\s*i64\s*=\s*(\w+)", code)
            written = re.findall(r"application_id\s*=\s*(\w+)", code)
            for number in {int(value, 0) for value in constants + written}:
                self.assertIn(number >> 16, (0x4155, 0x4146), f"{name}: {number:#x}")
                self.assertNotIn(number, owners, f"{name} and {owners.get(number)}")
                owners[number] = name
        self.assertGreaterEqual(len(owners), 11)

    def test_every_database_has_the_extension_that_is_looked_for(self) -> None:
        names = {found for code in release_code().values()
                 for found in re.findall(r'"([\w-]+\.(?:sqlite\w*|db))"', code)}
        # The last two come after a test-only item in their file.
        self.assertLessEqual({"preferences-v1.sqlite3", "cold-cpu.sqlite3", "runtime-journal-v1.sqlite3"}, names)
        self.assertEqual([name for name in names if not name.endswith(".sqlite3")], [])

    def test_sqlite_does_not_encrypt(self) -> None:
        manifests = [ROOT / "essential/src-tauri/Cargo.toml", ROOT / "native/Cargo.toml", *(ROOT / "native").glob("*/Cargo.toml")]
        self.assertIn(ROOT / "native/storage/Cargo.toml", manifests)
        for manifest in manifests:
            self.assertNotRegex(manifest.read_text("utf-8"), r"sqlcipher|sqlite3mc", str(manifest))


if __name__ == "__main__":
    unittest.main()
