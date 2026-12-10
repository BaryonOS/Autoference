# GitHub monitoring and rate budgets

## Ownership and handover

The Autoference main session assigns one active coordinator in track F. Specialists supply their PR number, expected head and what evidence they need. The coordinator keeps one shared snapshot with the observation time (UTC), PR head, review and hold state, required CI, queue state and observed merge or group SHA. Share the snapshot location in the existing F handover. Use it for routine reads across tracks. PR owners still fix failures, resolve reviews and perform their own authorized queue mutations. A one-time preflight for a mutation may refresh missing or stale fields through the coordinator.

On a shared Linux host, the coordinator holds the same advisory lock across worktrees. Run the coordinator shell with:

```sh
lockdir="${XDG_STATE_HOME:-$HOME/.local/state}/autoference"
mkdir -p -m 700 "$lockdir"
flock -n "$lockdir/github-monitor.lock" "${SHELL:-/bin/sh}"
```

A failed acquisition means another local coordinator is active. Across hosts, the explicit F assignment is authoritative. Record the holder, active PRs, last snapshot, outstanding listener state, cached response keys, rate budget and earliest next request. On transfer, stop the old listeners, release the lock and hand over any cooldown before starting a new observer. Git fetch, local builds, tests and fixture work can continue during a cooldown.

## Event and fallback procedure

Stop duplicate `gh run view`, `gh pr view`, `gh pr checks` and watch loops. Start one combined subscription per actively monitored PR when supported:

```sh
gh event listen --resource "https://github.com/BaryonOS/Autoference/pull/$pr" \
  --follow --timeout 30m \
  --event com.github.pull_request.check_suite.status.changed.v1,com.github.pull_request.review.submitted.v1,com.github.pull_request.state.changed.v1,com.github.pull_request.head.changed.v1,com.github.pull_request.merge_conflict.v1
```

Read one baseline once attached because earlier events are not replayed. Deduplicate event IDs and coalesce bursts across PRs before querying. Use event conclusions for notification and one bounded follow-up for missing evidence or a state that permits action. Confirm all applicable checks against the expected head before admission. Confirm actual queue and merge group state separately. After reconnect, take one reconciliation snapshot. Reattach only while active work requires it. Use the existing protected queue automation within its established scope.

If the event capability or a required signal is unavailable, query serially on one coordinator schedule. Use 60 seconds near expected completion with a healthy budget, 120 seconds during normal runs, and 180 seconds for long runs, quiet queues or scarce quota. Rate-limit cooldowns override these intervals. Avoid `gh run watch` as a default because its three-second interval can issue 1,200 refreshes per hour per run. Prefer one bounded GraphQL query for the active PR set with their heads, review and check rollups. Fetch additional workflow or job detail only as needed and account for pagination. Cache stable metadata using `gh api --cache` and cache observations by repository, PR, head and, where applicable, workflow attempt. Invalidate affected fields after new evidence or a relevant mutation.

For stable authenticated REST GETs, keep the body and ETag partitioned by credential identity, endpoint, query and representation. Use `gh api --include -H "If-None-Match: $etag" "$endpoint"` and reuse the stored body on HTTP 304. GitHub CLI 2.106.1 returns exit 1 for 304, so distinguish it from errors by the HTTP status. A qualifying 304 saves primary REST budget but still represents a request. Avoid stale cached state for admission. Track REST requests, GraphQL requests and GraphQL point cost separately.

## Cooldown and accounting

Record `x-ratelimit-resource`, `x-ratelimit-remaining`, `x-ratelimit-reset` and `Retry-After` from available headers. Zero remaining stops requests against that principal and resource through the reset time. On 403 or 429 with rate-limit evidence, honor the later applicable reset or Retry-After deadline. For secondary throttling with neither deadline, wait at least 60 seconds, then back off exponentially on recurrence and stop after three failed retries. An unexplained 403 requires diagnosis. A paused observer must not switch credentials or APIs to continue the same throttled workload. Avoid periodic `/rate_limit` probes. It is exempt from the primary REST limit but can count toward secondary limits.

Take request counts from natural monitoring traffic and include listener setup/reconnect, follow-up reads, pagination and HTTP 304. Compare matched active PR-hours and record event counts and per-resource quota headers. A shared account's before/after budget is a combined signal across its callers. It cannot attribute traffic to Autoference by itself. Keep local sanitized evidence and exclude credentials, headers containing secrets and raw private payloads from shared checkpoints.

### Baseline measurement

A local HTTP fixture using GitHub CLI 2.106.1 measured a cold `gh pr checks --watch --interval 20`: one PR lookup, two feature probes and four check queries. The three refresh gaps were 20.01, 20.02 and 20.02 seconds. The check queries used GraphQL. That is about 180 refresh requests per active PR-hour before startup and pagination. A coordinator using one query per 60–180 seconds would use 20–60 refreshes per hour, a reduction of 120–160 for one equivalent active watch. With 45-second polling, the comparable reduction is 20–60. Bundling multiple PRs reduces the request count further. Event delivery performance depends on actual CI and review activity. Use the sampling procedure above for live request counts and quota attribution.

