"""Compare the trusted controller with actual GitHub workflow declarations.

Verification-only PyYAML is already pinned in pyproject.toml; the trusted
queue controller itself remains standard-library-only. No API or credentials.
"""
from pathlib import Path
import unittest

import yaml

from tools import auto_queue as q

WORKFLOWS = Path(__file__).resolve().parents[1] / ".github" / "workflows"

MANUAL_ONLY = "github.event_name == 'workflow_dispatch' && "


def load_workflow(filename):
    # BaseLoader preserves the GitHub event key "on" instead of treating it
    # as a YAML 1.1 boolean. All values needed here are strings/collections.
    return yaml.load((WORKFLOWS / filename).read_text(encoding="utf-8"),
                     Loader=yaml.BaseLoader)


def job_names(workflow):
    """Recognize the current explicit job and matrix naming conventions.

    New matrix forms or custom names require an explicit policy review rather
    than a guessed check context. No evaluated expressions or external actions.
    """
    names = set()
    for job_id, job in workflow["jobs"].items():
        # Reviewed: runs only when a person starts the workflow, never for a pull request.
        # A condition with "||" or an expression inside text could still be true for one.
        condition = job.get("if", "")
        if (condition.startswith(MANUAL_ONLY) and "||" not in condition and "${{" not in condition
                and not {"name", "uses"} & job.keys()):
            continue
        if "name" in job or "if" in job or "uses" in job:
            raise ValueError("review custom, conditional or reusable job: " + job_id)
        matrix = job.get("strategy", {}).get("matrix")
        if matrix is None:
            rows = [()]
        elif set(matrix) == {"include"}:
            included = matrix["include"]
            keys = list(included[0])
            if not keys or any(list(row) != keys for row in included):
                raise ValueError("review matrix include ordering: " + job_id)
            rows = [tuple(row[k] for k in keys) for row in included]
        elif len(matrix) == 1 and not (set(matrix) & {"exclude", "include"}):
            rows = [(value,) for value in next(iter(matrix.values()))]
        else:
            raise ValueError("review matrix naming: " + job_id)
        for row in rows:
            if any(not isinstance(value, str) or "${{" in value for value in row):
                raise ValueError("review dynamic matrix: " + job_id)
            name = job_id + (" (" + ", ".join(row) + ")" if row else "")
            if name in names:
                raise ValueError("duplicate job context: " + name)
            names.add(name)
    return names


