"""Synthetic tests: no network or credentials."""
from contextlib import redirect_stdout
import copy
from datetime import datetime, timedelta, timezone
from email.message import Message
import io
import unittest
import unittest.mock
import urllib.error

from tools import auto_queue as q

HEAD = "a" * 40
BASE = "b" * 40


def listed():
    return {"number": 7, "draft": False, "author_association": "MEMBER",
            "user": {"login": "member", "type": "User"},
            "head": {"repo": {"full_name": q.REPO}, "sha": HEAD, "ref": "feature/example"},
            "base": {"ref": "main"}}


def detail():
    return {"id": "test-pr", "number": 7, "state": "OPEN", "isDraft": False,
            "isCrossRepository": False, "isInMergeQueue": False, "isMergeQueueEnabled": True,
            "baseRefName": "main", "baseRefOid": BASE, "baseRef": {"target": {"oid": BASE}},
            "headRefName": "feature/example",
            "headRefOid": HEAD, "changedFiles": 1, "headRepository": {"nameWithOwner": q.REPO},
            "commits": {"nodes": [{"commit": {"oid": HEAD, "message": "Test feature"}}]},
            "mergeable": "MERGEABLE", "mergeStateStatus": "CLEAN", "reviewDecision": None,
            "labels": {"nodes": [], "pageInfo": {"hasNextPage": False}},
            "reviewThreads": {"nodes": [], "pageInfo": {"hasNextPage": False}},
            "timelineItems": {"nodes": []}}


def run(run_id=1, created="2026-12-08T12:00:00Z", conclusion="success"):
    return {"id": run_id, "created_at": created, "status": "completed", "conclusion": conclusion,
            "event": "pull_request", "head_sha": HEAD, "head_repository": {"full_name": q.REPO},
            "head_branch": "feature/example", "pull_requests": [{"number": 7, "base": {"ref": "main"}}]}


class Fake:
    def __init__(self):
        self.pr = detail()
        self.latest = None
        self.reviews = []
        self.mutations = []
        self.reads = 0

    def detail(self, number):
        self.reads += 1
        return copy.deepcopy(self.latest if self.reads > 1 and self.latest else self.pr)

    def get(self, suffix):
        return listed()

    def pages(self, suffix, field=None, **params):
        if suffix.endswith("/files"):
            return [{"filename": "README.md", "status": "modified"}]
        if suffix == "/commits/" + HEAD + "/check-runs":
            return self.reviews
        if suffix.endswith("/runs"):
            workflow = suffix.split("/")[-2]
            return [run(list(q.REQUIRED).index(workflow) + 1)]
        if suffix.endswith("/jobs"):
            workflow = list(q.REQUIRED)[int(suffix.split("/")[-2]) - 1]
            return [{"name": n, "status": "completed", "conclusion": "success"}
                    for n in q.REQUIRED[workflow]]
        raise AssertionError(suffix)

    def graphql(self, query, variables):
        self.mutations.append((query, variables))
        return {"enqueuePullRequest": {"mergeQueueEntry": {"id": "entry", "position": 1}}}


