"""Software-only path-probe fixtures; no real release or compiler claims."""
import hashlib
import json
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch

from tools.essential_rebuild_paths import (
    AMBIENT_FLAGS, REMAPPED, build_flag, compare, compare_sections, remap_flag, section_evidence,
)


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

    def test_remaps_configured_and_resolved_cargo_prefixes(self):
        cargo = self.b / ".cargo"
        cargo.mkdir()
        alias = self.root / "linked home"
        alias.symlink_to(self.b, target_is_directory=True)
        for env in ({"HOME": str(alias)}, {"CARGO_HOME": str(alias / ".cargo")}):
            self.assertEqual(build_flag(self.a, env).split("\x1f"), [
                f"--remap-path-prefix={alias / '.cargo'}=/autoference-cargo",
                f"--remap-path-prefix={cargo}=/autoference-cargo", remap_flag(self.a)])
        for name in ("unsafe=alias", "unsafe\x1falias"):
            bad = self.root / name
            bad.symlink_to(cargo, target_is_directory=True)
            with self.assertRaises(ValueError):
                build_flag(self.a, {"CARGO_HOME": str(bad)})

    def test_remaps_default_and_explicit_cargo_roots_without_flag_injection(self):
        cargo = self.b / ".cargo"
        for env in ({"HOME": str(self.b)}, {"CARGO_HOME": str(cargo)}):
            with self.assertRaisesRegex(ValueError, "^Cargo home must resolve to an existing directory$"):
                build_flag(self.a, env)
        cargo.mkdir()
        for env in ({"HOME": str(self.b)}, {"CARGO_HOME": str(cargo)}):
            self.assertEqual(build_flag(self.a, env).split("\x1f"), [
                f"--remap-path-prefix={cargo}=/autoference-cargo", remap_flag(self.a)])
        for bad in ("", "relative", "/", str(self.a), "bad\x1f-Copt-level=1"):
            with self.subTest(case=bad), self.assertRaises(ValueError):
                build_flag(self.a, {"CARGO_HOME": bad})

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


def section_fixture(code=b"CODE", names=b"\0.text\0.bss\0.shstrtab\0"):
    header = bytearray(executable_bytes())
    header[16:18] = (3).to_bytes(2, "little")
    table_offset = 64 + len(code) + len(names)
    struct.pack_into("<Q", header, 40, table_offset)
    struct.pack_into("<HHH", header, 58, 64, 4, 3)

    def section(name, kind, address, offset, size):
        return struct.pack("<IIQQQQIIQQ", name, kind, 0, address, offset, size, 0, 0, 1, 0)

    return bytearray(header + code + names + bytes(64)
                     + section(1, 1, 4096, 64, len(code))
                     + section(7, 8, 8192, 1 << 60, 128)
                     + section(12, 3, 0, 64 + len(code), len(names)))


class ElfSectionTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def write(self, name, data):
        file = self.root / name
        file.write_bytes(data)
        return file, hashlib.sha256(data).hexdigest()

    def test_hashes_sections_and_reports_nobits_without_file_bytes(self):
        first, first_hash = self.write("first", section_fixture())
        second, second_hash = self.write("second", section_fixture(b"EDIT"))
        report = compare_sections(first, second, first_hash, second_hash)
        a, b = report["first"], report["second"]
        self.assertEqual((a["sha256"], b["sha256"]), (first_hash, second_hash))
        self.assertEqual(a["sections"][".text"]["sha256"], hashlib.sha256(b"CODE").hexdigest())
        self.assertNotEqual(a["sections"][".text"]["sha256"], b["sections"][".text"]["sha256"])
        self.assertEqual(a["sections"][".shstrtab"], b["sections"][".shstrtab"])
        self.assertEqual(a["sections"][".bss"], {
            "type": 8, "address": 8192, "offset": None, "size_bytes": 128, "sha256": None,
        })
        self.assertNotIn(str(self.root), json.dumps(report))

    def test_accepts_uppercase_digest_and_preserves_duplicate_name_ordinals(self):
        data = section_fixture()
        table_offset = struct.unpack_from("<Q", data, 40)[0]
        struct.pack_into("<I", data, table_offset + 3 * 64, 1)
        file, digest = self.write("duplicate-names", data)
        report = section_evidence(file, digest.upper())
        self.assertEqual(report["sha256"], digest)
        self.assertEqual(report["sections"][".text"]["sha256"], hashlib.sha256(b"CODE").hexdigest())
        self.assertEqual(report["sections"][".text#2"]["sha256"],
                         hashlib.sha256(b"\0.text\0.bss\0.shstrtab\0").hexdigest())

    def test_reports_unnamed_long_and_private_section_names_with_safe_keys(self):
        names = b"\0.text\0.bss\0.shstrtab\0"
        for raw, expected in (
            (b"", "@unnamed"),
            (b".text." + b"x" * 150, None),
            (b"/private/build/name", None),
        ):
            with self.subTest(raw=raw):
                data = section_fixture(names=names + raw + b"\0")
                table_offset = struct.unpack_from("<Q", data, 40)[0]
                struct.pack_into("<I", data, table_offset + 64, len(names) if raw else 0)
                report = section_evidence(*self.write("named", data))
                key = expected or "@" + hashlib.sha256(raw).hexdigest()
                self.assertEqual(report["sections"][key]["sha256"], hashlib.sha256(b"CODE").hexdigest())

    def test_refuses_wrong_pair_digest_and_incomplete_tables(self):
        first, first_hash = self.write("first", section_fixture())
        other, other_hash = self.write("other", section_fixture(b"EDIT"))
        with self.assertRaisesRegex(ValueError, "recorded rebuild digest"):
            compare_sections(first, other, first_hash, first_hash)
        self.assertNotEqual(other_hash, first_hash)
        for data in (section_fixture()[:-1], executable_bytes()):
            with self.subTest(length=len(data)), self.assertRaisesRegex(ValueError, "section table"):
                section_evidence(*self.write("bad", data))

    def test_section_count_limit_with_complete_tables(self):
        data = section_fixture() + bytes((256 - 4) * 64)
        struct.pack_into("<H", data, 60, 256)
        self.assertIn(".text", section_evidence(*self.write("within-limit", data))["sections"])
        data += bytes(64)
        struct.pack_into("<H", data, 60, 257)
        observed = self.write("too-many", data)
        with self.assertRaisesRegex(ValueError, "section table"):
            section_evidence(*observed)
        with patch("tools.essential_rebuild_paths.MAX_SECTIONS", 257):
            self.assertIn(".text", section_evidence(*observed)["sections"])

    def test_refuses_bad_section_byte_ranges_and_names(self):
        for offset in (65, 1 << 62):
            data = section_fixture()
            table_offset = struct.unpack_from("<Q", data, 40)[0]
            struct.pack_into("<Q", data, table_offset + 64 + 24, offset)
            with self.subTest(offset=offset), self.assertRaisesRegex(ValueError, "section bytes"):
                section_evidence(*self.write("bad-range", data))
        with self.assertRaisesRegex(ValueError, "section name"):
            section_evidence(*self.write("bad-name", section_fixture(names=b"\0.text\0.bss\0.shstrtab")))


if __name__ == "__main__":
    unittest.main()
