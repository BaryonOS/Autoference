#!/usr/bin/env python3
"""Trusted-main merge-queue reconciliation. No PR code, artifacts or direct merges."""
from datetime import datetime, timedelta, timezone
import json
import os
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

REPO = "BaryonOS/Autoference"
BASE = "main"
HOLD = "autoqueue:hold"
TRUSTED = {"OWNER", "MEMBER", "COLLABORATOR"}
REVIEW_CHECK = "Graphify"
REVIEW_LIMIT = timedelta(minutes=30)  # a review bot that hangs must not hold the queue
SHA = re.compile(r"[0-9a-f]{40}\Z")
DEPENDENCY_PREFIX = re.compile(r"\s*Autoference-Depends-On\b", re.IGNORECASE)
DEPENDENCY_LINE = re.compile(r"Autoference-Depends-On: (#[1-9][0-9]{0,9}(?:, #[1-9][0-9]{0,9}){0,7})")
REQUIRED = {
    "verify.yml": {"verify (fallback)", "verify (optuna)"},
    "codeql.yml": {"analyze (actions)", "analyze (python)", "analyze (rust)",
                   "analyze (javascript-typescript)"},
    "essential-verify.yml": {"native (ubuntu-24.04)", "native (windows-latest)", "native (macos-latest)"},
}
OPTIONAL = {
    "essential-package-verify.yml": (
        (".github/workflows/essential-package-verify.yml", "essential/**", "native/**", "LICENSE",
         "tools/essential_package_*.py", "tools/python_runtime_boundary.py", "tools/essential_release_*.py",
         "tools/essential_rebuild_*.py", "tools/essential_contract_fixture.py",
         "tests/test_essential_package_*.py", "tests/test_essential_release_*.py",
         "tests/test_essential_rebuild_*.py", "tests/test_local_knowledge.py",
         "tests/test_v011.py", "tests/test_qwen4exp.py", "tests/test_research_campaigns.py",
         "tests/test_validation_scheduling.py"),
        {"package (ubuntu-24.04, deb)", "package (windows-latest, msi)", "package (macos-latest, app)"},
    ),
    "collective-staging-verify.yml": (
        ("collective/cloudflare/**", "collective/learning/**",
         "tests/test_cloudflare_staging.py", "native/contracts/**",
         "native/Cargo.toml", "native/Cargo.lock",
         ".github/workflows/collective-staging-verify.yml"),
        {"offline"},
    ),
    "collective-learning.yml": (
        ("collective/learning/**", "tests/test_collective*.py",
         ".github/workflows/collective-learning.yml"),
        {"fixture-training"},
    ),
    "orbitaal-verify.yml": (
        ("orbitaal_tui/**", "tests/test_orbitaal*.py", "tools/*orbitaal*.py",
         "requirements-orbitaal.txt", "dashboard.py",
         "docs/orbitaal-*.md", ".github/workflows/orbitaal-verify.yml"),
        {"terminal", "engine-compatibility (baseline)", "engine-compatibility (persistent-pinned)"},
    ),
}

PR_QUERY = """
query($number:Int!) {
  repository(owner:"BaryonOS",name:"Autoference") {
    pullRequest(number:$number) {
      id number state isDraft isCrossRepository isInMergeQueue isMergeQueueEnabled
      baseRefName baseRefOid headRefName headRefOid changedFiles
      baseRef { target { oid } }
      headRepository { nameWithOwner }
      commits(last:1) { nodes { commit { oid message } } }
      mergeable mergeStateStatus reviewDecision
      labels(first:100) { nodes { name } pageInfo { hasNextPage } }
      reviewThreads(first:100) { nodes { isResolved } pageInfo { hasNextPage } }
      timelineItems(last:1,itemTypes:[REMOVED_FROM_MERGE_QUEUE_EVENT]) {
        nodes { ... on RemovedFromMergeQueueEvent { createdAt beforeCommit { oid } } }
      }
    }
  }
}
"""
ENQUEUE = """
mutation($id:ID!,$head:GitObjectID!) {
  enqueuePullRequest(input:{pullRequestId:$id,expectedHeadOid:$head,jump:false}) {
    mergeQueueEntry { id position }
  }
}
"""

class ApiError(Exception):
    """Only fixed messages; never print API bodies or credentials."""


class QuotaError(ApiError):
    """Stop the complete reconciliation pass without retrying."""


class NotFound(ApiError):
    """A missing or invisible resource supplies no evidence."""


