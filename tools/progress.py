#!/usr/bin/env python3
"""Validate the fixed acceptance/task DAG and generate repository progress views."""
import argparse
import datetime
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
URL = "https://github.com/BaryonOS/Autoference"
STATES = {"open", "in_progress", "done"}
MODES = {"code", "physical", "review", "activation"}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def evidence_refs(values, root):
    require(isinstance(values, list), "Evidence must be a list")
    for value in values:
        require(isinstance(value, str) and bool(value.strip()), "Empty evidence")
        if value.startswith(URL + "/"):
            require(re.fullmatch(r"https://github\.com/BaryonOS/Autoference/(?:pull/\d+|actions/runs/\d+|commit/[0-9a-f]{40}|blob/[0-9a-f]{40}/[^ ]+)", value) is not None, "Unpinned or invalid evidence: " + value)
        else:
            path = root / value
            require(not Path(value).is_absolute() and ".." not in Path(value).parts and path.is_file(), "Missing or invalid local evidence: " + value)


def day(value):
    require(isinstance(value, str) and re.fullmatch(r"\d{4}-\d{2}-\d{2}", value) is not None, "Invalid date")
    datetime.date.fromisoformat(value)


def validate(data, root=ROOT):
    require(data["schema_version"] == 1 and type(data["rubric_version"]) is int and data["rubric_version"] > 0, "Unsupported rubric")
    day(data["assessment_date"])
    require(re.fullmatch(r"[0-9a-f]{40}", data["source_commit"]) is not None, "Invalid source commit")
    tracks = data["tracks"]
    require(sum(k["points"] for k in tracks) == 100, "Total weight must be 100")
    seen_tracks, seen_gates, by_id, tasks = set(), set(), {}, []
    for k in tracks:
        kid = k["id"]
        require(re.fullmatch(r"[A-Z]", kid) and kid not in seen_tracks, "Invalid or duplicate track")
        seen_tracks.add(kid)
        require(type(k["points"]) is int and k["points"] > 0 and sum(g["points"] for g in k["gates"]) == k["points"], "Track weight mismatch: " + kid)
        require(bool(k["ownership"]), "Missing ownership")
        for g in k["gates"]:
            gid = g["id"]
            require(re.fullmatch(kid + r"\d{2}", gid) and gid not in seen_gates, "Invalid or duplicate gate")
            seen_gates.add(gid)
            require(type(g["points"]) is int and g["points"] > 0 and g["status"] in {"accepted", "open"} and bool(g["tasks"]), "Invalid gate: " + gid)
            evidence_refs(g["evidence"], root)
            if g["status"] == "accepted":
                require(g["evidence"] and all(t["status"] == "done" for t in g["tasks"]), "Accepted gate missing evidence or unfinished task: " + gid)
            for t in g["tasks"]:
                tid = t["id"]
                require(re.fullmatch(re.escape(gid) + r"\.[1-9]\d*", tid) and tid not in by_id, "Invalid or duplicate task")
                require(t["status"] in STATES and t["mode"] in MODES and t["title"] and t["work"] and t["acceptance"], "Invalid task: " + tid)
                require(isinstance(t["depends_on"], list) and len(set(t["depends_on"])) == len(t["depends_on"]), "Duplicate prerequisites: " + tid)
                evidence_refs(t["evidence"], root)
                require(t["status"] != "done" or bool(t["evidence"]), "Done task requires evidence: " + tid)
                item = dict(t, gate=gid, track=kid)
                by_id[tid] = item
                tasks.append(item)
    levels, visiting = {}, set()

    def level(tid):
        require(tid in by_id, "Unknown prerequisite: " + tid)
        require(tid not in visiting, "Dependency cycle: " + tid)
        if tid not in levels:
            visiting.add(tid)
            deps = by_id[tid]["depends_on"]
            levels[tid] = 1 + max(map(level, deps)) if deps else 0
            visiting.remove(tid)
        return levels[tid]

    for t in tasks:
        level(t["id"])
        require(t["status"] == "open" or all(by_id[d]["status"] == "done" for d in t["depends_on"]), "Started task has unfinished prerequisite: " + t["id"])
    return tasks, by_id, levels