class AutoQueueTests(unittest.TestCase):
    def test_a_running_review_bot_is_awaited_for_a_limited_time(self):
        for status, minutes, result in (("in_progress", 5, "waiting for the review bot"),
                                        ("queued", 5, "waiting for the review bot"),
                                        ("completed", 5, "enqueued"), ("in_progress", 31, "enqueued")):
            with self.subTest(status=status, minutes=minutes):
                gh = Fake()
                started = datetime.now(timezone.utc) - timedelta(minutes=minutes)
                gh.reviews = [{"status": status, "started_at": started.isoformat()}]
                self.assertEqual(q.reconcile_one(gh, listed(), True), result)
                self.assertEqual(len(gh.mutations), int(result == "enqueued"))
        gh = Fake()
        gh.reviews = [{"status": "queued", "started_at": None}]  # no start, so no limit: do not wait
        self.assertEqual(q.reconcile_one(gh, listed(), True), "enqueued")

    def test_direct_collaborator_evidence_is_identity_bound_and_rechecked(self):
        actor = {"type": "User", "login": "fixture", "id": 17}
        pr = dict(listed(), user=actor, author_association="CONTRIBUTOR")
        proof = {"permission": "write", "user": dict(actor, permissions={"push": True})}
        path = "/collaborators/fixture/permission"
        for association in ("NONE", "CONTRIBUTOR"):
            initial = dict(pr, author_association=association)
            for apply in (False, True):
                gh = Fake()
                gh.get = unittest.mock.Mock(side_effect=[proof, initial, proof])
                self.assertEqual(q.reconcile_one(gh, initial, apply),
                                 "enqueued" if apply else "eligible (dry run)")
                self.assertEqual(gh.get.call_args_list, [unittest.mock.call(p)
                                                        for p in (path, "/pulls/7", path)])
                self.assertEqual(len(gh.mutations), int(apply))
        for denied in ({}, dict(proof, permission="read"), dict(proof, permission="none"),
                       dict(proof, user=actor), dict(proof, user=dict(proof["user"], id=18)),
                       dict(proof, user=dict(proof["user"], type="Bot")),
                       dict(proof, user=dict(proof["user"], login="other")),
                       dict(proof, user=dict(actor, permissions={"push": 1}))):
            for responses in ([denied], [proof, pr, denied]):
                gh = Fake()
                gh.get = unittest.mock.Mock(side_effect=responses)
                self.assertNotEqual(q.reconcile_one(gh, pr, True), "enqueued")
                self.assertFalse(gh.mutations)
        gh = Fake()
        gh.get = unittest.mock.Mock(side_effect=[proof, dict(pr, user=dict(actor, id=18))])
        self.assertEqual(q.reconcile_one(gh, pr, True), "trust or head changed")
        self.assertFalse(gh.mutations)

    def test_malformed_or_external_authors_never_trigger_permission_reads(self):
        actor = {"type": "User", "login": "fixture", "id": 17}
        pr = dict(listed(), user=actor, author_association="NONE")
        for change in ({"head": {"repo": None}}, {"base": {"ref": "other"}}, {"draft": True},
                       {"author_association": "UNKNOWN"}, {"author_association": None},
                       {"user": dict(actor, login="../other")}, {"user": dict(actor, id=True)},
                       {"user": dict(actor, type="Bot")}):
            gh = Fake()
            gh.get = unittest.mock.Mock(side_effect=AssertionError)
            self.assertNotEqual(q.reconcile_one(gh, dict(pr, **change), True), "enqueued")
            gh.get.assert_not_called()
            self.assertFalse(gh.mutations)

    def test_missing_collaborator_is_a_refusal_but_throttling_still_stops_the_pass(self):
        pr = dict(listed(), author_association="NONE")
        pr["user"]["id"] = 17
        for headers in ({}, {"Retry-After": "30"}, {"X-RateLimit-Remaining": "0"}):
            gh = q.GitHub("fixture")
            error = urllib.error.HTTPError("https://api.github.com/", 404, "unavailable",
                                           headers, io.BytesIO(b"private"))
            with unittest.mock.patch.object(gh.opener, "open", side_effect=error):
                if headers:
                    with self.assertRaises(q.QuotaError):
                        q.reconcile_one(gh, pr, True)
                else:
                    self.assertEqual(q.reconcile_one(gh, pr, True),
                                     "repository collaborator authority not established")
                    self.assertIsNone(gh.quota_stop)
            self.assertTrue(error.closed)
            self.assertEqual(gh.api_attempts, {"REST": 1, "GraphQL": 0})

    def test_draft_never_implies_a_collaborator_decision(self):
        for association in ("NONE", "CONTRIBUTOR"):
            for draft, expected in ((True, "draft"), (None, "draft status unavailable")):
                gh = Fake()
                gh.get = unittest.mock.Mock(side_effect=AssertionError("unexpected permission lookup"))
                pr = dict(listed(), author_association=association, draft=draft)
                pr["user"]["id"] = 17
                self.assertEqual(q.reconcile_one(gh, pr, True), expected)
                gh.get.assert_not_called()
                self.assertEqual((gh.reads, gh.mutations), (0, []))

    def test_listing_refusals_are_specific_fixed_and_private(self):
        for change, expected in (
            ({"draft": True}, "draft"),
            ({"draft": None}, "draft status unavailable"),
            ({"base": {"ref": "fixture"}}, "wrong or missing base"),
            ({"head": {"repo": None}}, "external or missing head repository"),
            ({"author_association": "fixture-value"}, "untrusted association"),
            ({"author_association": None}, "missing association"),
            ({"user": {"type": "Bot", "login": "fixture-value"}}, "untrusted author type"),
        ):
            with self.subTest(expected=expected):
                gh = Fake()
                self.assertEqual(q.reconcile_one(gh, dict(listed(), **change), True), expected)
                self.assertEqual((gh.reads, gh.mutations), (0, []))

    def test_dependency_can_land_after_pr_creation_but_live_base_must_stay_fixed(self):
        gh = Fake()
        gh.pr["baseRefOid"] = "d" * 40
        gh.pr["commits"]["nodes"][0]["commit"]["message"] = "Autoference-Depends-On: #8"
        def get(suffix, **params):
            if suffix == "/pulls/8":
                return {"number": 8, "merged": True, "merge_commit_sha": BASE,
                        "base": {"ref": "main", "repo": {"full_name": q.REPO}},
                        "head": {"repo": {"full_name": q.REPO}}}
            self.assertEqual(suffix, "/pulls/7")
            return listed()
        gh.get = get
        self.assertEqual(q.reconcile_one(gh, listed(), False), "eligible (dry run)")
        for ref in (None, {}, {"target": None}, {"target": {"oid": "bad"}},
                    {"target": {"oid": "e" * 40}}):
            gh.reads = 0
            gh.latest = dict(gh.pr, baseRef=ref)
            self.assertNotEqual(q.reconcile_one(gh, listed(), True), "enqueued")
            self.assertEqual(gh.mutations, [])

    def test_trust_and_dependabot(self):
        p = listed()
        self.assertTrue(q.trusted(p))
        p["head"]["repo"]["full_name"] = "stranger/Autoference"
        self.assertFalse(q.trusted(p))
        p = listed()
        p["author_association"] = "CONTRIBUTOR"
        self.assertFalse(q.trusted(p))
        p["user"] = {"login": "dependabot[bot]", "type": "Bot"}
        p["head"]["ref"] = "dependabot/pip/example"
        self.assertTrue(q.trusted(p))
        p["user"]["type"] = "User"
        self.assertFalse(q.trusted(p))

    def test_draft_conflict_pending_and_queue(self):
        for key, value in [("isDraft", True), ("mergeable", "CONFLICTING"),
                           ("mergeStateStatus", "BLOCKED"), ("isInMergeQueue", True),
                           ("isMergeQueueEnabled", False), ("reviewDecision", "CHANGES_REQUESTED")]:
            p = detail()
            p[key] = value
            self.assertIsNotNone(q.block_reason(p))

    def test_review_hold_and_incomplete_data(self):
        p = detail()
        p["reviewThreads"]["nodes"] = [{"isResolved": False}]
        self.assertIsNotNone(q.block_reason(p))
        p = detail()
        p["labels"]["nodes"] = [{"name": q.HOLD}]
        self.assertIsNotNone(q.block_reason(p))
        p = detail()
        p["reviewThreads"]["pageInfo"]["hasNextPage"] = True
        self.assertIsNotNone(q.block_reason(p))

    def test_conditional_workflows_and_rename(self):
        files = [{"filename": "renamed.txt", "previous_filename": "essential/package-lock.json", "status": "renamed"},
                 {"filename": "collective/cloudflare/closed/package.json", "status": "modified"},
                 {"filename": "tools/test_orbitaal_probe.py", "status": "modified"}]
        result = q.workflows_for(files, 3)
        self.assertIn("essential-package-verify.yml", result)
        self.assertIn("collective-staging-verify.yml", result)
        self.assertIn("orbitaal-verify.yml", result)
        self.assertNotIn("collective-learning.yml", result)
        self.assertFalse(q.path_matches("tools/nested/test_orbitaal.py", "tools/*orbitaal*.py"))
        with self.assertRaises(q.ApiError):
            q.workflows_for(files, 4)

    def test_exact_head_latest_success(self):
        p = detail()
        old = run()
        other = run(2)
        other["head_sha"] = "c" * 40
        self.assertEqual(q.latest_success([other, old], p, None), old)
        new = run(3, "2026-12-08T12:01:00Z", "failure")
        self.assertIsNone(q.latest_success([old, new], p, None))
        new["status"] = "in_progress"
        self.assertIsNone(q.latest_success([old, new], p, None))

    def test_removed_queue_head_no_retry_on_old_ci(self):
        p = detail()
        removed = {"createdAt": "2026-12-08T12:05:00Z", "beforeCommit": {"oid": HEAD}}
        fresh = run(2, "2026-12-08T12:10:00Z")
        self.assertIsNone(q.latest_success([fresh], p, removed))
        removed["beforeCommit"]["oid"] = "c" * 40
        self.assertIsNone(q.latest_success([run()], p, removed))
        self.assertEqual(q.latest_success([fresh], p, removed), fresh)

    def test_missing_skipped_duplicate_jobs(self):
        job = {"name": "native", "status": "completed", "conclusion": "success"}
        self.assertTrue(q.jobs_pass([job], {"native"}))
        self.assertFalse(q.jobs_pass([], {"native"}))
        self.assertFalse(q.jobs_pass([dict(job, conclusion="skipped")], {"native"}))
        self.assertFalse(q.jobs_pass([job, job], {"native"}))

    def test_dry_run_and_exact_head_enqueue(self):
        gh = Fake()
        self.assertEqual(q.reconcile_one(gh, listed(), False), "eligible (dry run)")
        self.assertEqual(gh.mutations, [])
        gh = Fake()
        self.assertEqual(q.reconcile_one(gh, listed(), True), "enqueued")
        self.assertEqual(gh.mutations, [(q.ENQUEUE, {"id": "test-pr", "head": HEAD})])

    def test_head_race_and_queue_race_no_mutation(self):
        for change in ({"headRefOid": "c" * 40}, {"baseRefOid": "d" * 40}, {"isInMergeQueue": True}):
            gh = Fake()
            gh.latest = dict(detail(), **change)
            self.assertNotEqual(q.reconcile_one(gh, listed(), True), "enqueued")
            self.assertEqual(gh.mutations, [])


    def test_exact_head_run_rejects_wrong_event_repository_branch_or_pr(self):
        for change in (
            {"event": "workflow_dispatch"},
            {"event": "merge_group"},
            {"head_sha": "c" * 40},
            {"head_repository": {"full_name": "other/Autoference"}},
            {"head_branch": "feature/other"},
            {"pull_requests": [{"number": 8, "base": {"ref": "main"}}]},
            {"pull_requests": [{"number": 7, "base": {"ref": "other"}}]},
        ):
            with self.subTest(change=change):
                self.assertIsNone(q.latest_success([dict(run(), **change)], detail(), None))

    def test_hold_conflict_or_review_appearing_after_checks_blocks_enqueue(self):
        for change in (
            {"labels": {"nodes": [{"name": q.HOLD}], "pageInfo": {"hasNextPage": False}}},
            {"mergeable": "CONFLICTING"},
            {"reviewDecision": "CHANGES_REQUESTED"},
            {"reviewThreads": {"nodes": [{"isResolved": False}],
                               "pageInfo": {"hasNextPage": False}}},
            {"timelineItems": {"nodes": [{"createdAt": "2026-12-08T12:05:00Z",
                                         "beforeCommit": {"oid": HEAD}}]}},
        ):
            with self.subTest(change=change):
                gh = Fake()
                gh.latest = dict(detail(), **change)
                self.assertNotEqual(q.reconcile_one(gh, listed(), True), "enqueued")
                self.assertEqual(gh.mutations, [])

    def test_optional_workflow_requires_latest_successful_jobs(self):
        optional = "essential-package-verify.yml"
        jobs = q.OPTIONAL[optional][1]

        class PackageFake(Fake):
            def __init__(self):
                super().__init__()
                self.package_runs = []
                self.package_jobs = []

            def pages(self, suffix, field=None, **params):
                if suffix.endswith("/files"):
                    return [{"filename": "native/Cargo.lock", "status": "modified"}]
                if suffix == "/actions/workflows/" + optional + "/runs":
                    self.assert_request(params)
                    return self.package_runs
                if suffix == "/actions/runs/99/jobs":
                    if params != {"filter": "latest"}:
                        raise AssertionError(params)
                    return self.package_jobs
                # native/Cargo.lock also triggers staging verification.
                if suffix == "/actions/workflows/collective-staging-verify.yml/runs":
                    return [run(98)]
                if suffix == "/actions/runs/98/jobs":
                    return [{"name": "offline", "status": "completed", "conclusion": "success"}]
                return super().pages(suffix, field, **params)

            def assert_request(self, params):
                if params != {"event": "pull_request", "head_sha": HEAD}:
                    raise AssertionError(params)

        good_jobs = [{"name": name, "status": "completed", "conclusion": "success"}
                     for name in sorted(jobs)]
        for runs, actual_jobs in (
            ([], good_jobs),
            ([run(99, conclusion="failure")], good_jobs),
            ([run(99)], good_jobs[:-1]),
            ([run(99)], [dict(good_jobs[0], conclusion="skipped"), *good_jobs[1:]]),
        ):
            gh = PackageFake()
            gh.package_runs, gh.package_jobs = runs, actual_jobs
            self.assertNotEqual(q.reconcile_one(gh, listed(), True), "enqueued")
            self.assertEqual(gh.mutations, [])
        gh = PackageFake()
        gh.package_runs, gh.package_jobs = [run(99)], good_jobs
        self.assertEqual(q.reconcile_one(gh, listed(), True), "enqueued")

    def test_queue_mutation_without_entry_is_not_success(self):
        class Unconfirmed(Fake):
            def graphql(self, query, variables):
                self.mutations.append((query, variables))
                return {"enqueuePullRequest": {"mergeQueueEntry": None}}

        gh = Unconfirmed()
        with self.assertRaisesRegex(q.ApiError, "enqueue not confirmed"):
            q.reconcile_one(gh, listed(), True)
        self.assertEqual(gh.mutations, [(q.ENQUEUE, {"id": "test-pr", "head": HEAD})])