def quota_notice(headers):
    safe = []
    headers = headers or {}
    for name in ("X-RateLimit-Reset", "Retry-After"):
        value = headers.get(name, "")
        if re.fullmatch(r"[0-9]{1,14}", value):
            safe.append(f"{name}={value}")
    return "API quota or access unavailable" + (" (" + ", ".join(safe) + ")" if safe else "")


def confirmed_installation_denial(error):
    remaining = (error.headers or {}).get("X-RateLimit-Remaining", "")
    if not re.fullmatch(r"[1-9][0-9]{0,13}", remaining) or error.headers.get("Retry-After"):
        return False
    try:
        payload = json.loads(error.read(4096))
    except (OSError, ValueError):
        return False
    return isinstance(payload, dict) and payload.get("message") == "Resource not accessible by integration"


class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


class GitHub:
    def __init__(self, token):
        if not token:
            raise ApiError("missing token")
        self.token = token
        self.opener = urllib.request.build_opener(NoRedirect())
        self.quota_stop = None
        self.api_attempts = {"REST": 0, "GraphQL": 0}

    def request(self, path, body=None):
        if self.quota_stop:
            raise QuotaError(self.quota_stop)
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(
            "https://api.github.com" + path, data=data,
            headers={"Authorization": "Bearer " + self.token,
                     "Accept": "application/vnd.github+json",
                     "X-GitHub-Api-Version": "2022-11-28",
                     "Content-Type": "application/json",
                     "User-Agent": "autoference-merge-queue"},
        )
        self.api_attempts["GraphQL" if path == "/graphql" else "REST"] += 1
        try:
            with self.opener.open(req, timeout=20) as res:
                if res.headers.get("X-RateLimit-Remaining") == "0" or res.headers.get("Retry-After"):
                    self.quota_stop = quota_notice(res.headers)
                raw = res.read(16 * 1024 * 1024 + 1)
            if len(raw) > 16 * 1024 * 1024:
                raise ApiError("oversized API response")
            return json.loads(raw)
        except urllib.error.HTTPError as exc:
            with exc:
                if exc.code == 403 and confirmed_installation_denial(exc):
                    raise ApiError("HTTP 403: installation access denied") from None
                if (exc.code in (403, 429) or (exc.headers or {}).get("Retry-After")
                        or (exc.headers or {}).get("X-RateLimit-Remaining") == "0"):
                    self.quota_stop = quota_notice(exc.headers)
                    raise QuotaError(self.quota_stop) from None
                if exc.code == 404:
                    raise NotFound("HTTP 404") from None
            raise ApiError("HTTP " + str(exc.code)) from None
        except (OSError, ValueError):
            raise ApiError("API unavailable or malformed response") from None

    def get(self, suffix, **params):
        query = urllib.parse.urlencode(params)
        return self.request("/repos/" + REPO + suffix + ("?" + query if query else ""))

    def pages(self, suffix, field=None, **params):
        result = []
        for page in range(1, 21):
            payload = self.get(suffix, per_page=100, page=page, **params)
            items = payload.get(field) if field and isinstance(payload, dict) else payload
            if not isinstance(items, list):
                raise ApiError("incomplete pagination")
            result.extend(items)
            if len(items) < 100:
                return result
        raise ApiError("pagination limit; abstain")

    def graphql(self, query, variables):
        res = self.request("/graphql", {"query": query, "variables": variables})
        errors = res.get("errors") if isinstance(res, dict) else None
        if isinstance(errors, list) and any(isinstance(error, dict) and
                (error.get("type") == "RATE_LIMITED" or
                 isinstance(error.get("extensions"), dict) and
                 error["extensions"].get("code") == "RATE_LIMITED") for error in errors):
            self.quota_stop = "GraphQL quota unavailable"
            raise QuotaError(self.quota_stop)
        if not isinstance(res, dict) or errors or not isinstance(res.get("data"), dict):
            raise ApiError("GraphQL request rejected")
        return res["data"]

    def detail(self, number):
        return self.graphql(PR_QUERY, {"number": number})["repository"]["pullRequest"]


