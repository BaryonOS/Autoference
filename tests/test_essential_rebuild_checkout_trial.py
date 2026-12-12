"""Software fixtures for both Debian checkout trials."""
import hashlib
import io
import json
from pathlib import Path
import tarfile
import tempfile
import unittest
from unittest.mock import patch

from tools.essential_package_lifecycle import BINARY
from tools.essential_rebuild_checkout_trial import compare, retain_pair, run_trial
from tools.essential_release_manifest import LOCKFILES, file_record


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
                patch.dict(prefix + ".os.environ", {"CARGO_HOME": str(runner_temp)}, clear=True),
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
        self.assertEqual(flags, tuple(f"--remap-path-prefix={runner_temp}=/autoference-cargo\x1f"
                                      f"--remap-path-prefix={src}=/autoference-source"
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


class FixedPairTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.work = Path(temp.name)
        self.repo = self.work / "source"
        self.output = self.work / "out"
        for name in LOCKFILES:
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(b"lock")
        self.report = {"source_commit": "a" * 40, "builds": {},
                       "lockfiles": {name: file_record(self.repo / name) for name in LOCKFILES}}
        for label in ("a-first", "a-second"):
            candidate = self.work / label / "candidate.deb"
            candidate.parent.mkdir()
            candidate.write_bytes(b"audited fixture")
            self.report["builds"][label] = {
                "executable": {"sha256": "b" * 64},
                "reassembly": {"candidate": {"package": file_record(candidate)["sha256"]}},
            }

    def retain(self, *, mismatch=False):
        with patch("tools.essential_rebuild_checkout_trial.require_clean_checkout") as clean:
            try:
                return retain_pair(self.repo, self.output, self.report, self.work)
            finally:
                if mismatch:
                    clean.assert_not_called()
                else:
                    clean.assert_called_once_with(self.repo, "a" * 40)

    def test_equal_candidates_emit_bound_receipt_without_overwrite(self):
        self.assertTrue(self.retain())
        package, = self.output.glob("*.deb")
        metadata = json.loads((self.output / "manifest.json").read_bytes())
        self.assertEqual(metadata["artifact"], {"name": package.name, **file_record(package)})
        self.assertEqual(json.loads((self.output / "checkout-trial.json").read_bytes()), self.report)
        self.assertEqual((self.output / "SHA256SUMS").read_text(),
                         metadata["artifact"]["sha256"] + "  " + package.name + "\n")
        with self.assertRaises(FileExistsError):
            self.retain()
        self.assertEqual(package.read_bytes(), b"audited fixture")

    def test_unequal_executables_or_reassembled_packages_do_not_export(self):
        second = self.report["builds"]["a-second"]
        second["executable"]["sha256"] = "c" * 64
        self.assertFalse(self.retain(mismatch=True))
        second["executable"]["sha256"] = "b" * 64
        second["reassembly"]["candidate"]["package"] = "c" * 64
        self.assertFalse(self.retain(mismatch=True))
        self.assertFalse(self.output.exists())

    def test_changed_either_candidate_or_lockfile_leaves_no_partial_output(self):
        for path in (self.work / "a-first/candidate.deb", self.work / "a-second/candidate.deb",
                     self.repo / LOCKFILES[0]):
            original = path.read_bytes()
            path.write_bytes(b"changed")
            with self.assertRaises(ValueError):
                self.retain()
            self.assertFalse(self.output.exists())
            path.write_bytes(original)

    def test_crossed_schedule_and_in_tree_destinations_refused_before_build(self):
        with (patch("tools.essential_rebuild_checkout_trial.require_linux_user"),
              patch("tools.essential_rebuild_checkout_trial.subprocess.check_output",
                    side_effect=["a" * 40, "1234"] * 2),
              patch("tools.essential_rebuild_checkout_trial.subprocess.run") as command):
            with self.assertRaisesRegex(ValueError, "^Use a new directory outside the checkout with --fixed-path$"):
                run_trial(self.repo, self.work, package_output=self.output)
            with self.assertRaisesRegex(ValueError, "^Use a new directory outside the checkout with --fixed-path$"):
                run_trial(self.repo, self.work, fixed_path=True, package_output=self.repo / "out")
            command.assert_not_called()


if __name__ == "__main__":
    unittest.main()