class DependencyTests(unittest.TestCase):
    def test_strict_head_commit_trailer(self):
        for message in ("Autoference-Depends-On: #7",
                        "Autoference-Depends-On: #8, #8",
                        "Autoference-Depends-On: #0",
                        "Autoference-Depends-On: https://example.invalid/a/pull/8",
                        "Autoference-Depends-On: #8\nAutoference-Depends-On: #9",
                        " Autoference-Depends-On: #8",
                        "autoference-depends-on: #8",
                        "Autoference-Depends-On: #1, #2, #3, #4, #5, #6, #8, #9, #10"):
            with self.subTest(message=message):
                pr = detail()
                pr["commits"]["nodes"][0]["commit"]["message"] = message
                with self.assertRaisesRegex(q.ApiError, "invalid dependency"):
                    q.declared_dependencies(pr)
        pr = detail()
        pr["body"] = "<!-- autoference-depends-on: #99 -->"
        pr["commits"]["nodes"][0]["commit"]["message"] = (
            "Release note.\n\nAutoference-Depends-On: #8, #10\nSigned-off-by: Example")
        self.assertEqual(q.declared_dependencies(pr), (8, 10))
        for commits in (None, {}, {"nodes": []}, {"nodes": [None]},
                        {"nodes": [{"commit": {"oid": BASE, "message": "Existing"}}]},
                        {"nodes": [{"commit": {"oid": HEAD}}]}):
            with self.subTest(commits=commits):
                with self.assertRaisesRegex(q.ApiError, "could not be inspected"):
                    q.declared_dependencies({**detail(), "commits": commits})

    def test_queue_requires_dependency_ancestry_and_stable_declaration(self):
        sha = "c" * 40
        dependency = {"number": 8, "merged": True, "merge_commit_sha": sha,
                      "base": {"ref": "main", "repo": {"full_name": q.REPO}},
                      "head": {"repo": {"full_name": q.REPO}}}

        def run_case(prerequisite, comparison, latest_message=None, latest_oid=HEAD):
            gh = Fake()
            gh.pr["commits"]["nodes"][0]["commit"]["message"] = "Autoference-Depends-On: #8"
            if latest_message is not None:
                gh.latest = copy.deepcopy(gh.pr)
                gh.latest["commits"]["nodes"][0]["commit"] = {
                    "message": latest_message, "oid": latest_oid}
            read = gh.get

            def get(suffix, **params):
                if suffix == "/pulls/8":
                    return prerequisite
                if suffix == "/compare/" + sha + "..." + BASE:
                    self.assertEqual(params, {"per_page": 1})
                    return comparison
                return read(suffix)
            gh.get = get
            return q.reconcile_one(gh, listed(), True), gh.mutations

        ancestor = {"status": "ahead", "merge_base_commit": {"sha": sha}}
        result, mutations = run_case(dependency, ancestor)
        self.assertEqual((result, len(mutations)), ("enqueued", 1))
        result, mutations = run_case({**dependency, "merge_commit_sha": BASE}, None)
        self.assertEqual((result, len(mutations)), ("enqueued", 1))
        for bad in ({**dependency, "merged": False},
                    {**dependency, "base": {"ref": "side", "repo": {"full_name": q.REPO}}},
                    {**dependency, "head": {"repo": {"full_name": "other/repo"}}}):
            self.assertEqual(run_case(bad, ancestor), ("dependency #8 not merged into main", []))
        self.assertEqual(run_case(dependency, {"status": "diverged", "merge_base_commit": {"sha": sha}}),
                         ("dependency #8 absent from current main", []))
        self.assertEqual(run_case(dependency, ancestor, "Autoference-Depends-On: #9"),
                         ("dependency declaration changed during evaluation", []))
        self.assertEqual(run_case(dependency, ancestor, "Autoference-Depends-On: #8", BASE),
                         ("dependency declaration could not be inspected", []))


