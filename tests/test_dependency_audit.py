"""Network-free refusal and coverage tests for the CI advisory scan wrapper."""

import copy
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import Mock

from tools import dependency_audit as audit


class DependencyAuditTests(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        for name in audit.LOCKFILES:
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("fixture", encoding="utf-8")

    def report(self, path, vulnerabilities=None, name="pkg", version="1", ecosystem="PyPI"):
        row = {"package": {"name": name, "version": version, "ecosystem": ecosystem}}
        if vulnerabilities:
            row["vulnerabilities"] = vulnerabilities
            row["groups"] = [{"ids": [v["id"]]} for v in vulnerabilities]
        return json.dumps({"results": [{"source": {"path": str(path), "type": "lockfile"},
                                        "packages": [row]}]})

    def test_only_exact_source_confirmed_info_is_nonblocking(self):
        path = self.root / "essential/src-tauri/Cargo.lock"
        advisory = {"id": "RUSTSEC-2026-0543", "affected": [{
            "package": {"name": "chrono", "ecosystem": "crates.io"},
            "database_specific": {"informational": "unmaintained", "cvss": None}}]}

        def result(advisories, version="0.4.45", code=1):
            return subprocess.CompletedProcess([], code, stdout=self.report(
                path, advisories, "chrono", version, "crates.io"))

        self.assertFalse(audit.report_failed(result([advisory]), path, self.root))
        for field, value in (("id", "UNKNOWN"), ("severity", [{"score": "CVSS"}]),
                             ("aliases", ["CVE-unknown"])):
            altered = copy.deepcopy(advisory)
            altered[field] = value
            self.assertTrue(audit.report_failed(result([altered]), path, self.root))
        altered = copy.deepcopy(advisory)
        altered["affected"][0]["database_specific"]["informational"] = "unsound"
        self.assertTrue(audit.report_failed(result([altered]), path, self.root))
        self.assertTrue(audit.report_failed(result([advisory], "0.4.46"), path, self.root))
        self.assertTrue(audit.report_failed(result([advisory], code=0), path, self.root))
        self.assertTrue(audit.report_failed(result([advisory, {"id": "CVE-unknown"}]), path, self.root))
        self.assertTrue(audit.report_failed(result([advisory]), self.root / audit.LOCKFILES[0], self.root))

    def test_clean_result_requires_nonempty_consistent_report(self):
        path = self.root / audit.LOCKFILES[0]
        good = subprocess.CompletedProcess([], 0, stdout=self.report(path))
        self.assertFalse(audit.report_failed(good, path, self.root))
        for output in ("", "{}", '{"results":[]}', '{"results":[null]}'):
            self.assertTrue(audit.report_failed(subprocess.CompletedProcess([], 0, stdout=output),
                                                path, self.root))
        self.assertTrue(audit.report_failed(subprocess.CompletedProcess([], 1, stdout=good.stdout),
                                            path, self.root))

    def test_explicit_sources_and_no_suppressions(self):
        scanned = []

        def run(args, **kwargs):
            if args[1:4] == ["-m", "pip", "list"]:
                self.assertIn("--exclude", args)
                name = "pytest" if args[0] == "/env1/python" else "rich"
                return subprocess.CompletedProcess(args, 0, stdout=f"{name}==8.1.0\n")
            config = Path(args[3].removeprefix("--config="))
            lock = Path(args[4].removeprefix("--lockfile="))
            self.assertEqual(config.read_text(encoding="utf-8"),
                             "# No advisory or package suppression.\n")
            self.assertEqual(kwargs["timeout"], 60)
            self.assertEqual(args[1:3], ["scan", "source"])
            if lock.name == "requirements.txt":
                scanned.append(lock.read_text(encoding="utf-8").strip())
                self.assertEqual(args[5:], [])
                return subprocess.CompletedProcess(args, 0, stdout="No issues found\n",
                                                   stderr=f"Scanned {lock} file and found 1 package\n")
            scanned.append(str(lock.relative_to(self.root)))
            self.assertEqual(args[5:], ["--format=json", "--all-packages"])
            return subprocess.CompletedProcess(args, 0, stdout=self.report(lock))

        self.assertEqual(audit.audit(self.root, "/scanner",
                                     ["/env1/python", "/env2/python"], run), 0)
        self.assertEqual(scanned, [*audit.LOCKFILES, "pytest==8.1.0", "rich==8.1.0"])

    def test_generated_python_lockfiles_stay_in_checkout_and_are_removed(self):
        def run(args, **kwargs):
            if args[1:4] == ["-m", "pip", "list"]:
                return subprocess.CompletedProcess(args, 0, stdout="pkg==1\n")
            lock = Path(args[4].removeprefix("--lockfile="))
            self.assertTrue(lock.resolve().is_relative_to(self.root.resolve()))
            if lock.name == "requirements.txt":
                return subprocess.CompletedProcess(args, 0, stdout="No issues found\n",
                                                   stderr=f"Scanned {lock} file and found 1 package\n")
            return subprocess.CompletedProcess(args, 0, stdout=self.report(
                lock.relative_to(self.root)))
        self.assertEqual(audit.audit(self.root, "/scanner", ["/python"], run), 0)
        self.assertEqual(list(self.root.glob(".autoference-dependency-audit-*")), [])

    def test_python_scan_requires_matching_count_source_and_success_exit(self):
        lock = self.root / "requirements.txt"
        def result(code=0, count=2, source=lock):
            return subprocess.CompletedProcess([], code, stdout="No issues found\n",
                                               stderr=f"Scanned {source} file and found {count} packages\n")
        self.assertFalse(audit.python_report_failed(result(), lock, 2))
        for bad in (result(code=1), result(code=128), result(code=129),
                    result(count=0), result(count=1), result(source=self.root / "wrong.txt"),
                    subprocess.CompletedProcess([], 0, stdout="", stderr=""),
                    subprocess.CompletedProcess([], 0, stdout="",
                                                stderr=result().stderr * 2)):
            self.assertTrue(audit.python_report_failed(bad, lock, 2))

    def test_python_finding_passes_only_as_exact_unexpired_review_record(self):
        day = audit.datetime.date
        (name, version, advisory), until = next(iter(audit.PYTHON_REVIEWED.items()))

        def outcome(today=until, name=name, version=version, ids=(advisory,), code=1, stdout=None):
            def run(args, **kwargs):
                if args[1:4] == ["-m", "pip", "list"]:
                    return subprocess.CompletedProcess(args, 0, stdout=f"{name}=={version}\n")
                lock = Path(args[4].removeprefix("--lockfile="))
                if lock.name != "requirements.txt":
                    return subprocess.CompletedProcess(args, 0, stdout=self.report(lock))
                if args[5:] == ["--format=json"]:
                    report = self.report(lock, [{"id": i} for i in ids], name, version)
                    return subprocess.CompletedProcess(
                        args, code, stdout=report if stdout is None else stdout)
                self.assertEqual(args[5:], [])
                return subprocess.CompletedProcess(
                    args, 1, stdout="finding table\n",
                    stderr=f"Scanned {lock} file and found 1 package\n")
            return audit.audit(self.root, "/scanner", ["/python"], run, today=today)

        self.assertEqual(outcome(), 0)
        self.assertEqual(outcome(today=until + audit.datetime.timedelta(days=1)), 1)
        self.assertLess(until, day(2027, 2, 1))
        self.assertEqual(outcome(version="12.3.0"), 1)
        self.assertEqual(outcome(name="other"), 1)
        self.assertEqual(outcome(ids=("CVE-unknown",)), 1)
        self.assertEqual(outcome(ids=(advisory, "CVE-unknown")), 1)
        self.assertEqual(outcome(ids=()), 1)
        self.assertEqual(outcome(code=0), 1)
        self.assertEqual(outcome(code=128), 1)
        for stdout in ("", "{}", '{"results":[]}', '{"results":[{}, {}]}'):
            self.assertEqual(outcome(stdout=stdout), 1)

    def test_scanner_failure_or_timeout_is_not_success(self):
        for failure in (1, 127, 128, subprocess.TimeoutExpired("scanner", 60), OSError()):
            with self.subTest(failure=failure):
                run = Mock(side_effect=[subprocess.CompletedProcess([], 0, stdout="pkg==1\n"),
                    failure if isinstance(failure, BaseException) else subprocess.CompletedProcess([], failure, stdout="{}"),
                    *[subprocess.CompletedProcess([], 0, stdout="{}") for _ in range(4)]])
                self.assertEqual(audit.audit(self.root, "/scanner", ["/python"], run), 1)
                self.assertEqual(run.call_count, 6)

    def test_missing_or_symlink_lock_refuses_before_subprocess(self):
        lock = self.root / audit.LOCKFILES[0]
        lock.unlink()
        run = Mock()
        with self.assertRaises(ValueError):
            audit.audit(self.root, "/scanner", ["/python"], run)
        lock.symlink_to(self.root / audit.LOCKFILES[1])
        with self.assertRaises(ValueError):
            audit.audit(self.root, "/scanner", ["/python"], run)
        run.assert_not_called()

    def test_empty_or_private_python_inventory_refuses_before_scan(self):
        for output in ("", "pkg @ file:///private/path\n", "pkg==https://example.invalid\n"):
            with self.subTest(output=output):
                run = Mock(return_value=subprocess.CompletedProcess([], 0, stdout=output))
                with self.assertRaises(ValueError):
                    audit.audit(self.root, "/scanner", ["/python"], run)
                run.assert_called_once()

    def test_missing_python_environment_refuses(self):
        run = Mock()
        with self.assertRaises(ValueError):
            audit.audit(self.root, "/scanner", [], run)
        run.assert_not_called()

    def test_tracked_lockfiles_have_explicit_coverage(self):
        tracked = subprocess.check_output(["git", "ls-files", "-z"], cwd=audit.ROOT)
        paths = {p.decode() for p in tracked.split(b"\0") if p
                 and Path(p.decode()).name in {"Cargo.lock", "package-lock.json"}}
        self.assertEqual(paths, set(audit.LOCKFILES))


if __name__ == "__main__":
    unittest.main()