def state(t, by_id):
    if t["status"] == "done":
        return "done"
    if t["status"] == "in_progress":
        return "in progress"
    if all(by_id[d]["status"] == "done" for d in t["depends_on"]):
        return "ready" if t["mode"] == "code" else "external gate ready"
    return "waiting"


def views(data, root=ROOT):
    tasks, by_id, levels = validate(data, root)
    tracks = data["tracks"]
    gates = [g for k in tracks for g in k["gates"]]
    score = sum(g["points"] for g in gates if g["status"] == "accepted")
    base = data["source_commit"]
    road = [
        "# Autoference — execution roadmap", "",
        "Generated from [progress.json](progress.json). Do not edit this view directly. See [PROGRESS.md](PROGRESS.md) and [specialist workflow](roadmap/WORKFLOW.md). The existing [research roadmap](../ROADMAP.md), [AGENTS.md](../AGENTS.md), ADRs and Essential handover remain binding.", "",
        data["scope"], "", "## Chronological dependency waves", "",
        "Wave numbers are the longest prerequisite chain, not dates, effort or an obligation to finish the entire previous wave. A task may start when its own prerequisites are merged and verified; independent work may proceed in parallel. Review, physical and activation tasks require the applicable independent evidence/authorization.", "",
        "| Wave | Task IDs |", "|---:|---|",
    ]
    for i in range(max(levels.values()) + 1):
        ids = ", ".join(t["id"] for t in tasks if levels[t["id"]] == i)
        road.append(f"| {i} | {ids} |")
    road.extend(["", "## Specialist work packages", "", "Each task is a bounded delivery assignment. A gate earns its full points only after every task and its required evidence are accepted through the separate evidence-based reconciliation procedure. One owner per task; do not duplicate open PRs.", ""])
    for k in tracks:
        road.extend([f'## {k["id"]} — {k["title"]} ({k["points"]} points)', "", f'Ownership: {k["ownership"]}', ""])
        for g in k["gates"]:
            road.extend([f'### {g["id"]} — {g["title"]} ({g["points"]} points; {g["status"]})', ""])
            for t in g["tasks"]:
                road.extend([
                    f'#### {t["id"]} — {t["title"]}', "",
                    f'- State: {state(t, by_id)}; mode: {t["mode"]}; wave: {levels[t["id"]]}; prerequisites: {", ".join(t["depends_on"]) or "none"}.',
                    f'- Deliver: {t["work"]}', f'- Accept when: {t["acceptance"]}',
                ])
                if t["evidence"]:
                    road.append('- Evidence: ' + " ".join(t["evidence"]))
                road.append("")
    progress = [
        "# Autoference — progress and acceptance", "", "![Fixed acceptance progress](assets/progress.svg)", "",
        f"**Current score: {score}/100 ({score}%).**", "",
        f'Assessment: {data["assessment_date"]} at source commit [{base[:8]}]({URL}/commit/{base}).',
        data["assessment"], "", data["scope"], "",
        "Accepted gates receive their full fixed weight; open gates receive zero. Implementation status is separate from acceptance. Regressions may reopen a gate. The generator verifies structure, evidence references and consistency, not technical sufficiency, independent reviews or physical test results.", "",
        "| Track | Accepted | Weight | Gates accepted | Tasks done |", "|---|---:|---:|---:|---:|",
    ]
    for k in tracks:
        done = [g for g in k["gates"] if g["status"] == "accepted"]
        ts = [t for g in k["gates"] for t in g["tasks"]]
        progress.append(f'| {k["id"]} — {k["title"]} | {sum(g["points"] for g in done)} | {k["points"]} | {len(done)}/{len(k["gates"])} | {sum(t["status"] == "done" for t in ts)}/{len(ts)} |')
    progress.extend([
        f'| **Total** | **{score}** | **100** | **{sum(g["status"] == "accepted" for g in gates)}/{len(gates)}** | **{sum(t["status"] == "done" for t in tasks)}/{len(tasks)}** |',
        "", "## Active and eligible next tasks", "",
        "This is a derived queue, not a reservation. Reconcile live main, PRs and ownership first. Do not start a second implementation for an active task. External gates do not authorize actions.", "",
        "| ID | Track | Mode | State | Task |", "|---|---|---|---|---|",
    ])
    active = [t for t in tasks if t["status"] == "in_progress"]
    ready = [t for t in tasks if t["status"] == "open" and all(by_id[d]["status"] == "done" for d in t["depends_on"])]
    for t in active + ready:
        progress.append(f'| {t["id"]} | {t["track"]} | {t["mode"]} | {state(t, by_id)} | {t["title"]} |')
    progress.extend(["", "## Fixed acceptance register", "", "| ID | Criterion | Points | State |", "|---|---|---:|---|"])
    for g in gates:
        progress.append(f'| {g["id"]} | {g["title"]} | {g["points"]} | {g["status"]} |')
    progress.extend(["", "## Accepted foundation evidence", ""])
    for g in gates:
        if g["status"] == "accepted":
            progress.append(f'- {g["id"]}: ' + " ".join(g["evidence"]))
    progress.extend(["", "[Detailed task graph](ROADMAP.md) · [Machine-readable register](progress.json) · [Parallel delivery workflow](roadmap/WORKFLOW.md)", ""])
    svg = f'''<svg xmlns="http://www.w3.org/2000/svg" width="760" height="96" viewBox="0 0 760 96" role="img" aria-labelledby="title desc">
  <title id="title">Autoference acceptance progress: {score} of 100 points</title>
  <desc id="desc">Fixed evidence-based acceptance score, not elapsed development effort.</desc>
  <rect x="1" y="1" width="758" height="94" rx="12" fill="#0D1020" stroke="#232A47"/>
  <text x="20" y="30" fill="#EEF1F8" font-family="system-ui,sans-serif" font-size="16" font-weight="600">AUTOFERENCE · ACCEPTANCE</text>
  <rect x="20" y="45" width="600" height="16" rx="8" fill="#232A47"/>
  <rect x="20" y="45" width="{6*score}" height="16" rx="8" fill="#42D27F"/>
  <text x="740" y="59" text-anchor="end" fill="#EEF1F8" font-family="system-ui,sans-serif" font-size="20" font-weight="600">{score}%</text>
  <text x="20" y="81" fill="#A9B2CB" font-family="system-ui,sans-serif" font-size="12">{score} / 100 verified acceptance points</text>
</svg>
'''
    return {"docs/ROADMAP.md": "\n".join(road), "docs/PROGRESS.md": "\n".join(progress), "docs/assets/progress.svg": svg}


