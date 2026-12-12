"""Software fixtures for least-privilege Debian package lifecycle boundaries."""
import hashlib
import io
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import unittest

from tools.essential_package_lifecycle import BINARY, BLOCK, audit_members, digest, exercise


def member(name, mode=0o644, type_=tarfile.REGTYPE):
    item = tarfile.TarInfo(name)
    item.mode = mode
    item.type = type_
    return item


class PackageLayoutTests(unittest.TestCase):
    def test_metadata_is_never_exempt_and_errors_identify_only_the_entry(self):
        plugin = member("usr/lib/autoference-essential/libgsttauriasset.so")
        plugin.pax_headers["comment"] = "/" + "home/" + "fixture/build"
        with self.assertRaisesRegex(ValueError, "^Private build path in package$"):
            audit_members([member(BINARY), plugin])
        with self.assertRaisesRegex(ValueError, "^Unexpected installation file at archive entry 2$"):
            audit_members([member(BINARY), member("usr/bin/untrusted-fixture")])

    def test_private_paths_fail_without_disclosing_member_content(self):
        from tools.essential_package_lifecycle import audit_payload
        path = "/" + "home/" + "fixture/.cargo/registry/source.rs"
        for name in (BINARY, "control", "usr/lib/autoference-essential/libgsttauriasset.so"):
            for encoding in ("utf-8", "utf-16le", "utf-16be"):
                for case, value in enumerate((path, "/Users/" + "fixture/src", "C:\\Users\\" + "fixture\\src")):
                    with self.subTest(member=name, encoding=encoding, case=case):
                        with self.assertRaisesRegex(ValueError, "^Private build path in package$"):
                            audit_payload(name, b"normal\0" + value.encode(encoding) + b"\0")
        audit_payload(BINARY, b"/autoference-cargo/registry/source.rs")

    def test_partial_reads_preserve_hash_and_both_wide_path_orders(self):
        class ShortReader(io.BytesIO):
            def read(self, size=-1):
                if not 0 < size <= BLOCK:
                    raise AssertionError("unbounded member read")
                return super().read(min(3, size))

        payload = b"safe\0fixture"
        self.assertEqual(digest(ShortReader(payload), len(payload), member_name=BINARY),
                         (len(payload), hashlib.sha256(payload).hexdigest()))
        for length in (len(payload) - 1, len(payload) + 1):
            with self.assertRaises(ValueError):
                digest(ShortReader(payload), length, member_name=BINARY)
        for encoding in ("utf-16le", "utf-16be"):
            payload = ("C:\\" + "Users\\" + "fixture\\src").encode(encoding)
            with self.subTest(encoding=encoding), self.assertRaisesRegex(ValueError, "^Private build path"):
                digest(ShortReader(payload), len(payload), member_name=BINARY)

    def test_allowed_application_files(self):
        self.assertEqual(audit_members([
            member("./usr/bin/autoference-essential", 0o755),
            member("usr/share/applications/Autoference Essential.desktop"),
            member("usr/share/icons/hicolor/128x128/apps/autoference-essential.png"),
            member("usr/lib/Autoference Essential/libgsttauriasset-x86_64.so"),
        ]), {BINARY, "usr/share/applications/Autoference Essential.desktop",
              "usr/share/icons/hicolor/128x128/apps/autoference-essential.png",
              "usr/lib/Autoference Essential/libgsttauriasset-x86_64.so"})

    def test_host_or_unsafe_paths_refused(self):
        for name in ("/usr/bin/autoference-essential", "usr/../etc/sysctl.conf", "usr/bin/other",
                     "usr/lib/systemd/system/autoference.service", "etc/xdg/autostart/autoference.desktop",
                     "home/fixture/model", "usr/lib/autoference-essential/../../other"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                audit_members([member(BINARY), member(name)])

    def test_privilege_links_duplicates_and_empty_directories_refused(self):
        for extra in (member(BINARY), member("usr/lib/autoference-essential/link", type_=tarfile.SYMTYPE),
                      member("usr/lib/autoference-essential/setuid", 0o4755),
                      member("usr/lib/autoference-essential/writable", 0o664),
                      member("etc/systemd", 0o755, tarfile.DIRTYPE),
                      member(".", 0o777, tarfile.DIRTYPE)):
            with self.subTest(name=extra.name), self.assertRaises(ValueError):
                audit_members([member(BINARY), extra])

    def test_control_scripts_and_missing_binary_refused(self):
        self.assertEqual(audit_members([member("control"), member("md5sums")], control=True),
                         {"control", "md5sums"})
        for name in ("postinst", "prerm", "triggers", "conffiles"):
            with self.subTest(name=name), self.assertRaises(ValueError):
                audit_members([member("control"), member(name)], control=True)
        with self.assertRaises(ValueError):
            audit_members([member("usr/share/applications/Autoference Essential.desktop")])


@unittest.skipUnless(hasattr(os, "geteuid") and os.geteuid() != 0 and shutil.which("dpkg-deb")
                     and shutil.which("dpkg-query"), "Requires unprivileged Debian package tooling")
class DpkgLifecycleTests(unittest.TestCase):
    def test_unprivileged_unpack_remove_purge_preservation(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            source = root / "source"
            control = source / "DEBIAN/control"
            control.parent.mkdir(parents=True)
            control.write_text("Package: autoference-essential\nVersion: 0.1.0\nArchitecture: amd64\n"
                               "Maintainer: fixture <fixture@example.invalid>\nDescription: software fixture\n"
                               "Depends: libwebkit2gtk-4.1-0, libgtk-3-0\n", encoding="ascii")
            executable = source / BINARY
            executable.parent.mkdir(parents=True)
            executable.write_bytes(b"not an executable; synthetic fixture")
            for path in [source, *source.rglob("*")]:
                path.chmod(0o755 if path.is_dir() or path == executable else 0o644)
            package = root / "Autoference Essential_fixture_amd64.deb"
            subprocess.run(["dpkg-deb", "--root-owner-group", "--build", str(source), str(package)],
                           check=True, capture_output=True, timeout=30)
            self.assertEqual(exercise(package), 1)


if __name__ == "__main__":
    unittest.main()
