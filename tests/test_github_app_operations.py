"""Offline behavior and trust-boundary checks for hosted CI operations."""
import copy
import sys
import tempfile
import unittest
import unittest.mock
from pathlib import Path

import yaml

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
try:
    import github_app_operations as ops
finally:
    sys.path.pop(0)


SHA = "a" * 40
RUN = ops.RUN_PREFIX + "12"
ENV = {
    "GITHUB_ACTIONS": "true", "GITHUB_REPOSITORY": ops.REPO, "GITHUB_REF": "refs/heads/main",
    "GITHUB_REF_PROTECTED": "true", "GITHUB_EVENT_NAME": "workflow_dispatch",
    "GITHUB_WORKFLOW_REF": ops.WORKFLOW_REF, "GITHUB_ACTOR": "simonvanieperen",
    "GITHUB_ACTOR_ID": "205651656", "OP_TRIGGERING_ACTOR": "simonvanieperen",
    "GITHUB_RUN_ATTEMPT": "1", "GITHUB_SHA": SHA,
    "OPERATION": "rerun-failed", "OP_RUN_ID": "12", "OP_SHA": SHA,
    "READ_TOKEN": "fixture-reader", "WRITE_TOKEN": "fixture-writer",
}
TARGET = {
    "id": 12, "head_sha": SHA, "status": "completed", "conclusion": "failure",
    "run_attempt": 1, "event": "push", "head_branch": "main",
    "path": ".github/workflows/verify.yml", "repository": {"full_name": ops.REPO},
    "head_repository": {"full_name": ops.REPO},
}


class Fixture:
    def __init__(self):
        self.calls = []
        self.roles = []
        self.target = copy.deepcopy(TARGET)
        self.head = SHA
        self.scope = ops.REPO

    def open(self, env, role):
        self.roles.append(role)
        def request(path, *, mutation=False):
            self.calls.append((role, path, mutation))
            if path == ops.SCOPE_PATH:
                return {"total_count": 1, "repositories": [{"full_name": self.scope}]}
            if path == RUN:
                return self.target
            if path == ops.MAIN_PATH:
                return {"ref": "refs/heads/main", "object": {"sha": self.head}}
            if path == RUN + "/rerun-failed-jobs" and role == "WRITE" and mutation:
                return None
            raise AssertionError(path)
        return unittest.mock.Mock(request=request)


