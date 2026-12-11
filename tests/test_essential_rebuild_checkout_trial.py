"""Software fixtures for both Debian checkout trials."""
import hashlib
import io
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

from tools.essential_package_lifecycle import BINARY
from tools.essential_rebuild_checkout_trial import compare, run_trial
from tools.essential_release_manifest import LOCKFILES


def observation(section, offset, executable="a", package="p"):
    return {
        "package": {"sha256": package},
        "executable": {"sha256": executable, "sections": {".text": {"sha256": section, "offset": offset}}},
    }


class CheckoutTrialTests(unittest.TestCase):
    def test_compare_separates_bytes_layout_and_missing_sections(self):
        first = observation("text", 20, executable="x")
        second = observation("text", 40, executable="y", package="q")
        second["executable"]["sections"][".rodata"] = {"sha256": "data", "offset": 70}
        self.assertEqual(compare(first, second), {
            "package_equal": False,
            "executable_equal": False,
            "first_only_sections": [],
            "second_only_sections": [".rodata"],
            "different_section_hashes": [],
            "different_section_metadata_only": [".text"],
        })
        second["executable"]["sections"][".text"]["sha256"] = "changed"
        result = compare(first, second)
        self.assertEqual(result["different_section_hashes"], [".text"])
        self.assertEqual(result["different_section_metadata_only"], [])

    def simulate_trial(self, *, fixed_path=False, invalid_archive=False):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            repository = root / "workspace" / "repo"
            runner_temp = root / "runner"
            repository.mkdir(parents=True)
            runner_temp.mkdir()
            for relative in LOCKFILES:
                lock = repository / relative
                lock.parent.mkdir(parents=True, exist_ok=True)
                lock.write_bytes(b"dirty workspace lock")
            observed = []

            def command(args, *, cwd=None, env=None, timeout=None, **_):
                if args[:2] == ["git", "clone"]:
                    (Path(args[-1]) / "essential").mkdir(parents=True)
                    for name in LOCKFILES:
                        lock = Path(args[-1]) / name
                        lock.parent.mkdir(parents=True, exist_ok=True)
                        lock.write_bytes(b"committed lock")
                elif args[:3] == ["npm", "run", "tauri"]:
                    target = Path(env["CARGO_TARGET_DIR"])
                    target.mkdir()  # A build must begin with the previous target removed.
                    bundle = target / "release" / "bundle" / "deb"
                    bundle.mkdir(parents=True)
                    package = b"synthetic package"
                    if fixed_path:
                        package += str(len(observed)).encode("ascii")
                    (bundle / "fixture.deb").write_bytes(package)
                    observed.append((cwd.parent, target, env["SOURCE_DATE_EPOCH"],
                                     env["CARGO_ENCODED_RUSTFLAGS"], timeout))

            def extract(args, _epoch, *, stdout=None):
                if args[0] == "--extract":
                    executable = args[-1] / BINARY
                    executable.parent.mkdir(parents=True)
                    executable.write_bytes(b"synthetic ELF")
                    return
                control = args[0] == "--ctrl-tarfile"
                name = "control" if control else BINARY
                if control and invalid_archive:
                    name = "../outside"
                content = b"fixture control" if control else b"synthetic ELF"
                member = tarfile.TarInfo(name)
                member.mode = 0o644 if control else 0o755
                member.size = len(content)
                member.mtime = len(observed) if control else 1
                with tarfile.open(fileobj=stdout, mode="w") as archive:
                    archive.addfile(member, io.BytesIO(content))

            def snapshot(source, package):
                data = source.read_bytes()
                package.write_bytes(data)
                return hashlib.sha256(data).hexdigest()

            prefix = "tools.essential_rebuild_checkout_trial"
            with (
                patch(prefix + ".require_linux_user"),
                patch(prefix + ".subprocess.check_output", side_effect=["c" * 40, "1234"]),
                patch(prefix + ".subprocess.run", side_effect=command),
                patch(prefix + ".snapshot", side_effect=snapshot),
                patch(prefix + ".inspect"),
                patch(prefix + ".run_dpkg", side_effect=extract),
                patch(prefix + ".time.monotonic", side_effect=[0, 60, 300, 540, 780]),
                patch(prefix + ".section_evidence",
                      return_value=observation("text", 20)["executable"]),
            ):
                report = run_trial(repository, runner_temp, fixed_path=fixed_path)
            self.assertFalse(any(path.exists() for source, target, *_ in observed
                                 for path in (source, target)))
            return report, observed, repository, runner_temp

    def test_crossed_builds_reuse_logical_paths_but_recreate_inputs_and_targets(self):
        report, observed, repository, runner_temp = self.simulate_trial()
        sources, targets, epochs, flags, timeouts = zip(*observed)
        self.assertEqual(sources, (sources[0], sources[1], sources[1], sources[0]))
        self.assertNotEqual(sources[0], sources[1])
        self.assertEqual(sources[0].parent.parent, repository.parent)
        self.assertEqual(sources[1].parent.parent, runner_temp)
        self.assertEqual(len(set(targets)), 1)
        self.assertEqual(set(epochs), {"1234"})
        self.assertEqual(timeouts, (1860, 1620, 1380, 1140))
        self.assertEqual(report["lockfiles"], {name: {
            "sha256": hashlib.sha256(b"committed lock").hexdigest(),
            "size_bytes": len(b"committed lock"),
        } for name in LOCKFILES})
        self.assertEqual(flags, tuple(f"--remap-path-prefix={src}=/autoference-source"
                                      for src in sources))
        self.assertEqual(report["build_sequence"], ["a-first", "b-second", "b-first", "a-second"])
        self.assertTrue(report["path_contrasts_at_same_position"]["first"]["executable_equal"])
        self.assertTrue(report["order_contrasts_at_same_path"]["b"]["package_equal"])
        self.assertNotIn("uncompressed_archives", report)

    def test_fixed_path_reports_archive_metadata_drift_with_identical_elf(self):
        report, observed, _, _ = self.simulate_trial(fixed_path=True)
        self.assertEqual(len(observed), 2)
        self.assertEqual(observed[0][:4], observed[1][:4])
        self.assertEqual(report["build_sequence"], ["a-first", "a-second"])
        self.assertTrue(report["fixed_path_contrast"]["executable_equal"])
        self.assertFalse(report["fixed_path_contrast"]["package_equal"])
        archives = report["uncompressed_archives"]
        self.assertTrue(archives["data"]["archive_byte_equal"])
        self.assertFalse(archives["control"]["archive_byte_equal"])
        self.assertEqual(archives["control"]["changed_members"], [
            {"member": "control", "changed_fields": ["mtime"]},
        ])

    def test_fixed_path_refuses_invalid_archive_evidence(self):
        with self.assertRaises(ValueError):
            self.simulate_trial(fixed_path=True, invalid_archive=True)


if __name__ == "__main__":
    unittest.main()
