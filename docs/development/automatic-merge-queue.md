# Automatic merge-queue admission

The controller is deliberately separate from application development and GitHub's protected merge queue. It runs only trusted main code, reconciles current PR metadata after PR CI completes, on main pushes and on a five-minute schedule, and can be dispatched in read-only mode. GitHub Actions concurrency permits one running reconciler; intermediate events may coalesce. Scheduled runs can be delayed by GitHub.

## One-time setup (repository administrator)

1. Create a dedicated, private GitHub App owned by the organization; disable webhooks if unused. Install it **only on Autoference**. Repository permissions: Contents read/write, Pull requests read/write, Actions read-only; Metadata read-only is implicit. Do not grant administration or bypass permissions and do not add it to any ruleset bypass list.
2. Create the Actions environment `auto-queue`, restrict deployments to the protected `main` branch, and do not require reviewers for this automation. Store its generated private key as environment secret `AUTOQUEUE_APP_PRIVATE_KEY`. Store the app Client ID as repository Actions variable `AUTOQUEUE_APP_CLIENT_ID`. Never commit the key or send it in chat.
3. Merge this initial controller PR through the existing protected queue. Dispatch **Automatic merge queue** with dry_run=true to inspect live eligibility without mutation (it uses the read-only workflow token). Set repository Actions variable `AUTOQUEUE_ENABLED` to `true` after confirming the read-only result and app installation. Subsequent triggers will mint short-lived repository-scoped installation tokens. No further per-PR approval is intended for ordinary eligible changes.
4. Verify one actual enqueue and the corresponding `merge_group` CI runs before declaring end-to-end automation operational. To suspend new automatic admissions set `AUTOQUEUE_ENABLED` to `false`; this does not remove existing queue entries.

A dedicated App token is used because GitHub's standard workflow token does not generally trigger subsequent workflow runs. The controller does not use a personal access token or execute any triggering PR code/artifact. Secrets are only accessed in the protected-main environment. The App has no branch-protection bypass.

## Admission rules

Only same-repository ready PRs by owners, members, collaborators, and the identified same-repository Dependabot bot are considered. External contributions require separate maintainer review and admission. No draft conversion, approvals, thread resolution, branch update, direct merge or force-push is performed. A maintainer can apply `autoqueue:hold` to stop automatic admission.

For the exact current head, all three always-on PR workflows and their named jobs must succeed. In addition, the controller mirrors existing path filters and requires the packaging, collective staging/learning and Orbitaal workflows when applicable, including rename sources. This is a conservative extra pre-enqueue gate; existing branch-required merge-group checks still validate the combined integration. The extra PR workflows are not newly declared required merge-group checks. Maintain the controller's workflow names, job names and path filters when changing those workflows. Unknown, incomplete or stale evidence blocks admission. Only a verified head is sent with GraphQL enqueuePullRequest.expectedHeadOid. GitHub independently enforces ruleset checks, code scanning, review requirements and merge-group checks; no bypass or jump is requested.

A removed entry does not automatically retry with pre-removal green evidence: a new qualifying PR verification cycle created after removal is required, and a removal whose before-commit equals the head requires a new head. This avoids repeated expensive merge-group failures on unchanged evidence. The controller does not resolve genuine conflicts or CI failures, and it does not invent an ETA. GitHub provides queue position and optional time estimates.

## Verification

Run the offline unit tests: `python3 -m unittest discover -s tests -p test_auto_queue.py -v`. The existing repository test harness discovers these tests. They exercise eligibility, path filters, latest current-head runs, missing/skipped jobs, removal history, exact-head enqueue payload, dry-run and race prevention. No live mutation or credential provisioning is claimed by this implementation.

References: [GitHub merge queue](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-a-merge-queue), [workflow triggering](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/trigger-a-workflow), [GraphQL pull requests](https://docs.github.com/en/graphql/reference/pulls), [create-github-app-token](https://github.com/actions/create-github-app-token).
