"""Synthetic package-download fixtures, not native package/startup evidence."""
import hashlib
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
from unittest import TestCase, main, mock, skipIf, skipUnless

from tools.essential_package_development_bundle import RELEASE, TARGETS, build_bundle


@skipUnless(shutil.which("git"), "Git is required for checkout binding")
class EssentialDevelopmentBundleTests(TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name) / "source"
        self.root.mkdir()
        subprocess.run(["git", "init", "--quiet", str(self.root)], check=True)
        self.output = Path(self.directory.name) / "download"
        self.config = self.root / "essential/src-tauri/tauri.conf.json"
        self.config.parent.mkdir(parents=True)
        self.config.write_text('{"version":"0.1.0"}', encoding="ascii")
        repository = Path(__file__).resolve().parents[1]
        (self.root / "essential/.gitignore").write_bytes(
            (repository / "essential/.gitignore").read_bytes())
        (self.config.parent / ".gitignore").write_bytes(
            (repository / "essential/src-tauri/.gitignore").read_bytes())
        self.tracked = self.root / "essential/frontend-src/app.ts"
        self.tracked.parent.mkdir(parents=True)
        self.tracked.write_text("export const fixture = 1;\n", encoding="ascii")
        self.commit_fixture()

    def commit_fixture(self):
        subprocess.run(["git", "-C", str(self.root), "add", "--all"], check=True)
        subprocess.run(["git", "-C", str(self.root), "-c", "user.name=Fixture",
                        "-c", "user.email=fixture@example.invalid", "-c", "commit.gpgsign=false",
                        "commit", "--quiet", "-m", "Synthetic source fixture"],
                       check=True)
        self.commit = subprocess.check_output(
            ["git", "-C", str(self.root), "rev-parse", "HEAD"], text=True).strip()

    def artifact(self, relative, data=b"synthetic package bytes"):
        path = self.root / RELEASE / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        return path

    def build(self, platform="Linux", **overrides):
        args = dict(root=self.root, output=self.output, platform=platform, source_commit=self.commit,
                    target=TARGETS.get(platform, ("unsupported",))[0])
        args.update(overrides)
        return build_bundle(**args)

    def test_linux_receipt_checksums_and_allowlisted_files(self):
        package = self.artifact("bundle/deb/Autoference Essential_0.1.0_amd64.deb")
        self.artifact("unrelated-diagnostic.log", b"not for upload")
        receipt = self.build()
        self.assertEqual(receipt["source_commit"], self.commit)
        self.assertEqual(receipt["target"], "x86_64-unknown-linux-gnu")
        self.assertEqual(receipt["package_version"], "0.1.0")
        self.assertIn("Compiler host target: x86_64-unknown-linux-gnu", (self.output / "README.txt").read_text())
        self.assertEqual(receipt["artifacts"], [{"name": package.name,
            "size_bytes": package.stat().st_size,
            "sha256": hashlib.sha256(package.read_bytes()).hexdigest()}])
        self.assertEqual(json.loads((self.output / "development-build.json").read_text()), receipt)
        self.assertEqual({p.name for p in self.output.iterdir()}, {
            package.name, "README.txt", "SOURCE_COMMIT.txt", "development-build.json", "SHA256SUMS"})
        checksums = (self.output / "SHA256SUMS").read_text().splitlines()
        self.assertEqual(len(checksums), 4)
        for line in checksums:
            digest, name = line.split("  ", 1)
            self.assertEqual(digest, hashlib.sha256((self.output / name).read_bytes()).hexdigest())
        other = Path(self.directory.name) / "repeat"
        self.build(output=other)
        for path in self.output.iterdir():
            self.assertEqual(path.read_bytes(), (other / path.name).read_bytes())

    def test_windows_requires_both_msi_and_executable(self):
        self.artifact("bundle/msi/Autoference Essential_0.1.0_x64_en-US.msi")
        with self.assertRaisesRegex(ValueError, "Missing required build output"):
            self.build(platform="Windows")
        self.assertFalse(self.output.exists())
        self.artifact("autoference-essential.exe", b"synthetic executable")
        receipt = self.build(platform="Windows")
        self.assertEqual(len(receipt["artifacts"]), 2)
        self.assertEqual(receipt["platform"], "Windows")

    @skipIf(os.name == "nt", "Unix executable permissions are required")
    def test_macos_archive_preserves_executable_mode_and_is_deterministic(self):
        executable = self.artifact("bundle/macos/Autoference Essential.app/Contents/MacOS/autoference-essential")
        executable.chmod(0o755)
        self.artifact("bundle/macos/Autoference Essential.app/Contents/Info.plist", b"synthetic plist")
        receipt = self.build(platform="macOS")
        self.assertEqual(receipt["target"], "aarch64-apple-darwin")
        archive = self.output / receipt["artifacts"][0]["name"]
        with tarfile.open(archive, "r:gz") as contents:
            info = contents.getmember("Autoference Essential.app/Contents/MacOS/autoference-essential")
            self.assertEqual(stat.S_IMODE(info.mode), 0o755)
            self.assertEqual(contents.extractfile(info).read(), executable.read_bytes())
            self.assertTrue(all(not member.issym() and not member.islnk() for member in contents))
        other = Path(self.directory.name) / "repeat"
        self.build(platform="macOS", output=other)
        self.assertEqual(archive.read_bytes(), (other / archive.name).read_bytes())

    def test_missing_empty_and_duplicate_packages_refuse(self):
        with self.assertRaisesRegex(ValueError, "Missing required build output"):
            self.build()
        self.assertFalse(self.output.exists())
        directory = self.root / RELEASE / "bundle/deb"
        directory.mkdir(parents=True)
        with self.assertRaises(ValueError):
            self.build()
        package = self.artifact("bundle/deb/one.deb", b"")
        with self.assertRaises(ValueError):
            self.build()
        package.write_bytes(b"first")
        self.artifact("bundle/deb/two.deb", b"second")
        with self.assertRaises(ValueError):
            self.build()
        self.assertFalse(self.output.exists())

    def test_missing_macos_executable_refuses_and_removes_incomplete_bundle(self):
        self.artifact("bundle/macos/Autoference Essential.app/Contents/Info.plist", b"synthetic plist")
        with self.assertRaisesRegex(ValueError, "Missing required build output"):
            self.build(platform="macOS")
        self.assertFalse(self.output.exists())

    def test_platform_target_mismatch_and_invalid_version_refuse(self):
        self.artifact("bundle/deb/one.deb")
        for target in ("aarch64-unknown-linux-gnu", "x86_64-pc-windows-msvc", "unknown"):
            with self.subTest(target=target), self.assertRaises(ValueError):
                self.build(target=target)
        for config in ({}, {"version": 1}, {"version": "invalid"}, []):
            self.config.write_text(json.dumps(config), encoding="ascii")
            self.commit_fixture()
            with self.subTest(config=config), self.assertRaises(ValueError):
                self.build()
        self.assertFalse(self.output.exists())

    def test_unstaged_tracked_source_refuses_receipt(self):
        self.artifact("bundle/deb/one.deb")
        self.tracked.write_text("export const fixture = 2;\n", encoding="ascii")
        with self.assertRaisesRegex(ValueError, "clean index and working tree"):
            self.build()
        self.assertFalse(self.output.exists())

    def test_staged_source_refuses_receipt(self):
        self.artifact("bundle/deb/one.deb")
        self.tracked.write_text("export const fixture = 2;\n", encoding="ascii")
        subprocess.run(["git", "-C", str(self.root), "add", str(self.tracked)], check=True)
        with self.assertRaisesRegex(ValueError, "clean index and working tree"):
            self.build()
        self.assertFalse(self.output.exists())

    def test_staged_and_worktree_changes_cannot_cancel_each_other(self):
        self.artifact("bundle/deb/one.deb")
        original = self.tracked.read_bytes()
        self.tracked.write_text("export const fixture = 2;\n", encoding="ascii")
        subprocess.run(["git", "-C", str(self.root), "add", str(self.tracked)], check=True)
        self.tracked.write_bytes(original)
        # A combined HEAD diff misses this dirty index plus restored working tree.
        subprocess.run(["git", "-C", str(self.root), "diff", "--quiet", "HEAD", "--"], check=True)
        with self.assertRaisesRegex(ValueError, "clean index and working tree"):
            self.build()
        self.assertFalse(self.output.exists())

    def test_untracked_source_refuses_receipt(self):
        self.artifact("bundle/deb/one.deb")
        self.tracked.with_name("untracked.ts").write_text("export const added = 1;\n", encoding="ascii")
        with self.assertRaisesRegex(ValueError, "clean index and working tree"):
            self.build()
        self.assertFalse(self.output.exists())

    def test_generated_frontend_outputs_keep_checkout_clean(self):
        self.artifact("bundle/deb/one.deb")
        frontend = self.root / "essential/frontend"
        frontend.mkdir()
        for name in ("app", "chat-presentation", "model-advice-presentation",
                     "model-publication-presentation", "model-transfer-failure-presentation",
                     "model-transfer-presentation", "research-presentation"):
            (frontend / f"{name}.js").write_text("// synthetic compiler output\n", encoding="ascii")
        self.assertEqual(self.build()["source_commit"], self.commit)
        # Only the named compiler outputs are ignored, not new authored scripts.
        (frontend / "untracked.js").write_text("// untracked source\n", encoding="ascii")
        with self.assertRaisesRegex(ValueError, "clean index and working tree"):
            self.build(output=Path(self.directory.name) / "second-download")

    def test_reviewed_generated_tauri_permissions_keep_checkout_clean(self):
        self.artifact("bundle/deb/one.deb")
        permissions = self.config.parent / "permissions"
        generated = permissions / "autogenerated"
        generated.mkdir(parents=True)
        commands = ("application_status", "local_knowledge_summary", "local_runtime_inventory",
                    "hardware_inventory", "model_cache_inventory", "load_requirements",
                    "save_requirements", "inspect_local_models", "inspect_selected_gguf", "inspect_selected_location", "inspect_selected_service",
                    "analyze_local_learning")
        for command in commands:
            slug = command.replace("_", "-")
            (generated / f"{command}.toml").write_text(
                f'[[permission]]\nidentifier = "allow-{slug}"\ncommands.allow = ["{command}"]\n'
                f'[[permission]]\nidentifier = "deny-{slug}"\ncommands.deny = ["{command}"]\n',
                encoding="ascii")
        self.assertEqual(self.build()["source_commit"], self.commit)
        # Additional or manually authored permissions remain untracked source.
        refused_output = Path(self.directory.name) / "refused-download"
        for relative in ("manual.toml", "autogenerated/unknown_command.toml",
                         "autogenerated/application_status.json"):
            with self.subTest(relative=relative):
                unexpected = permissions / relative
                unexpected.write_text('[[permission]]\nidentifier = "manual"\n', encoding="ascii")
                try:
                    with self.assertRaisesRegex(ValueError, "clean index and working tree"):
                        self.build(output=refused_output)
                    self.assertFalse(refused_output.exists())
                finally:
                    unexpected.unlink()

    def test_dirty_source_cli_reports_closed_code_without_private_paths(self):
        self.artifact("bundle/deb/one.deb")
        private_file = self.root / "private-fixture-note.txt"
        private_file.write_text("Private synthetic fixture content.\n", encoding="ascii")
        repository = Path(__file__).resolve().parents[1]
        result = subprocess.run(
            [sys.executable, str(repository / "tools/essential_package_development_bundle.py"),
             "--root", str(self.root), "--output", str(self.output), "--platform", "Linux",
             "--source-commit", self.commit, "--target", TARGETS["Linux"][0]],
            capture_output=True, text=True, timeout=10,
        )
        self.assertEqual(result.returncode, 1)
        self.assertEqual(result.stdout, "")
        self.assertEqual(result.stderr, "Development bundle failed: source_checkout_dirty.\n")
        self.assertNotIn(str(self.root), result.stderr)
        self.assertNotIn(private_file.name, result.stderr)
        self.assertFalse(self.output.exists())

    def test_source_change_during_copy_refuses_receipt(self):
        self.artifact("bundle/deb/one.deb")
        copyfile = shutil.copyfile
        def mutate_after_copy(source, destination):
            copyfile(source, destination)
            self.tracked.write_text("export const fixture = 2;\n", encoding="ascii")
        with mock.patch("tools.essential_package_development_bundle.shutil.copyfile",
                        side_effect=mutate_after_copy):
            with self.assertRaisesRegex(ValueError, "clean index and working tree"):
                self.build()
        self.assertFalse(self.output.exists())

    def test_wrong_source_and_unsupported_platform_refuse(self):
        for source in ("short", "A" * 40, "0" * 40):
            with self.subTest(source=source), self.assertRaises(ValueError):
                self.build(source_commit=source)
        with self.assertRaises(ValueError):
            self.build(platform="Android")
        self.assertFalse(self.output.exists())

    def test_in_tree_output_is_refused_before_copy(self):
        self.artifact("bundle/deb/one.deb")
        destination = self.root / "essential/out"
        with self.assertRaisesRegex(ValueError, "outside the source checkout"):
            self.build(output=destination)
        self.assertFalse(destination.exists())

    def test_existing_destination_is_unchanged(self):
        self.artifact("bundle/deb/one.deb")
        self.output.mkdir()
        sentinel = self.output / "keep.txt"
        sentinel.write_bytes(b"existing output")
        with self.assertRaises(FileExistsError):
            self.build()
        self.assertEqual(sentinel.read_bytes(), b"existing output")

    def test_copy_corruption_refuses_and_removes_incomplete_bundle(self):
        self.artifact("bundle/deb/one.deb")
        def corrupt(source, destination):
            destination.write_bytes(b"x" * source.stat().st_size)
        with mock.patch("tools.essential_package_development_bundle.shutil.copyfile", side_effect=corrupt):
            with self.assertRaises(ValueError):
                self.build()
        self.assertFalse(self.output.exists())

    def test_linked_package_refuses_when_supported(self):
        target = Path(self.directory.name) / "unrelated.txt"
        target.write_bytes(b"must not be uploaded")
        directory = self.root / RELEASE / "bundle/deb"
        directory.mkdir(parents=True)
        try:
            (directory / "linked.deb").symlink_to(target)
        except (OSError, NotImplementedError):
            self.skipTest("Local platform does not allow symlinks")
        with self.assertRaises(ValueError):
            self.build()
        self.assertFalse(self.output.exists())


if __name__ == "__main__":
    main()