class QuotaTests(unittest.TestCase):
    def test_confirmed_installation_denial_allows_later_reads(self):
        gh = q.GitHub("fixture")
        headers = Message()
        headers["X-RateLimit-Remaining"] = "4999"
        failure = urllib.error.HTTPError(
            "https://api.github.com/", 403, "denied", headers,
            io.BytesIO(b'{"message":"Resource not accessible by integration"}'))
        response = io.BytesIO(b'{"success": true}')
        response.headers = Message()
        with unittest.mock.patch.object(gh.opener, "open", side_effect=[failure, response]):
            with self.assertRaisesRegex(q.ApiError, "^HTTP 403: installation access denied$"):
                gh.request("/first")
            self.assertEqual(gh.request("/second"), {"success": True})
        self.assertTrue(failure.closed)
        self.assertEqual(gh.api_attempts, {"REST": 2, "GraphQL": 0})

    def test_access_denials_stop_the_pass_and_sanitize_headers(self):
        for status in (403, 429):
            with self.subTest(status=status):
                gh = q.GitHub("fixture")
                headers = Message()
                headers["X-RateLimit-Reset"] = "1796912345"
                headers["Retry-After"] = "arbitrary unsafe text"
                failure = urllib.error.HTTPError("https://api.github.com/", status, "unsafe detail",
                                                 headers, io.BytesIO())
                with unittest.mock.patch.object(gh.opener, "open", side_effect=failure) as call:
                    for _ in range(2):
                        with self.assertRaisesRegex(q.QuotaError,
                                r"^API quota or access unavailable \(X-RateLimit-Reset=1796912345\)$"):
                            gh.request("/test")
                    self.assertEqual(call.call_count, 1)
                self.assertTrue(failure.closed)
                self.assertEqual(gh.api_attempts, {"REST": 1, "GraphQL": 0})

    def test_remaining_zero_preserves_success_and_blocks_next_request(self):
        gh = q.GitHub("fixture")
        response = io.BytesIO(b'{"success": true}')
        response.headers = Message()
        response.headers["X-RateLimit-Remaining"] = "0"
        response.headers["Retry-After"] = "120"
        with unittest.mock.patch.object(gh.opener, "open", return_value=response) as call:
            self.assertEqual(gh.request("/test"), {"success": True})
            with self.assertRaisesRegex(q.QuotaError, "Retry-After=120"):
                gh.request("/test")
            self.assertEqual(call.call_count, 1)

    def test_graphql_throttle_stops_future_requests(self):
        for body in (b'{"errors":[{"type":"RATE_LIMITED"}]}',
                     b'{"errors":[{"extensions":{"code":"RATE_LIMITED"}}]}'):
            with self.subTest(body=body):
                gh = q.GitHub("fixture")
                response = io.BytesIO(body)
                response.headers = Message()
                with unittest.mock.patch.object(gh.opener, "open", return_value=response) as call:
                    with self.assertRaisesRegex(q.QuotaError, "GraphQL quota unavailable"):
                        gh.graphql("query", {})
                    with self.assertRaises(q.QuotaError):
                        gh.request("/test")
                    self.assertEqual(call.call_count, 1)
                    self.assertEqual(gh.api_attempts, {"REST": 0, "GraphQL": 1})

    def test_quota_exception_stops_iterating_prs(self):
        gh = unittest.mock.Mock()
        gh.pages.return_value = [{"number": 1}, {"number": 2}]
        gh.api_attempts = {"REST": 2, "GraphQL": 1}
        with unittest.mock.patch.dict(q.os.environ, {"GITHUB_REPOSITORY": q.REPO,
                "GITHUB_REF": "refs/heads/main", "GH_TOKEN": "fixture"}), \
                unittest.mock.patch.object(q, "GitHub", return_value=gh), \
                unittest.mock.patch.object(q, "reconcile_one", side_effect=q.QuotaError("quota")) as case, \
                redirect_stdout(io.StringIO()) as output:
            self.assertEqual(q.main(), 1)
        self.assertIn("Queue reconciliation failed: quota", output.getvalue())
        self.assertIn("API attempts: REST=2, GraphQL=1", output.getvalue())
        case.assert_called_once_with(gh, {"number": 1}, False)


if __name__ == "__main__":
    unittest.main()