def trust_block(pr, github=None):
    # Keep rejection messages independent of logins and untrusted API text.
    head = pr.get("head") or {}
    repo = head.get("repo") or {}
    user = pr.get("user") or {}
    if repo.get("full_name") != REPO:
        return "external or missing head repository"
    if (pr.get("base") or {}).get("ref") != BASE:
        return "wrong or missing base"
    if pr.get("author_association") in TRUSTED and user.get("type") == "User":
        return None
    if (user.get("login") == "dependabot[bot]" and user.get("type") == "Bot"
            and (head.get("ref") or "").startswith("dependabot/")):
        return None
    if user.get("type") != "User":
        return "untrusted author type"
    # An installation can see less membership information than a maintainer.
    # Only a positive repository permission lookup can establish collaboration.
    login, uid = user.get("login"), user.get("id")
    if (github is not None and pr.get("draft") is False
            and pr.get("author_association") in ("NONE", "CONTRIBUTOR")
            and type(uid) is int and uid > 0 and isinstance(login, str)
            and re.fullmatch(r"[a-zA-Z0-9][a-zA-Z0-9-]{0,38}", login)):
        try:
            access = github.get("/collaborators/" + login + "/permission")
        except NotFound:
            return "repository collaborator authority not established"
        who = access.get("user") if isinstance(access, dict) else None
        if (isinstance(who, dict) and who.get("type") == "User"
                and who.get("login") == login and type(who.get("id")) is int and who["id"] == uid
                and access.get("permission") in ("admin", "write")
                and isinstance(who.get("permissions"), dict) and who["permissions"].get("push") is True):
            return None
        return "repository collaborator authority not established"
    return "untrusted association" if pr.get("author_association") else "missing association"


def trusted(pr):
    return trust_block(pr) is None


def main_tip(pr):
    return ((pr.get("baseRef") or {}).get("target") or {}).get("oid")


def block_reason(pr):
    if not pr or pr.get("state") != "OPEN" or pr.get("isDraft") is not False:
        return "closed or draft"
    if pr.get("baseRefName") != BASE or pr.get("isCrossRepository") is not False:
        return "wrong base or external contribution"
    if (pr.get("headRepository") or {}).get("nameWithOwner") != REPO:
        return "head repository unavailable"
    if pr.get("isMergeQueueEnabled") is not True:
        return "merge queue unavailable"
    if pr.get("isInMergeQueue") is not False:
        return "already queued or queue status unknown"
    if pr.get("mergeable") != "MERGEABLE" or pr.get("mergeStateStatus") not in {
        "CLEAN", "BEHIND", "HAS_HOOKS"
    }:
        return "merge status blocked or unknown"
    if pr.get("reviewDecision") not in {None, "APPROVED"}:
        return "review pending or changes requested"
    for field in ("labels", "reviewThreads"):
        conn = pr.get(field) or {}
        if conn.get("pageInfo", {}).get("hasNextPage") is not False or not isinstance(conn.get("nodes"), list):
            return "incomplete review or label evidence"
    if any(label.get("name") == HOLD for label in pr["labels"]["nodes"]):
        return "explicit hold"
    if any(thread.get("isResolved") is not True for thread in pr["reviewThreads"]["nodes"]):
        return "unresolved review thread"
    if not all(SHA.fullmatch(oid or "") for oid in
               (pr.get("headRefOid"), pr.get("baseRefOid"), main_tip(pr))):
        return "unverified commit identity"
    return None


def path_matches(path, pattern):
    # Deliberately support only the positive path-glob subset in our workflows.
    # A single ** segment spans directory levels (including zero in the middle);
    # a single * never crosses a slash. Unsupported policy syntax must abstain.
    parts = pattern.split("/")
    if parts.count("**") > 1 or any(
        p != "**" and ("**" in p or not re.fullmatch(r"[A-Za-z0-9._*-]+", p))
        for p in parts
    ):
        raise ApiError("unsupported workflow path pattern")
    expression = []
    for i, part in enumerate(parts):
        last = i == len(parts) - 1
        if part == "**":
            expression.append(r"(?:[^/]+/)*[^/]+" if last else r"(?:[^/]+/)*")
        else:
            expression.append(re.escape(part).replace(r"\*", "[^/]*"))
            if not last:
                expression.append("/")
    return re.fullmatch("".join(expression), path) is not None


def workflows_for(files, expected_count):
    if not isinstance(expected_count, int) or len(files) != expected_count or not files:
        raise ApiError("changed-file evidence incomplete")
    paths = []
    for item in files:
        if not isinstance(item.get("filename"), str):
            raise ApiError("missing changed-file path")
        paths.append(item["filename"])
        if item.get("status") == "renamed" and not isinstance(item.get("previous_filename"), str):
            raise ApiError("missing rename source")
        if isinstance(item.get("previous_filename"), str):
            paths.append(item["previous_filename"])
    result = dict(REQUIRED)
    for workflow, (patterns, jobs) in OPTIONAL.items():
        if any(path_matches(path, pattern) for path in paths for pattern in patterns):
            result[workflow] = jobs
    return result


