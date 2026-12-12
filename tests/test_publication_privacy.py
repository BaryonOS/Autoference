"""Synthetic Git repositories only. No configured identities or network access."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from tools.publication_privacy import public_mail, reason

SCRIPT = Path(__file__).resolve().parents[1] / "tools/publication_privacy.py"


class PublicationPrivacy(unittest.TestCase):
    def test_detectors_do_not_echo_nonpublic_values(self):
        self.assertIsNone(reason(b"support@github.com"))
        self.assertFalse(public_mail(b"support@github.com"))
        self.assertEqual(reason(b"fixture@" + b"github.com"), "email")
        for value in ("/" + "home/private-fixture/data", "C:\\" + "Users\\private-fixture\\",
                      "10." + "2.3.4", "172." + "31.1.1", "192." + "168.0.1",
                      "aa:bb:" + "cc:dd:ee:ff", "fixture@" + "private.example",
                      "ghp_" + "Z" * 36, "-----BEGIN " + "PRIVATE KEY-----",
                      "GPU-" + "0" * 8 + "-1234-1234-1234-123456789012",
                      "serial_number=" + "synthetic1234", "hostname=" + "private-fixture"):
            for encoding in ("utf-8", "utf-16le"):
                label = reason(value.encode(encoding))
                self.assertIsNotNone(label)
                self.assertNotIn(value, label)
        for allowed in (b"127.0.0.1", b"v10.11.12", b"test@example.invalid",
                        b"fixture@users.noreply.github.com", b"noreply@github.com"):
            self.assertIsNone(reason(allowed))

    def test_quoted_fields_and_authentication_headers_are_private(self):
        import json
        samples = [json.dumps({key: value}) for key in
                   ("hostName", "serial_number", "serialNumber", "machine-id",
                    "machineId", "device_uuid", "deviceUUID")
                   for value in ("synthetic-value", "synthetic field", "{synthetic-value}")]
        samples.extend(("hostname = " + "'synthetic-value'",
                        "Authorization: Bearer " + "X" * 24,
                        "hf_" + "Z" * 36,
                        "api_key: " + '"' + "A" * 32 + '"',
                        "/" + "root/.config/private-fixture/data",
                        "-----BEGIN " + "ENCRYPTED PRIVATE KEY-----"))
        for sample in samples:
            for encoding in ("utf-8", "utf-16le", "utf-16be"):
                label = reason(sample.encode(encoding))
                self.assertIn(label, ("credential", "home path", "device identity"))
                self.assertNotIn(sample, label)
        for allowed in (b'{"hostname": null}', b'{"has_serial_number": true}',
                        b'{"machine_id": ""}', b'{"device_uuid": false}',
                        b"Authorization: Bearer <redacted>"):
            self.assertIsNone(reason(allowed))

    def test_synthetic_hostname_exception_binds_the_entire_negative_case(self):
        test = SCRIPT.parents[1] / "collective/cloudflare/empirical/contract.test.mjs"
        marker = b'hostname = ' + b'"test"'
        line, = (line for line in test.read_bytes().splitlines() if marker in line)
        self.assertIsNone(reason(line))
        self.assertEqual(reason(marker), "device identity")
        self.assertEqual(reason(line.replace(b'"test"', b'"synthetic-value"')), "device identity")
        self.assertEqual(reason(line + b"\n" + marker), "device identity")

    def test_device_matches_cannot_be_split_around_a_fixture_line(self):
        test = SCRIPT.parents[1] / "collective/cloudflare/empirical/contract.test.mjs"
        line, = (line for line in test.read_bytes().splitlines() if b"environment.hostname" in line)
        for field in (b"hostname =\n" + b"private-fixture", b"machine_id:\r\n" + b"synthetic-machine",
                      b'"serialNumber":\n' + b'"synthetic-value"'):
            for value in (field, line + b"\n" + field, field + b"\n" + line):
                self.assertEqual(reason(value), "device identity")

    def test_unquoted_access_keys_are_refused_including_wide_encodings(self):
        for key in ("api_key: ", "access_token=", "apiKey = "):
            for encoding in ("utf-8", "utf-16le", "utf-16be"):
                self.assertEqual(reason((key + "A" * 32).encode(encoding)), "credential")

    def test_index_history_and_pre_push_use_exact_objects(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
            env.update(GIT_CONFIG_GLOBAL=os.devnull, GIT_CONFIG_NOSYSTEM="1",
                       GIT_AUTHOR_NAME="Fixture", GIT_COMMITTER_NAME="Fixture",
                       GIT_AUTHOR_EMAIL="test@example.invalid", GIT_COMMITTER_EMAIL="test@example.invalid")

            def git(*args):
                return subprocess.check_output(["git", *args], cwd=root, env=env).strip()

            def run(*args, expected=1, stdin=b""):
                result = subprocess.run([sys.executable, SCRIPT, *args], cwd=root, env=env,
                                        capture_output=True, input=stdin, timeout=15)
                self.assertNotIn(b"private-fixture", result.stderr + result.stdout)
                self.assertEqual(result.returncode, expected)

            git("init", "-q")
            file = root / "notes"
            file.write_text("synthetic")
            git("add", "notes")
            run("index", expected=0)
            git("commit", "-qm", "initial")
            base = git("rev-parse", "HEAD")
            file.write_text('{"hostname": ' + '"private-fixture"}')
            git("add", "notes")
            run("index")
            run("message", str(file))
            file.write_text("/" + "home/private-fixture/notes")
            git("add", "notes")
            file.write_text("synthetic")
            run("index")
            git("commit", "-qm", "intermediate")
            git("commit", "-qam", "remove")
            run("index", expected=0)
            tip = git("rev-parse", "HEAD")
            run("range", base.decode(), tip.decode())
            git("update-ref", "refs/remotes/origin/main", tip)
            zero = b"0" * 40
            for before in (zero, b"f" * 40):
                run("range", before.decode(), base.decode(), expected=0)
                run("range", before.decode(), tip.decode())
            run("range", "all", base.decode(), expected=0)
            run("range", "all", tip.decode())
            run("push", stdin=b"refs/heads/topic " + tip + b" refs/heads/topic " + zero + b"\n")
            run("push", stdin=b"refs/heads/topic " + base + b" refs/heads/topic " + zero + b"\n", expected=0)
            run("push", stdin=b"refs/heads/topic " + tip + b" refs/heads/topic " + base + b"\n")
            run("push", stdin=b"invalid\n")
            run("push", stdin=b"refs/heads/topic " + base + b" refs/heads/topic " + base + b"\n", expected=0)
            git("tag", "-a", "fixture", base, "-m", "private-fixture@" + "private.example")
            tag = git("rev-parse", "fixture")
            run("push", stdin=b"refs/tags/fixture " + tag + b" refs/tags/fixture " + base + b"\n")
            (root / ".env").write_text("synthetic")
            git("add", ".env")
            run("index")
            git("rm", "--cached", ".env")
            run("index", expected=0)
            env["GIT_AUTHOR_EMAIL"] = "private-fixture@" + "private.example"
            run("index")
            git("commit", "--allow-empty", "-qm", "mail")
            run("range", tip.decode(), "HEAD")

    def test_ci_checks_both_matrix_jobs_before_build(self):
        import yaml
        workflow = yaml.safe_load((SCRIPT.parents[1] / ".github/workflows/verify.yml").read_text())
        job = workflow["jobs"]["verify"]
        self.assertEqual(job["strategy"]["matrix"], {"optimizer": ["fallback", "optuna"]})
        checkout, privacy = job["steps"][:2]
        self.assertTrue(checkout["uses"].startswith("actions/checkout@"))
        self.assertEqual(checkout["with"]["fetch-depth"], 0)
        self.assertNotIn("if", privacy)
        self.assertNotIn("continue-on-error", privacy)
        self.assertIn("github.event.merge_group.base_sha", privacy["env"]["BASE_SHA"])
        self.assertIn("workflow_dispatch", privacy["env"]["BASE_SHA"])
        self.assertEqual(privacy["run"], 'python3 -I tools/publication_privacy.py range "$BASE_SHA" "$GITHUB_SHA"')