## Hosted Monitor installation

Use [GitHub monitoring snapshot](../../.github/workflows/github-monitor.yml) as the normal API identity. Its standard GitHub-hosted job uses the main-only `github-app-automation` environment and the Monitor client ID and encrypted key stored there. The pinned token action issues one short-lived token scoped to Autoference. The job reuses it for its bounded reads and the action revokes it on completion. Every new job obtains a fresh token. The three-minute job fits inside GitHub's one-hour lifetime, so an expired or revoked token ends the job. No cross-job token persistence or local signing is part of the credential path. Do not copy the key to a runner, agent, local broker or repository. A file owned by the shared OS user provides no isolation from other processes of that user.

On main, run the workflow with **Run workflow** to verify the App, token scope and separate REST and GraphQL budgets. Share the run summary with specialists and reuse it while its heads and observation time remain relevant. The job verifies the expected App and installation, exactly one repository in the minted token, and Actions read access. It reads a capped page of open PRs and their check rollups in one GraphQL request. Results omit PR titles, authors, labels other than the hold flag, raw payloads and credentials. A truncated page or rollup cannot establish admission readiness. The personal token is not a fallback. The coordinator can use the Actions UI and Git transport for dispatch and readback without starting a local API watcher.

After the first successful live verification, the maintainer may enable `MONITOR_ON_CI=true` for automatic snapshots from completed same-repository PR workflows. The workflow has a single concurrency group. It has no scheduled poll or checkout of event-supplied code. An API error or depleted budget ends the run; if GitHub reports a limit, leave automatic dispatch off until cooldown and any repeated secondary-limit issue have been resolved. Use the existing cached summary during cooldown. For any necessary fresh operational read, batch it through the coordinator using the intervals above. Conditional REST reads apply when the same representation is requested again. A hosted snapshot reads each endpoint once and has no ETag cache to refill.

The installed Monitor is read-only. Actions runs and logs, PR details, reviews and checks are suitable observations. The snapshot token uses Contents read for the commit check rollup and omits the App's Issues and Repository Projects permissions. GitHub-side CI and merge events are the normal hosted notification path; the GitHub CLI event stream was only verified with the previous user credential. Queue evidence and mutations retain the existing `auto-queue` environment and the separate write token. Branch updates, PR publication or comments, workflow reruns and repository administration require their existing authorized identities. Do not increase Monitor permissions to handle those operations. The existing queue App stays the only automated queue writer.

## Exception-driven workflow

Monitor refreshes after completed same-repository PR or protected merge-group CI and trusted pushes to main when the existing event toggle is enabled. A single job concurrency group coalesces pending eligible work. Every row is bound to the current PR head. Routine rows distinguish draft, hold, CI pending, protected queue processing and queue gate evaluation. Exceptions distinguish external review, conflicts, review action, CI failure, cancellation, execution failure and incomplete evidence. The summary records route counts and a compact head-bound exception list. It sends no comments, assignments or reviews and performs no mutations. Check limits or truncated review evidence cannot produce a positive queue assessment. AutoQueue still applies all of its own named checks, exact-head and permission rules.

The F coordinator shares the hosted Actions summary link and any exception that cannot be handled by the existing queue policy. A PR owner investigates an exception or resumes eligible work. A routine wait does not require separate AI inspection or a new watcher. The workflow never calls an AI service.

### Measuring the operating change

Run `python3 tools/measure_github_operations.py BASELINE.json FOLLOWUP.json` on non-overlapping observed windows with the same cohort and counting method. Use active PR-hours for exposure. Count interventions that would otherwise be repeated operational reads, status interpretation or routine synchronization. Keep code, substantive reviews and real incident diagnosis out of that numerator. Retain the actual token counter from the source that performed the task when available. Record REST requests separately from GraphQL requests and points, and include the separately identified token issuance overhead when measuring end to end. Record hosted CI minutes, verified billable cost when available, and elapsed ready-to-merge samples. Treat missing access or observations as unavailable. Report whether the observed intervention rate fell by at least 90%, without treating a fixture or a single snapshot as cohort evidence.

Sources: [GitHub CLI event listener](https://cli.github.com/manual/gh_event_listen), [GitHub CLI run watch](https://cli.github.com/manual/gh_run_watch), [GitHub REST limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api), [GitHub REST best practices](https://docs.github.com/en/rest/using-the-rest-api/best-practices-for-using-the-rest-api), [GitHub App rate limits](https://docs.github.com/en/apps/creating-github-apps/registering-a-github-app/rate-limits-for-github-apps).