def timestamp(value):
    return datetime.fromisoformat(value.replace("Z", "+00:00"))


def last_removal(pr):
    conn = pr.get("timelineItems") or {}
    nodes = conn.get("nodes")
    if not isinstance(nodes, list) or len(nodes) > 1:
        raise ApiError("incomplete queue history")
    return nodes[0] if nodes else None


def run_matches(run, pr):
    # The latest actual PR-triggered run for this exact head is authoritative.
    if (run.get("event") != "pull_request" or run.get("head_sha") != pr["headRefOid"]
            or (run.get("head_repository") or {}).get("full_name") != REPO
            or run.get("head_branch") != pr["headRefName"]):
        return False
    linked = run.get("pull_requests") or []
    return not linked or any(p.get("number") == pr["number"] and
                             p.get("base", {}).get("ref") == BASE for p in linked)


def latest_success(runs, pr, removed):
    matching = [run for run in runs if run_matches(run, pr)]
    if not matching:
        return None
    run = max(matching, key=lambda x: (timestamp(x["created_at"]), x["id"]))
    if run.get("status") != "completed" or run.get("conclusion") != "success":
        return None
    if removed:
        # Never retry a removed head on its old green PR evidence. Reruns retain
        # their original creation time. A new qualifying PR verification cycle
        # is required; if the removed commit is the head itself, require a new head.
        if (removed.get("beforeCommit") or {}).get("oid") == pr["headRefOid"]:
            return None
        if timestamp(run["created_at"]) <= timestamp(removed["createdAt"]):
            return None
    return run


def jobs_pass(jobs, required):
    for name in required:
        matches = [j for j in jobs if j.get("name") == name]
        if len(matches) != 1 or matches[0].get("status") != "completed" or matches[0].get("conclusion") != "success":
            return False
    return True


def declared_dependencies(pr):
    commits = pr.get("commits")
    nodes = commits.get("nodes") if isinstance(commits, dict) else None
    if not isinstance(nodes, list) or len(nodes) != 1 or not isinstance(nodes[0], dict):
        raise ApiError("dependency declaration could not be inspected")
    commit = nodes[0].get("commit")
    if (not isinstance(commit, dict) or commit.get("oid") != pr["headRefOid"]
            or not isinstance(commit.get("message"), str)):
        raise ApiError("dependency declaration could not be inspected")
    markers = [line for line in commit["message"].splitlines() if DEPENDENCY_PREFIX.match(line)]
    if not markers:
        return ()
    match = DEPENDENCY_LINE.fullmatch(markers[0])
    if len(markers) != 1 or not match:
        raise ApiError("invalid dependency declaration")
    numbers = tuple(int(item[1:]) for item in match.group(1).split(", "))
    if len(set(numbers)) != len(numbers) or pr["number"] in numbers:
        raise ApiError("invalid dependency declaration")
    return numbers


def dependency_block(github, numbers, base_sha):
    for number in numbers:
        dependency = github.get("/pulls/%d" % number)
        base = dependency.get("base") or {}
        head = dependency.get("head") or {}
        merge = dependency.get("merge_commit_sha") or ""
        if (dependency.get("number") != number or dependency.get("merged") is not True
                or base.get("ref") != BASE or (base.get("repo") or {}).get("full_name") != REPO
                or (head.get("repo") or {}).get("full_name") != REPO
                or not SHA.fullmatch(merge)):
            return f"dependency #{number} not merged into main"
        if merge != base_sha:
            ancestry = github.get("/compare/" + merge + "..." + base_sha, per_page=1)
            if (ancestry.get("status") != "ahead"
                    or (ancestry.get("merge_base_commit") or {}).get("sha") != merge):
                return f"dependency #{number} absent from current main"
    return None


def evidence(github, pr):
    removed = last_removal(pr)
    files = github.pages("/pulls/%d/files" % pr["number"])
    for workflow, jobs in workflows_for(files, pr["changedFiles"]).items():
        runs = github.pages("/actions/workflows/" + workflow + "/runs", "workflow_runs",
                            event="pull_request", head_sha=pr["headRefOid"])
        run = latest_success(runs, pr, removed)
        if run is None:
            return "waiting for current successful " + workflow
        actual = github.pages("/actions/runs/%d/jobs" % run["id"], "jobs", filter="latest")
        if not jobs_pass(actual, jobs):
            return "missing or unsuccessful jobs in " + workflow
    return None


