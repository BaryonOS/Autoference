"""Software fixtures for least-privilege Debian package lifecycle boundaries."""
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import tempfile
import unittest

from tools.essential_package_lifecycle import BINARY, audit_members, exercise


def member(name, mode=0o644, type_=tarfile.REGTYPE):
    item = tarfile.TarInfo(name)
    item.mode = mode
    item.type = type_
    return item


class PackageLayoutTests(unittest.TestCase):
    def test_private_paths_fail_without_disclosing_member_content(self):
        from tools.essential_package_lifecycle import audit_payload
        path = "/" + "home/" + "fixture/.cargo/registry/source.rs"
        for name in (BINARY, "control", "usr/lib/autoference-essential/libgsttauriasset.so"):
            for content in (path.encode(), path.encode("utf-16le"),
                            b"/Users/" + b"fixture/src", b"C:\\Users\\" + b"fixture\\src"):
                with self.assertRaisesRegex(ValueError, "^Private build path in package$"):
                    audit_payload(name, b"normal\0" + content + b"\0")
        audit_payload(BINARY, b"/autoference-cargo/registry/source.rs")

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
