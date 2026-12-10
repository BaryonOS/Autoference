# Autoference wiki maintenance

The [repository instructions](../../AGENTS.md) govern work and ownership. The [wiki index](index.md) links to the existing roadmap, architecture decisions, and evidence. Keep those documents authoritative and link to them from the wiki.

## Grow the wiki

`docs-mode: grow`

When a task yields a tested procedure or a durable lesson, update the closest page or add a short page in its category. Use `operations/` for procedures, `reference/` for lookups, and `concepts/`, `architecture/`, `subsystems/`, `decisions/`, or `history/` as the wiki grows. Add new pages to the index and append a short entry to the log. Project instructions and existing ownership determine which changes belong in a task.

Write public prose in English. Use Markdown links for navigation on GitHub and add `<!-- [[page-name]] -->` to each page entry in the index so the wiki linter can track it. Use a unique filename stem across wiki categories. Add verified source paths and label each durable pitfall with a `> ⚠️` paragraph.

```yaml
---
title: Page title
type: operation
created: YYYY-MM-DD
updated: YYYY-MM-DD
sources:
  - code: path/from/repository/root.py
verified_at: <short-source-sha>
---
```

Set `verified_at` to the source commit actually inspected. The bundled linter checks source changes in the Git ancestry range from that commit to `HEAD`, including changes introduced through merges. Update `updated` when the body changes. A source change calls for checking the diff and the relevant claims before advancing either field. The linter can report uncertain freshness when source moved and only the stamp changed. If code and documentation share a commit, check the page against the integrated source before its next verification stamp.

## Verify and maintain

- Use `/docs-sync` for affected page updates, `/docs-status` to check scope, `/docs-query` for a wiki lookup, and `/docs-lint` for wiki integrity.
- From the repository root, run `python3 .claude/scripts/docs-lint.py --root . --docs-dir docs/wiki`. Run `python3 tools/verify_repository.py` to check Markdown links and the repository's existing verification rules.
- Preserve the original evidence and its level. Record software fixture, platform build, physical, and independent review evidence by what actually ran. Keep private paths, raw execution logs, credentials, personal data and transcripts out of the wiki.

The scaffold and standalone linter come from [LLM Project Docs](https://github.com/DragonBall2/llm-project-docs). Preserve this repository’s ancestry check when updating the bundled linter. The upstream MIT notice is preserved in [LICENSE.llm-project-docs](../../.claude/scripts/LICENSE.llm-project-docs).
