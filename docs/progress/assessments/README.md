# Append-only specialist assessments

One new JSON file per meaningful task update: YYYY-MM-DD-TASK_ID-slug.json. Keep updates local to the assigned task; parallel PRs must not rewrite a shared progress file just to report unchanged acceptance. Example format (illustrative, not evidence):

```json
{
  "date": "2026-12-08",
  "task": "H02.1",
  "source_commit": "cfc963bb3b1bc68e4e40c0725fe115e7d456e3a3",
  "status": "in_progress",
  "summary": "Example only: record the actual scoped changes, tests, limits and next action.",
  "evidence": ["https://github.com/BaryonOS/Autoference/blob/cfc963bb3b1bc68e4e40c0725fe115e7d456e3a3/native/core/src/hardware.rs"]
}
```

Allowed status: open, in_progress, done. Done is a proposal requiring merged source and evidence, not an automatic award. Use commit-pinned source URLs, actual PRs/runs or existing repo-relative evidence paths. Never store private paths, secrets, identifying data or conversation transcripts. A task owner may propose a separate serialized reconciliation PR for their own tasks, or a maintainer-designated owner may reconcile a batch. Keep ordinary implementation PRs append-only; do not start a competing shared-register update. Formal acceptance requires the full evidence and review specified in the workflow, not merely merge or a status proposal. See [delivery workflow](../../roadmap/WORKFLOW.md).
