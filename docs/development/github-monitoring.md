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

## Installation authentication option

The existing queue workflow already mints a repository-scoped GitHub App installation token. Its write permissions serve queue admission. For monitoring, evaluate a separate private GitHub App installed under **Only select repositories** for **Autoference**, with repository Metadata, Pull requests, Actions and Checks read access. Add Contents read only if a verified monitoring endpoint needs it. Disable webhooks and leave callback URLs unset. Use one-hour installation access tokens with explicit repository and permission restrictions, and never distribute the private key to specialist sessions. Confirm GitHub CLI event support for that credential before adopting it; use the bounded fallback if unavailable. Keep the existing queue App and production scopes separate. Before adoption, verify the token lists exactly Autoference, can read the required PR, run and check evidence, and reports a separate rate budget. Validate selected repository scope and read-only permissions from installation metadata. App installation tokens have an independent primary budget. PATs and App user access tokens for the same person share that person's budget. Registration and installation require a maintainer decision; there is no new service, billable runner, public endpoint or tunnel in this design.

Sources: [GitHub CLI event listener](https://cli.github.com/manual/gh_event_listen), [GitHub CLI run watch](https://cli.github.com/manual/gh_run_watch), [GitHub REST limits](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api), [GitHub REST best practices](https://docs.github.com/en/rest/using-the-rest-api/best-practices-for-using-the-rest-api), [GitHub App rate limits](https://docs.github.com/en/apps/creating-github-apps/registering-a-github-app/rate-limits-for-github-apps).
