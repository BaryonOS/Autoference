"""Synthetic, software-only archive diagnostics; no physical release evidence."""
import io
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

from tools.essential_package_lifecycle import BINARY
from tools.essential_package_rebuild_diff import compare

EXTRA = "usr/share/doc/autoference-essential/NOTICE"


def build(path, entries, *, mtime=1, pax=None):
    with tarfile.open(path, "w", format=tarfile.PAX_FORMAT) as archive:
        for name, content in entries:
            member = tarfile.TarInfo(name)
            member.size = len(content)
            member.mode = 0o755 if name == BINARY else 0o644
            member.mtime = mtime
            member.pax_headers = dict(pax or {})
            archive.addfile(member, io.BytesIO(content))


class ArchiveDifferenceTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.first = Path(directory.name) / "first.tar"
        self.second = Path(directory.name) / "second.tar"
        self.entries = [(BINARY, b"binary fixture"), (EXTRA, b"notice")]
        build(self.first, self.entries)

    def test_equal_archives(self):
        build(self.second, self.entries)
        result = compare(self.first, self.second)
        self.assertTrue(result["archive_byte_equal"])
        self.assertTrue(result["member_order_equal"])
        self.assertFalse(result["changed_members"])

    def test_retention_rejects_embedded_private_paths_before_comparison(self):
        path = "/" + "home/" + "fixture/checkout"
        for entries, headers in (([(BINARY, b"x" * (1024 * 1024 - 2) + path.encode())], {}),
                                 (self.entries, {"comment": path}),
                                 ([("control", path.encode())], {})):
            build(self.second, entries, pax=headers)
            control = entries[0][0] == "control"
            build(self.first, [("control", b"fixture")] if control else self.entries)
            for index, pair in enumerate(((self.first, self.second), (self.second, self.first))):
                with self.subTest(control=control, pax=bool(headers), order=index):
                    with self.assertRaisesRegex(ValueError, "^Private build path in package$"):
                        compare(*pair, control=control)

    def test_content_and_metadata_differences(self):
        build(self.second, [(BINARY, b"changed fixture"), (EXTRA, b"notice")], mtime=2)
        result = compare(self.first, self.second)
        self.assertFalse(result["archive_byte_equal"])
        self.assertEqual(result["changed_members"], [
            {"member": BINARY, "changed_fields": ["mtime", "sha256", "size"]},
            {"member": EXTRA, "changed_fields": ["mtime"]},
        ])
        self.assertNotIn("changed fixture", str(result))

    def test_order_and_removal_are_distinct(self):
        build(self.second, self.entries[::-1])
        result = compare(self.first, self.second)
        self.assertFalse(result["member_order_equal"])
        self.assertFalse(result["changed_members"])
        build(self.second, self.entries[:1])
        self.assertEqual(compare(self.first, self.second)["removed_members"], [EXTRA])

    def test_pax_values_are_not_disclosed(self):
        build(self.second, self.entries, pax={"comment": "fixture-private-value"})
        result = compare(self.first, self.second)
        self.assertEqual(result["changed_members"][0]["changed_fields"], ["pax_headers"])
        self.assertNotIn("fixture-private-value", str(result))

    def test_extra_padding_is_unexplained_raw_difference(self):
        self.second.write_bytes(self.first.read_bytes() + b"\0" * 512)
        result = compare(self.first, self.second)
        self.assertTrue(result["unexplained_raw_difference"])
        self.assertFalse(result["archive_byte_equal"])

    def test_layout_and_duplicate_refusal(self):
        for entries in (self.entries + [(BINARY, b"duplicate")],
                        self.entries + [("usr/lib/systemd/system/other.service", b"fixture")],
                        self.entries + [("../outside", b"fixture")]):
            build(self.second, entries)
            with self.assertRaises(ValueError):
                compare(self.first, self.second)

    def test_control_scope_and_limits(self):
        build(self.first, [("control", b"fixture")])
        build(self.second, [("control", b"changed")])
        self.assertFalse(compare(self.first, self.second, control=True)["archive_byte_equal"])
        with self.assertRaises(ValueError):
            compare(self.first, self.second)
        with patch("tools.essential_package_rebuild_diff.MAX_BYTES", 512):
            with self.assertRaises(ValueError):
                compare(self.first, self.second, control=True)
        build(self.second, [("control", b"fixture"), ("md5sums", b"fixture")])
        with patch("tools.essential_package_rebuild_diff.MAX_MEMBERS", 1):
            with self.assertRaises(ValueError):
                compare(self.first, self.second, control=True)


if __name__ == "__main__":
    unittest.main()
