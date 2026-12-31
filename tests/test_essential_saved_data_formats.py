"""An older version recognises the databases of a newer one: docs/architecture/essential-saved-data-formats.md."""

import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FOLDERS = ("native/storage/src", "native/models/src", "essential/src-tauri/src")


def release_code() -> dict[str, str]:
    files = [path for folder in FOLDERS for path in sorted((ROOT / folder).rglob("*.rs"))]
    return {str(path.relative_to(ROOT)): path.read_text("utf-8").split("#[cfg(test)]")[0]
            for path in files if "tests" not in path.parts and path.name != "tests.rs"}


class SavedDataFormats(unittest.TestCase):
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
        self.assertIn("preferences-v1.sqlite3", names)
        self.assertEqual([name for name in names if not name.endswith(".sqlite3")], [])

    def test_sqlite_does_not_encrypt(self) -> None:
        for manifest in ("native/Cargo.toml", "native/storage/Cargo.toml", "essential/src-tauri/Cargo.toml"):
            self.assertNotRegex((ROOT / manifest).read_text("utf-8"), r"sqlcipher|sqlite3mc", manifest)


if __name__ == "__main__":
    unittest.main()
