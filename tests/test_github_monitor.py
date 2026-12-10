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
        row = row_fixture()
        row["labels"] = {"nodes": [{"name": "untrusted label"}],
                         "pageInfo": {"hasNextPage": True}}
        row["reviewDecision"] = "<raw>"
        return {"rateLimit": {"remaining": 4900, "limit": 5000, "cost": 1},
                "repository": {"pullRequests": {"nodes": [row], "pageInfo": {"hasNextPage": True}}}}


def row_fixture():
    return {"number": 17, "headRefOid": "a" * 40, "isDraft": False,
            "isCrossRepository": False, "isInMergeQueue": False,
            "mergeStateStatus": "CLEAN", "mergeable": "MERGEABLE", "reviewDecision": None,
            "reviewThreads": {"nodes": [], "pageInfo": {"hasNextPage": False}},
            "labels": {"nodes": [], "pageInfo": {"hasNextPage": False}},
            "commits": {"nodes": [{"commit": {"oid": "a" * 40, "statusCheckRollup": rollup_fixture()}}]}}


def rollup_fixture(state="SUCCESS", conclusion="SUCCESS", truncated=False):
    return {"state": state, "contexts": {"nodes": [{"conclusion": conclusion}],
                                       "pageInfo": {"hasNextPage": truncated}}}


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

    def test_any_retry_after_header_stops_even_with_positive_rest_budget(self):
        for retry in ("0", "120", "Wed, 21 Oct 2026 07:28:00 GMT"):
            with self.subTest(retry=retry):
                fixture = Fixture()
                fixture.budget.update(monitor.budget({"retry-after": retry}))
                with self.assertRaisesRegex(monitor.ApiError, "REST budget unavailable"):
                    monitor.snapshot(fixture)
                self.assertEqual(fixture.requests, 1)

    def test_snapshot_batches_reads_and_exposes_only_fixed_fields(self):
        fixture = Fixture()
        result = monitor.snapshot(fixture)
        self.assertIn("Requests: 3 (2 REST, 1 GraphQL)", result)
        self.assertIn("CLEAN | unknown | unknown | SUCCESS | incomplete evidence", result)
        self.assertIn("20 most recently updated", result)
        self.assertNotIn("<raw>", result)
        self.assertNotIn("untrusted label", result)

    def test_classifies_failures_and_separates_human_from_routine_routes(self):
        for state, conclusion, expected in (
                ("PENDING", None, "CI pending"),
                ("SUCCESS", "SUCCESS", "queue gate evaluation"),
                ("FAILURE", "FAILURE", "CI failure"),
                ("ERROR", "TIMED_OUT", "CI execution exception"),
                ("ERROR", "CANCELLED", "CI cancellation"),
                ("ERROR", None, "CI evidence exception")):
            with self.subTest(state=state, conclusion=conclusion):
                self.assertEqual(monitor.route(row_fixture(), rollup_fixture(state, conclusion), "no"),
                                 expected)
        for override, hold, expected in (
                ({"isDraft": True}, "no", "draft"),
                ({"isInMergeQueue": True}, "no", "queue processing"),
                ({"isCrossRepository": True}, "no", "external review"),
                ({}, "yes", "held"),
                ({"mergeable": "CONFLICTING"}, "no", "resolve conflict"),
                ({"reviewDecision": "REVIEW_REQUIRED"}, "no", "review action"),
                ({"reviewThreads": {"nodes": [{"isResolved": False}],
                                    "pageInfo": {"hasNextPage": False}}}, "no", "review action")):
            with self.subTest(override=override, hold=hold):
                self.assertEqual(monitor.route(row_fixture() | override, rollup_fixture(), hold), expected)

    def test_snapshot_does_not_route_stale_green_head_to_queue(self):
        result = monitor.snapshot(Fixture())
        self.assertIn("Routes: incomplete evidence=1", result)
        fixture = Fixture()
        graphql = fixture.graphql

        def stale(query, variables):
            result = graphql(query, variables)
            row = result["repository"]["pullRequests"]["nodes"][0]
            row["labels"]["pageInfo"]["hasNextPage"] = False
            row["commits"]["nodes"][0]["commit"]["oid"] = "b" * 40
            return result

        fixture.graphql = stale
        self.assertIn("no | unknown | incomplete evidence", monitor.snapshot(fixture))
        self.assertEqual(monitor.route(row_fixture(), rollup_fixture(truncated=True), "no"),
                         "incomplete evidence")

    def test_partial_failure_rollup_does_not_claim_a_failure_category(self):
        incomplete = rollup_fixture("FAILURE", "CANCELLED", truncated=True)
        self.assertEqual(monitor.route(row_fixture(), incomplete, "no"), "incomplete evidence")

    def test_unknown_hold_or_review_evidence_takes_precedence_over_ci_failure(self):
        failure = rollup_fixture("FAILURE", "FAILURE")
        self.assertEqual(monitor.route(row_fixture(), failure, "unknown"), "incomplete evidence")
        row = row_fixture()
        row["reviewThreads"]["pageInfo"]["hasNextPage"] = True
        self.assertEqual(monitor.route(row, failure, "no"), "incomplete evidence")

    def test_legacy_commit_status_routes_failures(self):
        self.assertIn("... on StatusContext { state }", monitor.QUERY)
        for state in ("FAILURE", "ERROR"):
            with self.subTest(state=state):
                rollup = rollup_fixture(state)
                rollup["contexts"]["nodes"] = [{"state": state}]
                self.assertEqual(monitor.route(row_fixture(), rollup, "no"), "CI failure")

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

    def test_merge_group_exception_retains_only_validated_event_evidence(self):
        env = {"MONITOR_CI_EVENT": "merge_group", "MONITOR_CI_CONCLUSION": "failure",
               "MONITOR_CI_RUN": "27", "MONITOR_CI_HEAD": "a" * 40}
        self.assertIn("CI event: merge_group failure", monitor.event_observation(env))
        self.assertIn("/actions/runs/27", monitor.event_observation(env))
        self.assertEqual(monitor.event_observation(env | {"MONITOR_CI_RUN": "27)bad"}), "")

    def test_workflow_trust_and_read_only_permission_boundary(self):
        path = Path(__file__).resolve().parents[1] / ".github" / "workflows" / "github-monitor.yml"
        workflow = yaml.load(path.read_text(encoding="utf-8"), Loader=yaml.BaseLoader)
        self.assertEqual(set(workflow["on"]), {"workflow_dispatch", "workflow_run", "push"})
        self.assertEqual(workflow["permissions"], {"contents": "read"})
        self.assertEqual(set(workflow["jobs"]), {"snapshot"})
        job = workflow["jobs"]["snapshot"]
        self.assertEqual(job["environment"], "github-app-automation")
        self.assertEqual(" ".join(job["if"].split()),
            "${{ github.repository == 'BaryonOS/Autoference' && "
            "github.ref == 'refs/heads/main' && github.ref_protected && "
            "(github.event_name == 'workflow_dispatch' || "
            "(vars.MONITOR_ON_CI == 'true' && "
            "(github.event_name == 'push' || "
            "((github.event.workflow_run.event == 'pull_request' || "
            "github.event.workflow_run.event == 'merge_group') && "
            "github.event.workflow_run.head_repository.full_name == github.repository)))) }}")
        self.assertEqual(workflow["on"]["push"], {"branches": ["main"]})
        self.assertEqual(job["concurrency"],
                         {"group": "autoference-monitor-snapshot", "cancel-in-progress": "false"})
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
