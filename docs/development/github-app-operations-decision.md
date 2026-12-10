# F04.3 GitHub App operations decision

On 2026-12-10 the maintainer approved expanding the **Autoference Monitor** installation's repository permissions for **Actions, Issues and Pull requests** from read to read and write. The approved scope is `BaryonOS/Autoference`. Existing read permissions retain their scope. The decision grants no Project v2 write access or additional permission categories.

## Operational boundary

- Routine snapshots use a repository-scoped read-only installation token. Each allowed write operation uses a separate short-lived token scoped to Autoference with write access only for the permission category that operation requires. The trusted workflow validates the initiating actor, role, requested operation and target before issuing a write token.
- A reviewed allowlist binds each operation to its authorized role, fixed API method, endpoint and accepted target state. App permissions establish API capability. The workflow's allowlist establishes which requests may exercise that capability. Unknown actors, operations and targets fail closed. No general-purpose mutation route is authorized.
- Preserve logs, artifacts and evidence. The operational path must refuse deletion, cancellation without specific authorization, impersonated independent review and changes to merge holds. Preserve branch rules, review requirements, CI gates and merge queue conditions. The [existing AutoQueue path](automatic-merge-queue.md) retains its separate identity and scope.
- Routine operations inside this mandate require no additional manual approval step. Keep credential issuance in the protected main-only environment. Prevent tokens, keys and raw credential responses from reaching source, logs, artifacts or agents. An unavailable or throttled App credential does not fall back to a personal token. Continue the [coordinated monitoring practice](github-monitoring.md).

## Verification before operational writes

CI verifies the active installation, effective permission set and repository scope after GitHub applies the changes. Exercise separation between the routine read token and operation-specific write tokens. Test rejection of unauthorized actors, operations and targets, including protected work and evidence. Record the observed results separately from this decision. The maintainer's authorization does not establish that the GitHub permission changes took effect or that any workflow passed verification.

## Initial CI operation

The [operations workflow](../../.github/workflows/github-app-operations.yml) accepts owner dispatch on protected `main`. Its default mode verifies the installation using a read token. For the only write allowlist entry, a distinct Actions write token can request a rerun of failed jobs for an allowlisted verification workflow's first failed push attempt at the current main SHA. The operator supplies the exact run ID and commit. The workflow rechecks the target with the read token just before its single POST. GitHub does not provide an atomic head and attempt precondition for this endpoint, so an external actor can still race the final check. The broker does not retry the mutation.

The owner-approved installation reports Actions, Issues and Pull Requests write access. The workflow mints no Issues or Pull Requests write token. The control-plane inventory also reported Repository Projects read access. Neither operational nor snapshot tokens request it. Scope and quotas of the actual read token are checked in the hosted verification mode.
