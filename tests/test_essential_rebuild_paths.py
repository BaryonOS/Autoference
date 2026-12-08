"""Software-only path-probe fixtures; no real release or compiler claims."""
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from tools.essential_rebuild_paths import AMBIENT_FLAGS, REMAPPED, build_flag, compare, remap_flag


def executable_bytes(*chunks):
    header = bytearray(64)
    header[:7] = b"\x7fELF\x02\x01\x01"
    header[18:20] = (62).to_bytes(2, "little")
    return bytes(header) + b"\0".join(chunks)


class BuildPathTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name).resolve()
        self.a = self.root / "first source"
        self.b = self.root / "second source"
        self.a.mkdir()
        self.b.mkdir()
        self.first = self.root / "first.elf"
        self.second = self.root / "second.elf"
        self.first.write_bytes(executable_bytes())
        self.second.write_bytes(executable_bytes())

    def compare(self):
        return compare(self.first, self.second, self.a, self.b)

    def test_flag_is_one_argument_with_stable_destination(self):
        self.assertEqual(remap_flag(self.a), f"--remap-path-prefix={self.a}={REMAPPED}")
        self.assertEqual(remap_flag(self.b).rsplit("=", 1)[1], REMAPPED)
        self.assertNotIn("\x1f", remap_flag(self.a))

    def test_ambient_compiler_flag_sources_are_not_replaced(self):
        self.assertEqual(build_flag(self.a, {}), remap_flag(self.a))
        for name in AMBIENT_FLAGS:
            for value in ("", "-C opt-level=1"):
                with self.subTest(name=name, value=value), self.assertRaises(ValueError):
                    build_flag(self.a, {name: value})

    def test_counts_hashes_and_no_path_disclosure(self):
        first = executable_bytes(f"{self.a}/src/a.rs".encode(), f"{self.a}/src/b.rs".encode(),
                                 f"{self.b}/src/c.rs".encode())
        second = executable_bytes(f"{REMAPPED}/src/a.rs".encode())
        self.first.write_bytes(first)
        self.second.write_bytes(second)
        result = self.compare()
        self.assertEqual(result["first"]["sha256"], hashlib.sha256(first).hexdigest())
        self.assertEqual(result["second"]["size_bytes"], len(second))
        self.assertEqual(result["first"]["path_prefix_occurrences"],
                         {"first_checkout": 2, "second_checkout": 1, "remapped": 0})
        self.assertEqual(result["second"]["path_prefix_occurrences"],
                         {"first_checkout": 0, "second_checkout": 0, "remapped": 1})
        self.assertNotIn(str(self.root), json.dumps(result))

    def test_prefix_does_not_match_sibling_name(self):
        self.first.write_bytes(executable_bytes(f"{self.a}-other/src/a.rs".encode()))
        self.assertEqual(self.compare()["first"]["path_prefix_occurrences"]["first_checkout"], 0)

    def test_non_elf_wrong_arch_and_size_refused(self):
        wrong_arch = bytearray(executable_bytes())
        wrong_arch[18:20] = (183).to_bytes(2, "little")
        for data in (b"", b"not an ELF", bytes(wrong_arch)):
            self.first.write_bytes(data)
            with self.assertRaises(ValueError):
                self.compare()
        self.first.write_bytes(executable_bytes(b"extra"))
        with patch("tools.essential_rebuild_paths.MAX_BINARY", 64):
            with self.assertRaises(ValueError):
                self.compare()

    def test_invalid_or_overlapping_roots_refused(self):
        for root in (Path("relative"), Path("/"), self.first):
            with self.subTest(root=root), self.assertRaises(ValueError):
                remap_flag(root)
        for name in ("ambiguous=path", "control\x1fpath"):
            path = self.root / name
            path.mkdir()
            with self.assertRaises(ValueError):
                remap_flag(path)
        nested = self.a / "nested"
        nested.mkdir()
        for root in (self.a, nested):
            with self.assertRaises(ValueError):
                compare(self.first, self.second, self.a, root)

    def test_nonregular_output_refused(self):
        with self.assertRaises(ValueError):
            compare(self.root, self.second, self.a, self.b)
        link = self.root / "link.elf"
        try:
            link.symlink_to(self.first)
        except (OSError, NotImplementedError):
            self.skipTest("Symlink unavailable on local platform")
        with self.assertRaises(ValueError):
            compare(link, self.second, self.a, self.b)


if __name__ == "__main__":
    unittest.main()
