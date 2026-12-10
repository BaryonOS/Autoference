#!/usr/bin/env python3
"""Verify a hosted installation and allow one narrowly scoped CI rerun."""
import json
import os
import re
import sys
import urllib.error
import urllib.request
from pathlib import Path

from auto_queue import ApiError, NoRedirect, REQUIRED, REPO, SHA

INSTALLATION = "191258584"
WORKFLOW_REF = REPO + "/.github/workflows/github-app-operations.yml@refs/heads/main"
SCOPE_PATH = "/installation/repositories?per_page=2"
MAIN_PATH = "/repos/" + REPO + "/git/ref/heads/main"
RUN_PREFIX = "/repos/" + REPO + "/actions/runs/"
ALLOWED_WORKFLOWS = {".github/workflows/" + path for path in REQUIRED}


def authorized(env):
    return all(env.get(key) == value for key, value in {
        "GITHUB_ACTIONS": "true", "GITHUB_REPOSITORY": REPO, "GITHUB_REF": "refs/heads/main",
        "GITHUB_REF_PROTECTED": "true", "GITHUB_EVENT_NAME": "workflow_dispatch",
        "GITHUB_WORKFLOW_REF": WORKFLOW_REF, "GITHUB_ACTOR": "simonvanieperen",
        "GITHUB_ACTOR_ID": "205651656", "OP_TRIGGERING_ACTOR": "simonvanieperen",
        "GITHUB_RUN_ATTEMPT": "1",
    }.items())


class Installation:
    def __init__(self, env, role):
        self.token = env.get(role + "_TOKEN", "")
        if (env.get(role + "_APP_SLUG") != "autoference-monitor"
                or env.get(role + "_INSTALLATION_ID") != INSTALLATION
                or not re.fullmatch(r"ghs_[A-Za-z0-9._-]+", self.token)):
            raise ApiError("expected Autoference App installation credential")
        self.role = role
        self.opener = urllib.request.build_opener(NoRedirect())

    def request(self, path, *, mutation=False):
        if mutation:
            allowed = self.role == "WRITE" and re.fullmatch(RUN_PREFIX + r"[1-9][0-9]{0,18}/rerun-failed-jobs", path)
        else:
            allowed = path == SCOPE_PATH or self.role == "READ" and (
                path == MAIN_PATH or re.fullmatch(RUN_PREFIX + r"[1-9][0-9]{0,18}", path))
        if not allowed:
            raise ApiError("request outside the role allowlist")
        req = urllib.request.Request(
            "https://api.github.com" + path,
            data=b'{"enable_debug_logging":false}' if mutation else None,
            headers={"Authorization": "Bearer " + self.token,
                     "Content-Type": "application/json", "Accept": "application/vnd.github+json",
                     "X-GitHub-Api-Version": "2022-11-28",
                     "User-Agent": "autoference-ci-operations"},
        )
        try:
            with self.opener.open(req, timeout=15) as result:
                if mutation:
                    if result.status != 201:
                        raise ApiError("rerun outcome unknown; inspect the run before taking further action")
                    return None
                if result.headers.get("x-ratelimit-remaining") == "0" or result.headers.get("retry-after"):
                    raise ApiError("installation budget unavailable")
                body = result.read(1024 * 1024 + 1)
            if len(body) > 1024 * 1024:
                raise ApiError("oversized API response")
            return json.loads(body)
        except urllib.error.HTTPError as error:
            error.close()
            if mutation and error.code >= 500:
                raise ApiError("rerun outcome unknown; inspect the run before taking further action") from None
            raise ApiError(f"GitHub operation refused (HTTP {error.code})") from None
        except (OSError, ValueError):
            if mutation:
                raise ApiError("rerun outcome unknown; inspect the run before taking further action") from None
            raise ApiError("API unavailable or malformed response") from None


def verify_scope(api):
    scope = api.request(SCOPE_PATH)
    if scope["total_count"] != 1 or [repo["full_name"] for repo in scope["repositories"]] != [REPO]:
        raise ApiError("unexpected installation token repository scope")


def verify_target(read, run_id, sha):
    run = read.request(RUN_PREFIX + run_id)
    if (str(run["id"]) != run_id or run["head_sha"] != sha
            or run["status"] != "completed" or run["conclusion"] != "failure"
            or run["run_attempt"] != 1 or run["event"] != "push" or run["head_branch"] != "main"
            or run["path"] not in ALLOWED_WORKFLOWS
            or run["repository"]["full_name"] != REPO or run["head_repository"]["full_name"] != REPO):
        raise ApiError("target is outside the one-time trusted-main failure policy")
    current = read.request(MAIN_PATH)
    if current["ref"] != "refs/heads/main" or current["object"]["sha"] != sha:
        raise ApiError("main no longer matches the requested head")


def operate(stage, env, client=Installation):
    if not authorized(env):
        raise ApiError("unapproved workflow invocation")
    operation = env.get("OPERATION")
    if operation not in {"verify-installation", "inspect", "rerun-failed"} or stage not in {"preflight", "execute"}:
        raise ApiError("unknown CI operation")
    if stage == "execute" and operation != "rerun-failed":
        raise ApiError("write phase refused for read-only mode")
    run_id, sha = env.get("OP_RUN_ID", ""), env.get("OP_SHA", "")
    if operation == "verify-installation":
        if run_id or sha:
            raise ApiError("installation verification takes no run ID or commit")
    elif not re.fullmatch(r"[1-9][0-9]{0,18}", run_id) or not SHA.fullmatch(sha) or sha != env.get("GITHUB_SHA"):
        raise ApiError("run ID and exact protected dispatch SHA required")

    read = client(env, "READ")
    verify_scope(read)
    if operation == "verify-installation":
        print("Read installation verified for BaryonOS/Autoference")
        return
    if stage == "preflight":
        verify_target(read, run_id, sha)
        if operation == "rerun-failed":
            with Path(env["GITHUB_OUTPUT"]).open("a", encoding="utf-8") as output:
                output.write("eligible=true\n")
        print(f"Eligible failed main run {run_id} at {sha}")
        return
    if not env.get("WRITE_TOKEN") or env.get("WRITE_TOKEN") == env.get("READ_TOKEN"):
        raise ApiError("distinct write credential required")
    write = client(env, "WRITE")
    verify_scope(write)
    # Revalidate after minting and immediately before the only permitted POST.
    verify_target(read, run_id, sha)
    write.request(RUN_PREFIX + run_id + "/rerun-failed-jobs", mutation=True)
    print(f"GitHub accepted failed-job rerun for main run {run_id} at {sha}")


def main():
    try:
        if len(sys.argv) != 2:
            raise ApiError("exactly one execution phase required")
        operate(sys.argv[1], os.environ)
    except ApiError as error:
        print(f"CI operation stopped: {error}")
        return 1
    except (KeyError, TypeError, ValueError, OSError):
        print("CI operation stopped: invalid or unavailable evidence")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
