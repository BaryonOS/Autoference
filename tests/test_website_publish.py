"""The publication workflow of the website: by hand, from main, with rights in one job only."""
import subprocess
import tempfile
import unittest

from tests.test_auto_queue_policy import load_workflow


class WebsitePublishTests(unittest.TestCase):
    def setUp(self):
        self.workflow = load_workflow("website-publish.yml")
        self.jobs = self.workflow["jobs"]

    def test_only_deploy_can_publish_and_it_runs_no_repository_code(self):
        self.assertEqual(set(self.workflow["on"]), {"workflow_dispatch"})
        self.assertEqual(self.workflow["permissions"], {"contents": "read"})
        self.assertEqual({name for name, job in self.jobs.items() if "permissions" in job}, {"deploy"})
        deploy = self.jobs["deploy"]
        self.assertEqual(deploy["permissions"], {"pages": "write", "id-token": "write"})
        self.assertEqual(deploy["needs"], "package")
        self.assertEqual(deploy["if"], "github.ref == 'refs/heads/main'")
        self.assertEqual(deploy["environment"]["name"], "github-pages")
        self.assertEqual([step.get("uses", "").partition("@")[0] for step in deploy["steps"]], ["actions/deploy-pages"])

    def test_the_site_is_taken_from_git_after_all_checks(self):
        check, take, pack = self.jobs["package"]["steps"][-3:]
        for command in ("build_website.py --check", "tests.test_website", "publication_privacy.py range all HEAD"):
            self.assertIn(command, check["run"])
        self.assertIn("git archive HEAD:website/public", take["run"])
        self.assertTrue(pack["uses"].startswith("actions/upload-pages-artifact@"))

    def test_only_a_commit_of_main_can_be_chosen(self):
        step = self.jobs["package"]["steps"][1]
        self.assertNotIn("${{", step["run"])  # the input reaches the shell only as a variable
        with tempfile.TemporaryDirectory() as directory:
            def git(*args):
                return subprocess.run(["git", "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c",
                                       "commit.gpgsign=false", *args], cwd=directory, check=True,
                                      capture_output=True, text=True).stdout.strip()

            git("init", "-q")
            commits = []
            for name in ("old", "main", "branch"):
                git("commit", "-q", "--allow-empty", "-m", name)
                commits.append(git("rev-parse", "HEAD"))
            old, main, branch = commits
            git("update-ref", "refs/remotes/origin/main", main)
            for commit, accepted in ((old, True), (main, True), (branch, False), (main[:12], False),
                                     ("main", False), (f"{main}; true", False)):
                git("checkout", "-q", "--detach", branch)
                run = subprocess.run(["bash", "-e", "-c", step["run"]], cwd=directory, env={"COMMIT": commit, "PATH": "/usr/bin:/bin"},
                                     capture_output=True, text=True, check=False)
                self.assertEqual(run.returncode == 0, accepted, commit)
                self.assertEqual(git("rev-parse", "HEAD"), commit if accepted else branch)


if __name__ == "__main__":
    unittest.main()