def review_running(github, head):
    """GitHub checks open conversations only at admission, so wait for the bot that opens them.

    After new commits the check is only queued: that review starts once pushes stop for 30 minutes.
    """
    return any(run["status"] == "in_progress" and run["started_at"]
               and datetime.now(timezone.utc) - timestamp(run["started_at"]) < REVIEW_LIMIT
               for run in github.pages("/commits/" + head + "/check-runs", "check_runs",
                                       check_name=REVIEW_CHECK))


def reconcile_one(github, listed, apply):
    if listed.get("draft") is not False:
        return "draft" if listed.get("draft") is True else "draft status unavailable"
    reason = trust_block(listed, github)
    if reason:
        return reason
    n = listed["number"]
    pr = github.detail(n)
    reason = block_reason(pr)
    if reason:
        return reason
    if pr["headRefOid"] != listed.get("head", {}).get("sha"):
        return "head changed since listing"
    try:
        dependencies = declared_dependencies(pr)
    except ApiError as exc:
        return str(exc)
    # baseRefOid can retain the comparison base from before a prerequisite merged.
    reason = dependency_block(github, dependencies, main_tip(pr))
    if reason:
        return reason
    reason = evidence(github, pr)
    if reason:
        return reason
    if review_running(github, pr["headRefOid"]):
        return "waiting for the review bot"
    # Freshly recheck trust, head/base identity, queue/removal state and reviews.
    current_rest = github.get("/pulls/%d" % n)
    current = github.detail(n)
    if (current_rest.get("number") != n or current_rest.get("draft") is not False
            or current_rest.get("author_association") != listed.get("author_association")
            or any((current_rest.get("user") or {}).get(k) != listed["user"].get(k)
                   for k in ("id", "login", "type"))
            or trust_block(current_rest, github)
            or current_rest.get("head", {}).get("sha") != pr["headRefOid"]):
        return "trust or head changed"
    reason = block_reason(current)
    if reason:
        return reason
    if main_tip(current) != main_tip(pr) or any(
            current[k] != pr[k] for k in ("id", "headRefOid", "baseRefOid", "headRefName", "changedFiles")):
        return "identity changed during evaluation"
    if last_removal(current) != last_removal(pr):
        return "queue history changed"
    # The same immutable base SHA still proves dependency ancestry. The
    # enqueue head precondition also binds its commit-message declaration.
    try:
        if declared_dependencies(current) != dependencies:
            return "dependency declaration changed during evaluation"
    except ApiError as exc:
        return str(exc)
    if not apply:
        return "eligible (dry run)"
    # GitHub enforces current branch protection again. No merge or bypass API.
    data = github.graphql(ENQUEUE, {"id": pr["id"], "head": pr["headRefOid"]})
    entry = data["enqueuePullRequest"]["mergeQueueEntry"]
    if not entry or not entry.get("id"):
        raise ApiError("enqueue not confirmed")
    return "enqueued"


def main():
    if os.environ.get("GITHUB_REPOSITORY") != REPO or os.environ.get("GITHUB_REF") != "refs/heads/main":
        print("Refusing to run outside trusted repository/main")
        return 1
    github = None
    try:
        github = GitHub(os.environ.get("GH_TOKEN"))
        apply = os.environ.get("AUTOQUEUE_APPLY") == "true"
        prs = github.pages("/pulls", state="open", base=BASE, sort="created", direction="asc")
        print("Repository read access confirmed; mode: " + ("apply" if apply else "dry run"))
        failed = False
        for pr in prs:
            number = pr.get("number")
            if not isinstance(number, int) or number <= 0:
                raise ApiError("invalid PR identifier")
            try:
                result = reconcile_one(github, pr, apply)
            except QuotaError:
                raise
            except (ApiError, KeyError, TypeError, ValueError):
                result = "API/evidence error; no further action for this PR"
                failed = True
            print("PR #%d: %s" % (number, result))
            if github.quota_stop:
                raise QuotaError(github.quota_stop)
        return int(failed)
    except ApiError as exc:
        print("Queue reconciliation failed: " + str(exc))
        return 1
    finally:
        if github is not None:
            counts = github.api_attempts
            print(f"API attempts: REST={counts['REST']}, GraphQL={counts['GraphQL']}")


if __name__ == "__main__":
    sys.exit(main())