class WorkflowPolicyTests(unittest.TestCase):
    def test_controller_matches_required_workflows_and_merge_group(self):
        for filename, required_jobs in q.REQUIRED.items():
            with self.subTest(workflow=filename):
                workflow = load_workflow(filename)
                trigger = workflow["on"]["pull_request"]
                self.assertEqual(trigger, {"branches": [q.BASE]})
                self.assertIn("checks_requested",
                              workflow["on"]["merge_group"]["types"])
                self.assertEqual(job_names(workflow), required_jobs)

    def test_codeql_retains_all_authored_language_contexts(self):
        workflow = load_workflow("codeql.yml")
        required = {"actions", "python", "rust", "javascript-typescript"}
        analysis = workflow["jobs"]["analyze"]
        self.assertEqual(set(analysis["strategy"]["matrix"]["language"]), required)
        self.assertEqual(q.REQUIRED["codeql.yml"],
                         {f"analyze ({language})" for language in required})
        init, analyze = [step for step in analysis["steps"]
                         if step.get("uses", "").startswith("github/codeql-action/")]
        self.assertEqual(init["with"]["build-mode"], "none")
        self.assertEqual(init["with"]["languages"], "${{ matrix.language }}")
        self.assertEqual(init["uses"].split("@")[1], analyze["uses"].split("@")[1])
        self.assertEqual(workflow["permissions"],
                         {"contents": "read", "security-events": "write"})

    def test_controller_matches_conditional_workflows(self):
        for filename, (patterns, required_jobs) in q.OPTIONAL.items():
            with self.subTest(workflow=filename):
                workflow = load_workflow(filename)
                trigger = workflow["on"]["pull_request"]
                self.assertEqual(set(trigger), {"branches", "paths"})
                self.assertIn(q.BASE, trigger["branches"])
                self.assertEqual(set(trigger["paths"]), set(patterns))
                if "push" in workflow["on"]:
                    self.assertEqual(workflow["on"]["push"],
                                     {"branches": [q.BASE], "paths": trigger["paths"]})
                for pattern in patterns:
                    q.path_matches("policy/probe", pattern)
                self.assertEqual(job_names(workflow), required_jobs)

    def test_queue_workflow_watches_all_policy_workflows(self):
        names = {load_workflow(filename)["name"]
                 for filename in (q.REQUIRED.keys() | q.OPTIONAL.keys())}
        watched = load_workflow("auto-queue.yml")["on"]["workflow_run"]
        self.assertEqual(set(watched["workflows"]), names)
        self.assertEqual(watched["types"], ["completed"])

    def test_matrix_policy_detects_added_removed_or_renamed_jobs(self):
        fixture = {"jobs": {"verify": {"strategy": {"matrix": {
            "optimizer": ["fallback", "optuna"]}}}}}
        expected = {"verify (fallback)", "verify (optuna)"}
        self.assertEqual(job_names(fixture), expected)
        fixture["jobs"]["verify"]["strategy"]["matrix"]["optimizer"].append("new")
        self.assertNotEqual(job_names(fixture), expected)
        fixture["jobs"]["verify"]["strategy"]["matrix"]["optimizer"] = ["fallback"]
        self.assertNotEqual(job_names(fixture), expected)
        fixture["jobs"]["renamed"] = fixture["jobs"].pop("verify")
        self.assertNotEqual(job_names(fixture), expected)

    def test_only_a_job_that_a_person_starts_is_left_out(self):
        fixture = {"jobs": {"verify": {}, "extra": {"if": MANUAL_ONLY + "inputs.attest"}}}
        self.assertEqual(job_names(fixture), {"verify"})
        for condition in ("inputs.attest", MANUAL_ONLY + "inputs.attest || always()", MANUAL_ONLY + "${{ inputs.attest }}"):
            fixture["jobs"]["extra"]["if"] = condition
            with self.assertRaises(ValueError):
                job_names(fixture)
        fixture["jobs"]["extra"] = {"if": MANUAL_ONLY + "inputs.attest", "name": "verify"}
        with self.assertRaises(ValueError):
            job_names(fixture)

    def test_package_source_and_helper_changes_require_package_matrix(self):
        for path in ("native/Cargo.toml", "native/core/Cargo.toml",
                     "native/a/b/Cargo.toml", "native/Cargo.lock",
                     "native/core/src/lib.rs", "native/models/build.rs",
                     "essential/src-tauri/Cargo.toml", "essential/src-tauri/Cargo.lock",
                     "essential/src-tauri/tauri.conf.json", "essential/frontend/app.ts",
                     "essential/src-tauri/icons/icon.png", "LICENSE",
                     "tools/essential_package_probe.py", "tools/essential_package_lifecycle.py",
                     "tools/essential_package_rebuild_diff.py", "tools/essential_package_reassembly.py",
                     "tools/essential_release_manifest.py", "tools/essential_release_sbom.py",
                     "tools/essential_rebuild_paths.py", "tools/essential_contract_fixture.py",
                     "tests/test_essential_package_reassembly.py",
                     "tests/test_essential_release_signature_fixture.py",
                     "tests/test_essential_rebuild_paths.py", "tests/test_local_knowledge.py",
                     "tests/test_v011.py", "tests/test_qwen4exp.py",
                     "tests/test_research_campaigns.py", "tests/test_validation_scheduling.py"):
            with self.subTest(path=path):
                self.assertIn("essential-package-verify.yml", q.workflows_for(
                    [{"filename": path, "status": "modified"}], 1))
                self.assertIn("essential-package-verify.yml", q.workflows_for(
                    [{"filename": "docs/renamed.txt", "previous_filename": path,
                      "status": "renamed"}], 1))
        for path in ("native-other/Cargo.toml", "docs/native/Cargo.toml",
                     "essential-other/frontend/app.ts", "tools/essential_rebuild_paths.py.bak",
                     "tools/nested/essential_package_probe.py", "docs/architecture/essential-release-trust.md",
                     "tests/test_auto_queue.py", "collective/cloudflare/worker.mjs"):
            with self.subTest(path=path):
                self.assertNotIn("essential-package-verify.yml", q.workflows_for(
                    [{"filename": path, "status": "modified"}], 1))

    def test_collective_dependencies_and_test_glob(self):
        for path in ("collective/learning/baseline.py",
                     "collective/learning/closed_executor.py",
                     "native/contracts/src/lib.rs", "native/Cargo.toml",
                     "native/Cargo.lock", "collective/cloudflare/worker.test.mjs"):
            with self.subTest(path=path):
                self.assertIn("collective-staging-verify.yml", q.workflows_for(
                    [{"filename": path, "status": "modified"}], 1))
        self.assertIn("collective-learning.yml", q.workflows_for(
            [{"filename": "tests/test_collective_new.py", "status": "added"}], 1))
        self.assertNotIn("collective-learning.yml", q.workflows_for(
            [{"filename": "tests/nested/test_collective_new.py", "status": "added"}], 1))

    def test_rename_checks_both_source_and_destination(self):
        paths = ("native/models/Cargo.toml", "collective/learning/baseline.py")
        for source, target in (paths, paths[::-1]):
            with self.subTest(source=source, target=target):
                result = q.workflows_for([{"filename": target,
                    "previous_filename": source, "status": "renamed"}], 1)
                self.assertEqual(set(result), set(q.REQUIRED) | {
                    "essential-package-verify.yml", "collective-staging-verify.yml",
                    "collective-learning.yml"})
        for path, workflow in (("native/Cargo.lock", "essential-package-verify.yml"),
                               ("collective/cloudflare/worker.mjs",
                                "collective-staging-verify.yml")):
            result = q.workflows_for([{"filename": "docs/renamed.txt",
                "previous_filename": path, "status": "renamed"}], 1)
            self.assertIn(workflow, result)
        with self.assertRaises(q.ApiError):
            q.workflows_for([{"filename": "docs/renamed.txt", "status": "renamed"}], 1)

    def test_glob_is_segment_bounded_and_unsupported_policy_abstains(self):
        self.assertTrue(q.path_matches("collective/learning/deep/x.py",
                                      "collective/learning/**"))
        self.assertFalse(q.path_matches("collective/learning", "collective/learning/**"))
        self.assertFalse(q.path_matches("collective/learning-old/x.py",
                                       "collective/learning/**"))
        self.assertFalse(q.path_matches("tools/nested/test_orbitaal.py",
                                       "tools/*orbitaal*.py"))
        for pattern in ("!native/**", "native/**/**/Cargo.toml",
                        "native/[ab]/Cargo.toml", "native/**x/Cargo.toml"):
            with self.assertRaises(q.ApiError):
                q.path_matches("native/a/Cargo.toml", pattern)


    def test_trusted_main_queue_workflow_and_token_scope(self):
        workflow = load_workflow("auto-queue.yml")
        self.assertEqual(set(workflow["on"]),
                         {"workflow_run", "check_run", "push", "schedule", "workflow_dispatch"})
        self.assertEqual(workflow["on"]["check_run"], {"types": ["completed"]})
        self.assertEqual(workflow["on"]["push"], {"branches": [q.BASE]})
        self.assertEqual(workflow["on"]["schedule"], [{"cron": "*/15 * * * *"}])
        self.assertEqual(workflow["on"]["workflow_dispatch"]["inputs"]["dry_run"]["default"],
                         "true")
        self.assertEqual(workflow["permissions"],
                         {"contents": "read", "actions": "read", "pull-requests": "read"})
        self.assertEqual(workflow["concurrency"],
                         {"group":
                          # The events and branches the job ignores: they must not push out a waiting run.
                          "${{ (github.event_name == 'check_run' && "
                          f"github.event.check_run.name != '{q.REVIEW_CHECK}' || "
                          "github.event_name == 'workflow_run' && "
                          "github.event.workflow_run.event != 'pull_request' || "
                          f"github.ref != 'refs/heads/{q.BASE}') && "
                          "format('ignored-{0}', github.run_id) || 'autoference-central-merge-queue' }}",
                          "cancel-in-progress": "false"})
        self.assertEqual(set(workflow["jobs"]), {"reconcile"})
        job = workflow["jobs"]["reconcile"]
        self.assertEqual(job["environment"], "auto-queue")
        self.assertNotIn("permissions", job)
        self.assertEqual(" ".join(job["if"].split()),
            "${{ github.repository == 'BaryonOS/Autoference' && "
            "github.ref == 'refs/heads/main' && "
            "(github.event_name != 'workflow_run' || "
            "github.event.workflow_run.event == 'pull_request') && "
            "(github.event_name != 'check_run' || "
            f"github.event.check_run.name == '{q.REVIEW_CHECK}') && "
            "(vars.AUTOQUEUE_ENABLED == 'true' || github.event_name == 'workflow_dispatch') }}")
        checkout, mint, execute = job["steps"]
        self.assertRegex(checkout["uses"], r"^actions/checkout@[0-9a-f]{40}$")
        self.assertEqual(checkout["with"], {"ref": "${{ github.sha }}",
                                           "persist-credentials": "false"})
        self.assertRegex(mint["uses"], r"^actions/create-github-app-token@[0-9a-f]{40}$")
        self.assertEqual(mint["id"], "app")
        self.assertEqual(mint["with"], {
            "client-id": "${{ vars.AUTOQUEUE_APP_CLIENT_ID }}",
            "private-key": "${{ secrets.AUTOQUEUE_APP_PRIVATE_KEY }}",
            "owner": "BaryonOS", "repositories": "Autoference",
            "permission-contents": "write", "permission-pull-requests": "write",
            "permission-merge-queues": "write", "permission-actions": "read",
        })
        self.assertEqual(execute["run"], "python3 tools/auto_queue.py")
        self.assertEqual(execute["env"], {
            "GH_TOKEN": "${{ steps.app.outputs.token }}",
            "AUTOQUEUE_APPLY": "${{ steps.app.outputs.token != '' && "
                "vars.AUTOQUEUE_ENABLED == 'true' && "
                "(github.event_name != 'workflow_dispatch' || inputs.dry_run == false) }}",
        })


if __name__ == "__main__":
    unittest.main()
