"""Synthetic Git repositories only. No configured identities or network access."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from tools.publication_privacy import reason

SCRIPT = Path(__file__).resolve().parents[1] / "tools/publication_privacy.py"


class PublicationPrivacy(unittest.TestCase):
    def test_detectors_do_not_echo_nonpublic_values(self):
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
            file.write_text("/" + "home/private-fixture/notes")
            git("add", "notes")
            file.write_text("synthetic")
            run("index")
            git("commit", "-qm", "intermediate")
            git("commit", "-qam", "remove")
            run("index", expected=0)
            tip = git("rev-parse", "HEAD")
            run("range", base.decode(), tip.decode())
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
        workflow = (SCRIPT.parents[1] / ".github/workflows/verify.yml").read_text()
        self.assertIn("github.event.merge_group.base_sha", workflow)
        self.assertLess(workflow.index("tools/publication_privacy.py range"),
                        workflow.index("python3 -m venv"))
