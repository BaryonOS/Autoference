#!/usr/bin/env python3
"""Read one bounded snapshot on a trusted Actions runner."""
from collections import Counter
import json
import os
import re
import sys
import urllib.error
import urllib.request
from pathlib import Path

from auto_queue import ApiError, GitHub, REPO

INSTALLATION = "191258584"
LIMIT = 20
QUERY = """
query Snapshot($limit: Int!) {
  rateLimit { limit cost remaining resetAt }
  repository(owner: "BaryonOS", name: "Autoference") {
    pullRequests(first: $limit, states: OPEN, baseRefName: "main",
                 orderBy: {field: UPDATED_AT, direction: DESC}) {
      pageInfo { hasNextPage }
      nodes {
        number headRefOid isDraft mergeStateStatus reviewDecision
        isInMergeQueue isCrossRepository mergeable
        reviewThreads(first: 20) { pageInfo { hasNextPage } nodes { isResolved } }
        labels(first: 20) { pageInfo { hasNextPage } nodes { name } }
        commits(last: 1) {
          nodes { commit { oid statusCheckRollup {
            state
            contexts(first: 40) {
              pageInfo { hasNextPage }
              nodes { ... on CheckRun { conclusion } ... on StatusContext { state } }
            }
          } } }
        }
      }
    }
  }
}
"""


class Monitor(GitHub):
    """Fixed destinations only. Each run has a three-request ceiling."""

    def __init__(self, token):
        if not token or not token.startswith("ghs_"):
            raise ApiError("installation credential required")
        super().__init__(token)
        self.requests = 0

    def request(self, path, body=None):
        if path not in ("/installation/repositories?per_page=2",
                        "/repos/BaryonOS/Autoference/actions/runs?per_page=1",
                        "/graphql") or self.requests >= 3:
            raise ApiError("monitor request outside bounded scope")
        self.requests += 1
        req = urllib.request.Request(
            "https://api.github.com" + path,
            data=None if body is None else json.dumps(body).encode(),
            headers={"Authorization": "Bearer " + self.token,
                     "Accept": "application/vnd.github+json",
                     "X-GitHub-Api-Version": "2022-11-28",
                     "Content-Type": "application/json",
                     "User-Agent": "autoference-monitor"})
        try:
            with self.opener.open(req, timeout=15) as response:
                self.budget = budget(response.headers)
                raw = response.read(2 * 1024 * 1024 + 1)
            if len(raw) > 2 * 1024 * 1024:
                raise ApiError("monitor response exceeded size limit")
            return json.loads(raw)
        except urllib.error.HTTPError as error:
            info = budget(error.headers)
            error.close()
            print(f"Monitor response HTTP {error.code}, budget {info}")
            raise ApiError("monitor request refused; stop this run") from None
        except (OSError, ValueError):
            raise ApiError("monitor request failed; stop this run") from None


def budget(headers):
    result = {}
    for key in ("limit", "remaining", "reset", "used"):
        value = headers.get("x-ratelimit-" + key, "")
        if re.fullmatch(r"[0-9]{1,14}", value):
            result[key] = int(value)
    resource = headers.get("x-ratelimit-resource", "")
    if resource in ("core", "graphql"):
        result["resource"] = resource
    retry = headers.get("retry-after", "")
    if re.fullmatch(r"[0-9]{1,10}", retry):
        result["retry_after_seconds"] = int(retry)
    elif retry:
        result["retry_after_present"] = True
    return result


def route(row, rollup, hold):
    """Classify an observation. Neither this row nor its rollup authorizes admission."""
    if row["isDraft"]:
        return "draft"
    if hold == "yes":
        return "held"
    if hold == "unknown":
        return "incomplete evidence"
    if row["isCrossRepository"]:
        return "external review"
    if row["isInMergeQueue"]:
        return "queue processing"
    if row["mergeable"] == "CONFLICTING":
        return "resolve conflict"
    threads = row["reviewThreads"]
    if (row["reviewDecision"] in ("CHANGES_REQUESTED", "REVIEW_REQUIRED")
            or any(t["isResolved"] is False for t in threads["nodes"])):
        return "review action"
    contexts = rollup.get("contexts", {})
    if (threads["pageInfo"]["hasNextPage"]
            or contexts.get("pageInfo", {}).get("hasNextPage") is not False):
        return "incomplete evidence"
    if rollup.get("state") in ("ERROR", "FAILURE"):
        conclusions = {node.get("conclusion", node.get("state"))
                       for node in contexts["nodes"]}
        if conclusions & {"STARTUP_FAILURE", "TIMED_OUT", "STALE"}:
            return "CI execution exception"
        if conclusions & {"FAILURE", "ERROR", "ACTION_REQUIRED"}:
            return "CI failure"
        if "CANCELLED" in conclusions:
            return "CI cancellation"
        return "CI evidence exception"
    if rollup.get("state") in ("PENDING", "EXPECTED"):
        return "CI pending"
    if row["mergeable"] == "MERGEABLE" and rollup.get("state") == "SUCCESS":
        return "queue gate evaluation"
    return "incomplete evidence"