def assessments(data, root=ROOT):
    _, by_id, _ = validate(data, root)
    for path in sorted((root / "docs/progress/assessments").glob("*.json")):
        row = json.loads(path.read_text(encoding="utf-8"))
        require(set(row) == {"date", "task", "source_commit", "status", "summary", "evidence"}, "Invalid assessment fields: " + path.name)
        day(row["date"])
        require(row["task"] in by_id and path.name.startswith(row["date"] + "-" + row["task"] + "-"), "Invalid task/filename: " + path.name)
        require(row["status"] in STATES and isinstance(row["summary"], str) and row["summary"].strip(), "Invalid assessment: " + path.name)
        require(re.fullmatch(r"[0-9a-f]{40}", row["source_commit"]) is not None, "Invalid assessment commit")
        evidence_refs(row["evidence"], root)
        require(row["status"] != "done" or bool(row["evidence"]), "Done assessment requires evidence")


def age_warning(data, today):
    """Return an advisory line when the register is over two weeks old; never a gate."""
    days = (today - datetime.date.fromisoformat(data["assessment_date"])).days
    return f"::warning title=Progress register (advisory)::The register is {days} days old; reassess the open gates." if days > 14 else ""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--check", action="store_true")
    mode.add_argument("--write", action="store_true")
    args = parser.parse_args()
    data = json.loads((ROOT / "docs/progress.json").read_text(encoding="utf-8"))
    assessments(data)
    for name, content in views(data).items():
        path = ROOT / name
        if args.write:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding="utf-8")
        else:
            require(path.read_text(encoding="utf-8") == content, "Stale generated view: " + name)
    if warning := age_warning(data, datetime.date.today()):
        print(warning)
    print("Validated fixed acceptance register, task graph, assessments and generated views.")


if __name__ == "__main__":
    main()
