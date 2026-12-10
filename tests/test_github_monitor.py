"""Offline Monitor workflow, budget and output checks."""
import sys
import unittest
import unittest.mock
from pathlib import Path

import yaml

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
try:
    import github_monitor as monitor
finally:
    sys.path.pop(0)


class Fixture:
    def __init__(self):
        self.budget = {"remaining": 5000, "limit": 5000, "reset": 100}
        self.requests = 0
        self.scope = monitor.REPO

    def request(self, path):
        self.requests += 1
        if path.startswith("/installation/"):
            return {"total_count": 1, "repositories": [{"full_name": self.scope}]}
        assert path.endswith("/runs?per_page=1")
        return {"workflow_runs": []}

    def graphql(self, query, variables):
        self.requests += 1
        assert variables == {"limit": 20}
        assert "pullRequests(first: $limit" in query
        row = {"number": 17, "headRefOid": "a" * 40, "isDraft": False,
               "mergeStateStatus": "CLEAN", "reviewDecision": "<raw>",
               "labels": {"nodes": [{"name": "untrusted label"}],
                          "pageInfo": {"hasNextPage": True}},
               "commits": {"nodes": [{"commit": {"statusCheckRollup": {"state": "SUCCESS"}}}]}}
        return {"rateLimit": {"remaining": 4900, "limit": 5000, "cost": 1},
                "repository": {"pullRequests": {"nodes": [row], "pageInfo": {"hasNextPage": True}}}}


class MonitorTests(unittest.TestCase):
    def test_scope_and_quota_abort_before_further_requests(self):
        for scope, remaining in (("elsewhere/repo", 5000), (monitor.REPO, 0), (monitor.REPO, 1)):
            with self.subTest(scope=scope, remaining=remaining):
                fixture = Fixture()
                fixture.scope = scope
                fixture.budget["remaining"] = remaining
                with self.assertRaises(monitor.ApiError):
                    monitor.snapshot(fixture)
                self.assertEqual(fixture.requests, 1)

    def test_snapshot_batches_reads_and_exposes_only_fixed_fields(self):
        fixture = Fixture()
        result = monitor.snapshot(fixture)
        self.assertIn("Requests: 3 (2 REST, 1 GraphQL)", result)
        self.assertIn("CLEAN | unknown | unknown | SUCCESS", result)
        self.assertIn("20 most recently updated", result)
        self.assertNotIn("<raw>", result)
        self.assertNotIn("untrusted label", result)

    def test_missing_optional_rest_budget_headers_are_reported(self):
        fixture = Fixture()
        fixture.budget = {"remaining": 5000}
        self.assertIn("5000/unknown remaining. Reset epoch: unknown", monitor.snapshot(fixture))

    def test_personal_credential_and_non_runner_are_refused(self):
        with self.assertRaises(monitor.ApiError):
            monitor.Monitor("personal-fixture")
        env = {"GITHUB_REPOSITORY": monitor.REPO, "GITHUB_REF": "refs/heads/main",
               "MONITOR_APP_SLUG": "autoference-monitor",
               "MONITOR_INSTALLATION_ID": monitor.INSTALLATION}
        with unittest.mock.patch.dict(monitor.os.environ, env, clear=True), unittest.mock.patch.object(monitor, "Monitor") as api:
            self.assertEqual(monitor.main(), 1)
            api.assert_not_called()

    def test_rate_headers_are_bounded_and_sanitized(self):
        self.assertEqual(monitor.budget({"x-ratelimit-remaining": "0", "x-ratelimit-reset": "123",
                                         "x-ratelimit-resource": "core", "retry-after": "62",
                                         "x-ratelimit-used": "arbitrary message"}),
                         {"remaining": 0, "reset": 123, "resource": "core", "retry_after_seconds": 62})

    def test_workflow_trust_and_read_only_permission_boundary(self):
        path = Path(__file__).resolve().parents[1] / ".github" / "workflows" / "github-monitor.yml"
        workflow = yaml.load(path.read_text(encoding="utf-8"), Loader=yaml.BaseLoader)
        self.assertEqual(set(workflow["on"]), {"workflow_dispatch", "workflow_run"})
        self.assertEqual(workflow["permissions"], {"contents": "read"})
        self.assertEqual(set(workflow["jobs"]), {"snapshot"})
        job = workflow["jobs"]["snapshot"]
        self.assertEqual(job["environment"], "github-app-automation")
        self.assertEqual(" ".join(job["if"].split()),
            "${{ github.repository == 'BaryonOS/Autoference' && "
            "github.ref == 'refs/heads/main' && github.ref_protected && "
            "(github.event_name == 'workflow_dispatch' || "
            "(vars.MONITOR_ON_CI == 'true' && "
            "github.event.workflow_run.event == 'pull_request' && "
            "github.event.workflow_run.head_repository.full_name == github.repository)) }}")
        self.assertEqual(job["timeout-minutes"], "3")
        checkout, mint, publish = job["steps"]
        self.assertEqual(checkout["with"], {"ref": "${{ github.sha }}", "persist-credentials": "false"})
        self.assertRegex(mint["uses"], r"^actions/create-github-app-token@[0-9a-f]{40}$")
        self.assertEqual(mint["with"], {
            "owner": "BaryonOS", "repositories": "Autoference",
            "client-id": "${{ vars.MONITOR_APP_CLIENT_ID }}",
            "private-key": "${{ secrets.MONITOR_APP_PRIVATE_KEY }}",
            "permission-actions": "read", "permission-checks": "read", "permission-contents": "read",
            "permission-pull-requests": "read", "permission-statuses": "read",
        })
        self.assertEqual(publish["env"]["GH_TOKEN"], "${{ steps.app.outputs.token }}")
        self.assertEqual(publish["run"], "python3 tools/github_monitor.py")


if __name__ == "__main__":
    unittest.main()