def snapshot(api):
    scope = api.request("/installation/repositories?per_page=2")
    if scope["total_count"] != 1 or [x["full_name"] for x in scope["repositories"]] != [REPO]:
        raise ApiError("unexpected installation token repository scope")
    rest_scope = api.budget
    if rest_scope.get("remaining", 0) <= 1 or ("retry_after_seconds" in rest_scope or rest_scope.get("retry_after_present")):
        raise ApiError("REST budget unavailable; stop this run")
    runs = api.request("/repos/BaryonOS/Autoference/actions/runs?per_page=1")
    if not isinstance(runs["workflow_runs"], list):
        raise ApiError("Actions read verification failed")
    rest = api.budget
    if rest.get("remaining", 0) < 1 or ("retry_after_seconds" in rest or rest.get("retry_after_present")):
        raise ApiError("REST budget unavailable; stop this run")
    data = api.graphql(QUERY, {"limit": LIMIT})
    graph = data["rateLimit"]
    pulls = data["repository"]["pullRequests"]
    lines = ["## Autoference Monitor", "",
             f"Install token scope: {REPO}. Actions read: verified.",
             "Executor: deterministic Python. AI inference calls in this job: 0.",
             f"Requests: {api.requests} (2 REST, 1 GraphQL).",
             f"REST: {rest['remaining']}/{rest.get('limit', 'unknown')} remaining. "
             f"Reset epoch: {rest.get('reset', 'unknown')}.",
             f"GraphQL: {int(graph['remaining'])}/{int(graph['limit'])} remaining. Query cost: {int(graph['cost'])}.",
             "", "| PR | Head | Draft | Merge state | Review | Hold | Checks | Route |",
             "| --- | --- | --- | --- | --- | --- | --- | --- |"]
    routes = Counter()
    exceptions = []
    for row in pulls["nodes"]:
        head = row["headRefOid"]
        if not re.fullmatch(r"[0-9a-f]{40}", head):
            raise ApiError("invalid PR head")
        labels = row["labels"]
        hold = any(x["name"] == "autoqueue:hold" for x in labels["nodes"])
        hold_state = "yes" if hold else "unknown" if labels["pageInfo"]["hasNextPage"] else "no"
        commits = row["commits"]["nodes"]
        commit = commits[0]["commit"] if commits else {}
        rollup = (commit.get("statusCheckRollup") or {}) if commit.get("oid") == head else {}
        action = route(row, rollup, hold_state)
        routes[action] += 1
        if action in ("external review", "resolve conflict", "review action", "CI execution exception",
                      "CI failure", "CI cancellation", "CI evidence exception", "incomplete evidence"):
            exceptions.append(f"- #{int(row['number'])} at `{head}`: {action}.")
        cells = [f"#{int(row['number'])}", head, "yes" if row["isDraft"] else "no",
                 enum(row["mergeStateStatus"]), enum(row["reviewDecision"]),
                 hold_state, enum(rollup.get("state")), action]
        lines.append("| " + " | ".join(cells) + " |")
    lines += ["", "Routes: " + (", ".join(f"{key}={routes[key]}" for key in sorted(routes)) or "none") + "."]
    lines += ["", "### Exceptions", ""]
    lines.extend(exceptions or ["No exception in this snapshot."])
    if pulls["pageInfo"]["hasNextPage"]:
        lines += ["", f"Snapshot limited to the {LIMIT} most recently updated open PRs."]
    return "\n".join(lines) + "\n"


def enum(value):
    return value if isinstance(value, str) and re.fullmatch(r"[A-Z_]{1,30}", value) else "unknown"


def event_observation(env):
    event = env.get("MONITOR_CI_EVENT", "")
    conclusion = env.get("MONITOR_CI_CONCLUSION", "")
    run = env.get("MONITOR_CI_RUN", "")
    head = env.get("MONITOR_CI_HEAD", "")
    if (event not in ("pull_request", "merge_group")
            or conclusion not in ("success", "failure", "cancelled", "timed_out", "action_required",
                                  "skipped", "neutral", "stale", "startup_failure")
            or not re.fullmatch(r"[1-9][0-9]{0,18}", run)
            or not re.fullmatch(r"[0-9a-f]{40}", head)):
        return ""
    return (f"\nCI event: {event} {conclusion} on `{head}`. "
            f"[Workflow run](https://github.com/{REPO}/actions/runs/{run}).\n")


def main():
    if (os.environ.get("GITHUB_ACTIONS") != "true"
            or os.environ.get("GITHUB_REPOSITORY") != REPO
            or os.environ.get("GITHUB_REF") != "refs/heads/main"
            or os.environ.get("MONITOR_APP_SLUG") != "autoference-monitor"
            or os.environ.get("MONITOR_INSTALLATION_ID") != INSTALLATION):
        print("Monitor refused an unverified runner or installation")
        return 1
    try:
        report = snapshot(Monitor(os.environ.get("GH_TOKEN")))
        with Path(os.environ["GITHUB_STEP_SUMMARY"]).open("a", encoding="utf-8") as output:
            output.write(report + event_observation(os.environ))
    except (ApiError, KeyError, TypeError, ValueError, OSError):
        print("Monitor snapshot failed. No credential fallback or retry.")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