class OperationTests(unittest.TestCase):
    def test_denies_non_owner_unprotected_retry_and_other_invocation_before_api(self):
        for key in ("GITHUB_ACTOR", "GITHUB_ACTOR_ID", "OP_TRIGGERING_ACTOR",
                    "GITHUB_REF", "GITHUB_REF_PROTECTED", "GITHUB_EVENT_NAME",
                    "GITHUB_WORKFLOW_REF", "GITHUB_REPOSITORY"):
            with self.subTest(key=key):
                client = unittest.mock.Mock()
                with self.assertRaises(ops.ApiError):
                    ops.operate("execute", dict(ENV, **{key: "wrong"}), client)
                client.assert_not_called()
        client = unittest.mock.Mock()
        with self.assertRaises(ops.ApiError):
            ops.operate("execute", dict(ENV, GITHUB_RUN_ATTEMPT="2"), client)
        client.assert_not_called()

    def test_refuses_arbitrary_operation_endpoint_and_commit_before_api(self):
        for values in ({"OPERATION": "cancel"}, {"OP_RUN_ID": "12/cancel"}, {"OP_RUN_ID": "01"},
                       {"OP_SHA": "b" * 40}, {"OPERATION": "inspect"}, {"OPERATION": "verify-installation"}):
            with self.subTest(values=values):
                client = unittest.mock.Mock()
                with self.assertRaises(ops.ApiError):
                    ops.operate("execute", dict(ENV, **values), client)
                client.assert_not_called()

    def test_read_only_verification_and_inspection_do_not_qualify_write(self):
        fixture = Fixture()
        ops.operate("preflight", dict(ENV, OPERATION="verify-installation", OP_RUN_ID="", OP_SHA=""), fixture.open)
        self.assertEqual(fixture.calls, [("READ", ops.SCOPE_PATH, False)])
        fixture = Fixture()
        with tempfile.TemporaryDirectory() as directory:
            output = Path(directory) / "output"
            ops.operate("preflight", dict(ENV, OPERATION="inspect", GITHUB_OUTPUT=str(output)), fixture.open)
            self.assertFalse(output.exists())
            ops.operate("preflight", dict(ENV, GITHUB_OUTPUT=str(output)), fixture.open)
            self.assertEqual(output.read_text(), "eligible=true\n")
        self.assertEqual(fixture.roles, ["READ", "READ"])

    def test_denies_wrong_installation_scope(self):
        fixture = Fixture()
        fixture.scope = "Other/Repo"
        with self.assertRaises(ops.ApiError):
            ops.operate("preflight", ENV, fixture.open)
        self.assertEqual(fixture.calls, [("READ", ops.SCOPE_PATH, False)])

    def test_denies_untrusted_stale_or_already_retried_targets(self):
        for values in ({"event": "pull_request"}, {"event": "merge_group"}, {"head_branch": "elsewhere"},
                       {"status": "in_progress"}, {"conclusion": "success"}, {"run_attempt": 2},
                       {"path": ".github/workflows/auto-queue.yml"}, {"id": 13},
                       {"head_repository": {"full_name": "Fork/Autoference"}}, {"head_sha": "b" * 40}):
            with self.subTest(values=values):
                fixture = Fixture()
                fixture.target.update(values)
                with self.assertRaises(ops.ApiError):
                    ops.operate("execute", ENV, fixture.open)
                self.assertFalse(any(mutation for _, _, mutation in fixture.calls))
        fixture = Fixture()
        fixture.head = "b" * 40
        with self.assertRaises(ops.ApiError):
            ops.operate("execute", ENV, fixture.open)
        self.assertFalse(any(mutation for _, _, mutation in fixture.calls))

    def test_revalidates_current_main_before_single_allowed_post(self):
        fixture = Fixture()
        with self.assertRaises(ops.ApiError):
            ops.operate("execute", dict(ENV, WRITE_TOKEN=ENV["READ_TOKEN"]), fixture.open)
        self.assertEqual(fixture.roles, ["READ"])
        fixture = Fixture()
        ops.operate("execute", ENV, fixture.open)
        self.assertEqual(fixture.calls, [
            ("READ", ops.SCOPE_PATH, False), ("WRITE", ops.SCOPE_PATH, False),
            ("READ", RUN, False), ("READ", ops.MAIN_PATH, False),
            ("WRITE", RUN + "/rerun-failed-jobs", True),
        ])

    def test_changed_attempt_between_preflight_and_execute_has_no_post(self):
        fixture = Fixture()
        with tempfile.TemporaryDirectory() as directory:
            env = dict(ENV, GITHUB_OUTPUT=str(Path(directory) / "output"))
            ops.operate("preflight", env, fixture.open)
            fixture.target["run_attempt"] = 2
            with self.assertRaises(ops.ApiError):
                ops.operate("execute", env, fixture.open)
        self.assertFalse(any(mutation for _, _, mutation in fixture.calls))

    def test_mutation_transport_errors_stop_without_replay(self):
        client = ops.Installation({
            "WRITE_APP_SLUG": "autoference-monitor", "WRITE_INSTALLATION_ID": ops.INSTALLATION,
            "WRITE_TOKEN": "ghs_synthetic.fixture",
        }, "WRITE")
        url = "https://api.github.com" + RUN + "/rerun-failed-jobs"
        errors = [TimeoutError(), *(ops.urllib.error.HTTPError(url, status, "fixture", {}, None)
                                   for status in (302, 403, 429, 503))]
        for error in errors:
            with self.subTest(error=type(error).__name__, status=getattr(error, "code", None)):
                with unittest.mock.patch.object(client.opener, "open", side_effect=error) as transport:
                    ambiguous = isinstance(error, TimeoutError) or error.code >= 500
                    expected = "outcome unknown" if ambiguous else "operation refused"
                    with self.assertRaisesRegex(ops.ApiError, expected):
                        client.request(RUN + "/rerun-failed-jobs", mutation=True)
                    transport.assert_called_once()

    def test_http_allowlist_refuses_other_operations_and_never_uses_debug(self):
        identity = {"APP_SLUG": "autoference-monitor", "INSTALLATION_ID": ops.INSTALLATION,
                    "TOKEN": "ghs_synthetic.fixture"}
        for role, path, mutation in (
                ("READ", RUN + "/rerun-failed-jobs", True),
                ("WRITE", RUN, False), ("WRITE", RUN + "/cancel", True),
                ("WRITE", RUN + "/logs", True),
                ("WRITE", RUN + "/rerun-failed-jobs?debug=true", True)):
            with self.subTest(role=role, path=path):
                client = ops.Installation({role + "_" + key: value for key, value in identity.items()}, role)
                with unittest.mock.patch.object(client.opener, "open") as request:
                    with self.assertRaises(ops.ApiError):
                        client.request(path, mutation=mutation)
                    request.assert_not_called()
        client = ops.Installation({"WRITE_" + key: value for key, value in identity.items()}, "WRITE")
        with unittest.mock.patch.object(client.opener, "open") as transport:
            response = transport.return_value.__enter__.return_value
            response.status = 201
            client.request(RUN + "/rerun-failed-jobs", mutation=True)
            sent = transport.call_args.args[0]
            self.assertEqual(sent.get_method(), "POST")
            self.assertEqual(sent.full_url, "https://api.github.com" + RUN + "/rerun-failed-jobs")
            self.assertEqual(sent.data, b'{"enable_debug_logging":false}')
            response.status = 200
            with self.assertRaises(ops.ApiError):
                client.request(RUN + "/rerun-failed-jobs", mutation=True)


