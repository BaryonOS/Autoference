#!/usr/bin/env python3
"""Integrity check for a docs/ wiki.

  python3 lint.py --root .
  python3 lint.py --root . --quiet          summary only
  python3 lint.py --root . --exclude raw,promo

Only checks what a script can decide mechanically. Contradictions between pages and
duplicated prose need reading — see the /docs-lint command for those.

Exit code: 1 if there are problems.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

# Bumped when this file's behaviour changes. The SessionStart hook compares the copy
# in a repository against the plugin's and says so when they differ; a translated
# fork keeps the same number once it has the same logic.
LINT_VERSION = "4"

REQUIRED_FM = ("title", "type", "verified_at")
META_PAGES = {"index", "log", "CLAUDE", "README"}
DEFAULT_EXCLUDE_DIRS = ["raw"]
FRONTMATTER = re.compile(r"\A---\n(.*?)^---[ \t]*(?:\n|\Z)", re.M | re.S)

# Extensions treated as code citations. Kept wide because it varies by project;
# non-existent paths are filtered out later.
CODE_EXT = r"py|ts|tsx|js|jsx|go|rs|java|kt|rb|php|sh|sql|yml|yaml|toml|json|html|css|service|ini|mako"


def strip_code(text: str) -> str:
    """Strip fenced and inline code.

    Without this, a `[[link]]` written as an example in prose is reported as a
    broken link. (This bit us twice.)
    """
    text = re.sub(r"```.*?```", "", text, flags=re.S)
    text = re.sub(r"`[^`\n]*`", "", text)
    return text


def code_sources(fm: str) -> list[str]:
    """`- code:` paths from a page's frontmatter. The whole rest of the line, so a path
    with a space survives; quotes and a trailing `# comment` are dropped."""
    out = []
    for m in re.finditer(r"^\s*-\s*code:\s*(.+?)\s*$", fm, re.M):
        v = re.sub(r"\s+#.*$", "", m.group(1)).strip().strip("\"'")
        if v:
            out.append(v)
    return out


def frontmatter(text: str) -> str | None:
    match = FRONTMATTER.match(text)
    return match.group(1) if match else None


def body(text: str) -> str:
    match = FRONTMATTER.match(text)
    return text[match.end():] if match else text


def git(root: Path, *args: str, stdin: str = "") -> str:
    try:
        return subprocess.run(["git", "-C", str(root), *args], input=stdin,
                              capture_output=True, text=True, check=True).stdout.strip()
    except Exception:
        return ""


def commits(root: Path, shas: set[str]) -> dict[str, str]:
    """Resolve stamps that name a commit in this repository. One git call.

    `git cat-file -t` per sha was 34 processes on a 27-page wiki; on a slow mount
    every process start costs ~50 ms, so the batch form is what keeps this cheap.
    """
    if not shas:
        return {}
    out = git(root, "cat-file", "--batch-check=%(objectname) %(objecttype) %(rest)",
              stdin="".join(f"{s} {s}\n" for s in shas))
    resolved = {}
    for parts in map(str.split, out.splitlines()):
        if len(parts) == 3 and parts[1] == "commit":
            resolved[parts[2]] = parts[0]
    return resolved


def hunks(root: Path, shas: set[str], docs: Path) -> dict[tuple[str, str], list[str]]:
    """Changed lines of every docs file in each of `shas`, keyed by (sha, repo path).

    One `git show` for all commits instead of one per page. Only `+`/`-` content
    lines are kept; the `---`/`+++` file headers are recognised by their `a/`, `b/`
    or `/dev/null` operand so a removed line that itself starts with `--` survives.
    """
    if not shas:
        return {}
    out = git(root, "-c", "core.quotepath=false", "show", "--unified=0",
              "--format=%x01%h", *sorted(shas), "--", str(docs))
    res: dict[tuple[str, str], list[str]] = {}
    sha = path = ""
    in_hunk = False
    for line in out.splitlines():
        if line.startswith("\x01"):
            sha, path = line[1:].strip(), ""
            in_hunk = False
        elif line.startswith("diff --git "):
            path = ""
            in_hunk = False
        elif line.startswith("@@ "):
            in_hunk = True
        elif not in_hunk and line.startswith("+++ b/"):
            path = line[6:]
        elif in_hunk and path and line[:1] in "+-":
            res.setdefault((sha, path), []).append(line)
    return res


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--root", default=".")
    ap.add_argument("--docs-dir", default="docs")
    ap.add_argument("--exclude", default=",".join(DEFAULT_EXCLUDE_DIRS),
                    help="subdirectories that are not wiki pages (comma separated)")
    ap.add_argument("--quiet", action="store_true", help="print the summary only")
    ap.add_argument("--all", action="store_true", help="print every note, not the first 10")
    ap.add_argument("--json", action="store_true",
                    help="print counts as JSON and nothing else (for hooks and scripts)")
    args = ap.parse_args()

    root = Path(args.root).resolve()
    docs = root / args.docs_dir
    if not docs.is_dir():
        print(f"x {docs} not found", file=sys.stderr)
        return 1
    skip_dirs = {d.strip() for d in args.exclude.split(",") if d.strip()}

    problems: list[str] = []
    pages: dict[str, Path] = {}
    for p in sorted(docs.rglob("*.md")):
        rel = p.relative_to(docs)
        if rel.parts and rel.parts[0] in skip_dirs:
            continue
        if p.stem in META_PAGES and len(rel.parts) == 1:
            continue
        if p.stem in pages:
            first = pages[p.stem].relative_to(docs)
            problems.append(f"duplicate page name: {first} and {rel}")
            continue
        pages[p.stem] = p

    meta = [docs / f"{n}.md" for n in ("index", "log") if (docs / f"{n}.md").exists()]
    allmd = list(pages.values()) + meta

    notes: list[str] = []

    # (1) broken links / (2) orphans
    linked: set[str] = set()
    for p in allmd:
        for m in re.findall(r"\[\[([^\]]+)\]\]", strip_code(p.read_text(encoding="utf-8"))):
            linked.add(m)
            if m not in pages:
                problems.append(f"broken link: {p.relative_to(docs)} -> [[{m}]]")
    for name in sorted(set(pages) - linked):
        problems.append(f"orphan page: {name} (not linked from index.md or any other page)")

    # (3) frontmatter / (4) broken sources / (7) stale / (8) unverified
    stale: list[tuple[str, int]] = []
    todo: list[tuple[str, str, list[str]]] = []
    # unverified = a page whose freshness **cannot be decided**. Not the opposite of
    # stale -- a third state. Without it, "cannot decide" silently blends into "clean",
    # and a page nobody ever checked looks exactly like a verified one.
    unverified: list[str] = []
    for name, p in sorted(pages.items()):
        text = p.read_text(encoding="utf-8")
        fm = frontmatter(text)
        if fm is None:
            problems.append(f"missing frontmatter: {name}")
            continue
        for key in REQUIRED_FM:
            if not re.search(rf"^{key}:", fm, re.M):
                problems.append(f"missing {key}: {name}")

        src_paths = code_sources(fm)
        for sp in src_paths:
            if not (root / sp).exists():
                problems.append(f"broken source: {name} -> {sp}")

        m = re.search(r"^verified_at:\s*(\S+)", fm, re.M)
        sha = m.group(1).strip() if m else ""
        live = [sp for sp in src_paths if (root / sp).exists()]
        if not sha:
            pass  # a missing verified_at is already reported by the REQUIRED_FM check above
        elif not src_paths:
            unverified.append(f"{name} -- no code: sources, so there is nothing to compare against")
        elif not live:
            unverified.append(f"{name} -- all {len(src_paths)} code: sources have disappeared")
        else:
            todo.append((name, sha, live))

    known = commits(root, {sha for _, sha, _ in todo})
    for name, sha, live in todo:
        if sha not in known:
            # The commit the declaration points at is not in this repository. It used to
            # be a problem ("a broken claim"), but the usual cause is not a broken claim:
            # a page verified on a branch that was squash- or rebase-merged, or a shallow
            # clone that never had the commit. Failing every such page on every run taught
            # people to ignore the linter, so it is now "cannot be decided", like the rest.
            unverified.append(f"{name} -- verified_at {sha} is not in this repository "
                              "(squash or rebase merge, shallow clone?); re-check the page "
                              "and move verified_at to a commit on this branch")
    todo = [t for t in todo if t[1] in known]

    # Share an exact ancestry range across pages verified at the same commit.
    histories: dict[str, list[list[str]]] = {}
    for sha, oid in known.items():
        if git(root, "merge-base", oid, "HEAD") != oid:
            continue
        walk = git(root, "-c", "core.quotepath=false", "log", "--no-renames",
                   "--diff-merges=first-parent", "--format=%x01%H", "--name-only", f"{oid}..HEAD")
        changes: list[list[str]] = []
        for line in walk.splitlines():
            if line.startswith("\x01"):
                changes.append([])
            elif line.strip() and changes:
                changes[-1].append(line)
        histories[sha] = changes

    for name, sha, live in todo:
        if sha not in histories:
            unverified.append(f"{name} -- verified_at {sha} is not an ancestor of HEAD; re-check the page")
            continue
        n = sum(1 for files in histories[sha]
                if any(f == s or f.startswith(s.rstrip("/") + "/") for f in files for s in live))
        if n:
            stale.append((name, n))

    # (8b) Silent bump -- verified_at moved without a single word of the body changing.
    # The schema allows this ("if the prose is still right, just move the sha").
    # But verified_at is a *declaration*, not proof, and a page whose sources moved
    # several commits with no trace in the body is the one place where "did you
    # actually read it?" becomes visible. Reported, never failed.
    # One history walk for every page, not one per page. `git log -1 -- <path>`
    # traverses all of history to find the last commit touching that path; at ~300ms
    # on a large repository, 27 pages was 8+ seconds and the SessionStart hook hit its
    # timeout and said nothing (measured 2026-09-24). A single `--name-only` pass
    # gives the same answer for every page at once.
    last_touch: dict[str, str] = {}
    # ⚠️ core.quotepath=false: git escapes non-ASCII paths by default, so a page named
    #    in any non-Latin script comes back as "\352\262\214..." and never matches the
    #    path we look up. (This cost a silent regression the first time -- unverified
    #    dropped to 0 and looked like an improvement.)
    walk = git(root, "-c", "core.quotepath=false",
               "log", "--format=%x01%h", "--name-only", "--", str(docs))
    cur = ""
    for line in walk.splitlines():
        if line.startswith("\x01"):
            cur = line[1:].strip()
        elif line.strip() and line not in last_touch:
            last_touch[line.strip()] = cur

    rels = {name: p.relative_to(root).as_posix() for name, p in pages.items()
            if p.is_relative_to(root)}
    changed = hunks(root, {last_touch[r] for r in rels.values() if r in last_touch}, docs)
    bumps: list[tuple[str, str, str, list[str]]] = []
    for name, p in sorted(pages.items()):
        rel = rels.get(name, "")
        last = last_touch.get(rel, "")
        ch = changed.get((last, rel), []) if last else []
        if not ch or not all(re.match(r"^[+-]\s*(verified_at|updated):", l) for l in ch):
            continue  # body changed too -- there is evidence of reading
        old = next((re.match(r"^-\s*verified_at:\s*(\S+)", l).group(1)
                    for l in ch if re.match(r"^-\s*verified_at:\s*(\S+)", l)), None)
        new = next((re.match(r"^\+\s*verified_at:\s*(\S+)", l).group(1)
                    for l in ch if re.match(r"^\+\s*verified_at:\s*(\S+)", l)), None)
        if not (old and new):
            continue
        fm = frontmatter(p.read_text(encoding="utf-8")) or ""
        live = [sp for sp in code_sources(fm) if (root / sp).exists()]
        if live:
            bumps.append((name, old, new, live))
    known = commits(root, {old for _, old, _, _ in bumps})
    for name, old, new, live in bumps:
        if old not in known:
            continue
        # Exact range per candidate. Few pages reach here, and `old..new` needs a
        # real ancestry walk; deriving it from the topo list would undercount.
        skipped = git(root, "log", f"{old}..{new}", "--oneline", "--", *live)
        if skipped:
            unverified.append(f"{name} -- sha moved past {len(skipped.splitlines())} code commits with no body change ({old}->{new})")

    # (5) code citation line numbers
    cite_re = re.compile(rf"`([\w./-]+\.(?:{CODE_EXT}))(?::(\d+))?`")
    checked: set[tuple[str, str]] = set()
    for p in allmd:
        for path, line in cite_re.findall(p.read_text(encoding="utf-8")):
            if (path, line) in checked:
                continue
            checked.add((path, line))
            f = root / path
            if not f.exists():
                # may be a path outside the repo -- report as a note only
                notes.append(f"cited file not found: {p.stem} -> {path}")
            elif line:
                n = len(f.read_text(encoding="utf-8", errors="replace").splitlines())
                if int(line) > n:
                    problems.append(f"citation past end of file: {p.stem} -> {path}:{line} (file has {n} lines)")

    # (6) unfinished checklist items
    todos = [(p.stem, l.strip()) for p in allmd
             for l in p.read_text(encoding="utf-8").splitlines()
             if l.strip().startswith("- [ ]")]

    # leftover TODO comments (left by scaffold)
    scaffold_todo = [p.relative_to(docs) for p in allmd
                     if "<!-- TODO:" in p.read_text(encoding="utf-8")]

    sizes = sorted(len(re.sub(r"\s+", "", p.read_text(encoding="utf-8")))
                   for p in pages.values()) or [0]

    if args.json:
        # Counts only, so a hook never parses prose. A translated copy of this
        # script still emits the same keys.
        import json as _json
        print(_json.dumps({
            "pages": len(pages),
            "problems": len(problems),
            # The first few, so the session hook can say what is wrong, not just how much.
            "problem_list": problems[:5],
            "stale": len(stale),
            # Page-level detail so a hook never has to parse the prose above.
            "stale_pages": [{"page": n, "commits": c} for n, c in stale],
            "unverified": len(unverified),
            "notes": len(notes),
            "todos": len(todos),
        }, ensure_ascii=False))
        return 1 if problems else 0

    print(f"{len(pages)} pages - median {sizes[len(sizes)//2]} chars "
          f"(min {sizes[0]} / max {sizes[-1]}) - {len(linked)} [[links]] - {len(checked)} citations")

    if not args.quiet:
        if todos:
            print(f"\n{len(todos)} unfinished checklist items")
            for n, l in todos:
                print(f"   ! {n}: {l[:80]}")
        if scaffold_todo:
            print(f"\n{len(scaffold_todo)} files still carry scaffold TODO comments -- skeleton not filled in")
            for f in scaffold_todo:
                print(f"   ! {f}")
        if stale:
            print(f"\n{len(stale)} stale -> run /docs-sync")
            for n, c in stale:
                print(f"   ! {n} ({c} commits)")
        if unverified:
            print(f"\n{len(unverified)} unverified -> freshness **cannot be decided** (different from stale)")
            for u in unverified:
                print(f"   ? {u}")
        if notes:
            print(f"\n{len(notes)} notes")
            shown = notes if args.all else notes[:10]
            if len(notes) > len(shown):
                # A session fixed the 10 it saw and another found more behind the cut.
                print(f"   (first {len(shown)} of {len(notes)}; --all shows every one)")
            for n in shown:
                print(f"   · {n}")

    print()
    if problems:
        print(f"x {len(problems)} problems")
        for f in problems:
            print(f"   {f}")
        return 1
    print("ok - no broken links, orphans, broken sources, frontmatter or citation problems")
    return 0


if __name__ == "__main__":
    sys.exit(main())