class WorkflowTests(unittest.TestCase):
    def test_workflow_gates_and_scope_split(self):
        path = Path(__file__).resolve().parents[1] / ".github" / "workflows" / "github-app-operations.yml"
        workflow = yaml.load(path.read_text(encoding="utf-8"), Loader=yaml.BaseLoader)
        self.assertEqual(set(workflow["on"]), {"workflow_dispatch"})
        self.assertEqual(workflow["permissions"], {"contents": "read"})
        job = workflow["jobs"]["operation"]
        self.assertEqual(job["environment"], "github-app-automation")
        self.assertEqual(job["runs-on"], "ubuntu-24.04")
        self.assertIn("github.ref_protected", job["if"])
        self.assertIn("github.actor_id == '205651656'", job["if"])
        self.assertIn("github.triggering_actor == 'simonvanieperen'", job["if"])
        self.assertIn("github.run_attempt == '1'", job["if"])
        checkout, read, preflight, write, execute = job["steps"]
        self.assertEqual(checkout["with"], {"ref": "${{ github.sha }}", "persist-credentials": "false"})
        for step, expected in ((read, {"permission-actions": "read", "permission-contents": "read"}),
                               (write, {"permission-actions": "write"})):
            self.assertRegex(step["uses"], r"^actions/create-github-app-token@[0-9a-f]{40}$")
            self.assertEqual(step["with"]["owner"], "BaryonOS")
            self.assertEqual(step["with"]["repositories"], "Autoference")
            self.assertNotIn("skip-token-revoke", step["with"])
            self.assertEqual({key: value for key, value in step["with"].items() if key.startswith("permission-")},
                             expected)
        self.assertNotIn("WRITE_TOKEN", preflight["env"])
        self.assertEqual(write["if"], execute["if"])
        self.assertIn("steps.preflight.outputs.eligible == 'true'", write["if"])
        self.assertEqual(execute["env"]["WRITE_TOKEN"], "${{ steps.write.outputs.token }}")


if __name__ == "__main__":
    unittest.main()
