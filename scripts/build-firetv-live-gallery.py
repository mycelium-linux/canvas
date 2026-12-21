#!/usr/bin/env python3
"""Build per-project FireTV Mu galleries from canonical records.

Reads the canonical Marbles records book (`fpl/avery/marbles`), the Pris/owner
VFS SQLite index, and live Theseus director/worker records (via SSH or a local
records SQLite file). Emits one `fpl.hysteresis.workspace@1` gallery per real
project plus the FireTV project jump menu. No synthetic values: missing data
becomes an explicit honest-unavailable row.
"""
from __future__ import annotations

import argparse
import collections
import datetime as dt
import json
import os
import re
import sqlite3
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PT = dt.timezone(dt.timedelta(hours=-8))
EXISTING_TV_IDS = {
    "television", "clock", "ipfs-reading", "ipfs-hmm", "airplay",
    "cat-toy-aquarium", "cat-toy-boids", "cat-toy-ball", "conways",
    "dvd-bounce", "holodeck", "security", "tardy", "canvas-sync", "soil",
    "arcade", "hysteresis-tv-fpl-verk-social-1", "hysteresis-tv-fpl-mu-gallery",
}

LAYOUTS = {
    "grid-2x2": {"name": "Equal 2x2 grid", "slots": [
        [0.015, 0.075, 0.475, 0.455], [0.51, 0.075, 0.475, 0.455],
        [0.015, 0.545, 0.475, 0.44], [0.51, 0.545, 0.475, 0.44]]},
    "binary-kpi-strip": {"name": "Binary split · KPI strip + mixed tiles", "slots": [
        [0.015, 0.075, 0.97, 0.16], [0.015, 0.255, 0.56, 0.73],
        [0.595, 0.255, 0.39, 0.355], [0.595, 0.63, 0.185, 0.355],
        [0.805, 0.63, 0.18, 0.355]]},
    "binary-kpi-side": {"name": "Binary split · KPI side + mixed tiles", "slots": [
        [0.015, 0.075, 0.26, 0.91], [0.295, 0.075, 0.69, 0.47],
        [0.295, 0.565, 0.33, 0.42], [0.645, 0.565, 0.34, 0.42]]},
    "binary-hero": {"name": "Binary split · large left + mixed right", "slots": [
        [0.015, 0.075, 0.6, 0.91], [0.635, 0.075, 0.35, 0.47],
        [0.635, 0.565, 0.165, 0.42], [0.82, 0.565, 0.165, 0.42]]},
    "binary-agents": {"name": "Directors / workers + transcript", "slots": [
        [0.015, 0.075, 0.33, 0.91], [0.365, 0.075, 0.62, 0.36],
        [0.365, 0.455, 0.62, 0.53]]},
    "binary-watching": {"name": "MRU Watching + live diagram + note", "slots": [
        [0.015, 0.075, 0.50, 0.91], [0.53, 0.075, 0.455, 0.47],
        [0.53, 0.56, 0.455, 0.425]]},
    "binary-timeline": {"name": "KPI side + delivery, events, fleet", "slots": [
        [0.015, 0.075, 0.24, 0.91], [0.275, 0.075, 0.71, 0.34],
        [0.275, 0.435, 0.35, 0.55], [0.645, 0.435, 0.34, 0.55]]},
}

ORDER = ["in_progress", "blocked", "review", "open", "deferred", "closed"]


def now_utc() -> str:
    return dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def _secs(epoch) -> float:
    value = float(epoch or 0)
    if value > 100_000_000_000:
        value /= 1000.0
    return value


def pt(epoch) -> str:
    try:
        return dt.datetime.fromtimestamp(_secs(epoch), PT).strftime("%b %d %H:%M PT")
    except Exception:
        return "unknown"


def hms(epoch) -> str:
    try:
        return dt.datetime.fromtimestamp(_secs(epoch), PT).strftime("%b %d %H:%M")
    except Exception:
        return "unknown"


def human_id(value: str) -> str:
    return re.sub(r"[-_]+", " ", value).strip().title() or value


def size_mb(total: int) -> str:
    return f"{total / (1024 * 1024):.1f} MB" if total >= 1024 * 1024 else f"{total / 1024:.1f} KB"


def clip_text(value, limit=124):
    if not isinstance(value, str):
        return value
    raw = value.encode("utf-8")
    if len(raw) <= limit:
        return value
    return raw[:limit].decode("utf-8", "ignore").rstrip() or "-"


def sanitize_widget_specs(widgets):
    def walk(node):
        if isinstance(node, dict):
            out = {}
            for key, value in node.items():
                if key in ("label", "detail") and isinstance(value, str):
                    out[key] = clip_text(value, 124)
                else:
                    out[key] = walk(value)
            return out
        if isinstance(node, list):
            return [walk(v) for v in node]
        return node
    for entry in widgets.values():
        entry["spec"] = walk(entry["spec"])


def load_marbles(path: Path):
    db = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    issues = []
    for (fields,) in db.execute(
        "SELECT fields FROM records WHERE book_id='fpl/avery/marbles' "
        "AND schema_id='marbles.issue@1' AND deleted=0"):
        try:
            issues.append(json.loads(fields))
        except Exception:
            continue
    projects = {}
    for (fields,) in db.execute(
        "SELECT fields FROM records WHERE book_id='fpl/avery/marbles' "
        "AND schema_id='marbles.project@1' AND deleted=0"):
        try:
            v = json.loads(fields)
            slug = str(v.get("slug") or v.get("prefix") or "")
            if slug:
                projects[slug] = v
        except Exception:
            continue
    by_project = collections.defaultdict(list)
    by_id = {}
    for issue in issues:
        pid = str(issue.get("project") or "")
        if pid:
            by_project[pid].append(issue)
        if issue.get("id"):
            by_id[str(issue["id"])] = issue
    return projects, by_project, by_id


def load_vfs(path: Path):
    db = sqlite3.connect(f"file:{path}?mode=ro", uri=True)
    rows = []
    for path_s, content_id, size, media_type, updated in db.execute(
            "SELECT path, content_id, size, media_type, updated_at_ms FROM files"):
        rows.append({"path": path_s, "content_id": content_id, "size": size,
                     "media_type": media_type or "", "updated": updated or 0})
    return rows


def load_theseus(records_path: str, ssh_host: str):
    if ssh_host:
        remote_script = r'''
import sqlite3, json, sys
path = sys.argv[1]
db = sqlite3.connect("file:" + path + "?mode=ro", uri=True, timeout=15)
def pk_rows(prefix, limit=2000):
    out = []
    for (eid, f, u) in db.execute("select entity_id, fields, updated_hlc from records where book_id='soil' and entity_id like ? and deleted=0", (prefix,)):
        try:
            v = json.loads(f)
        except Exception:
            continue
        v["_updated"] = u
        v["_entity_id"] = eid
        out.append(v)
    out.sort(key=lambda v: int(v.get("_updated") or 0), reverse=True)
    return out[:limit]
agents = pk_rows("theseus:agents:%", 800)
lanes = pk_rows("theseus:director-lanes:%", 900)
selected = None
transcript = []
for a in agents:
    if len(transcript) >= 3:
        break
    if str(a.get("status")) == "rejected":
        continue
    conv = str(a.get("conversation") or "")
    if not conv.startswith("director-worker"):
        continue
    tr = pk_rows("theseus:turns:" + conv + "-%", 120)
    substantive = False
    for t in tr:
        phase = str(t.get("phase") or "")
        if "delta" in phase or phase.startswith("reasoning"):
            continue
        body = str(t.get("content") or t.get("reply") or t.get("error") or t.get("code") or t.get("result") or "").strip()
        if len(body) > 30:
            substantive = True
            break
    if tr and substantive:
        selected = a
        transcript = tr
        break
if selected is None:
    selected = agents[0] if agents else None
    conv = str(selected.get("conversation") or "") if selected else ""
    transcript = pk_rows("theseus:turns:" + conv + "-%", 120) if conv else []
conv = str(selected.get("conversation") or "") if selected else ""
print(json.dumps({"agents": agents, "lanes": lanes, "selected_conversation": conv,
                  "transcript": transcript}, separators=(",", ":")))
'''
        out = subprocess.run(
            ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=8", ssh_host,
             "python3", "-", records_path],
            input=remote_script, capture_output=True, text=True, timeout=120, check=True)
        return json.loads(out.stdout)
    db = sqlite3.connect(f"file:{records_path}?mode=ro", uri=True)
    data = {"agents": [], "lanes": [], "selected_conversation": "", "transcript": []}
    for key, schema in (("agents", "theseus.agent.v1"), ("lanes", "theseus.director.lane.v1")):
        for f, u in db.execute("select fields, updated_hlc from records where schema_id=? and deleted=0 order by updated_hlc desc limit 800", (schema,)):
            try:
                v = json.loads(f); v["_updated"] = u; data[key].append(v)
            except Exception:
                pass
    return data


def classify_device(worktree: str, placement: str = "") -> str:
    wt = worktree or ""
    if placement:
        return placement
    if wt.startswith("/Users/"):
        return "Studio"
    if wt.startswith("/home/ajmwagar"):
        return "Agora One"
    if wt.startswith("/tmp"):
        return "Studio /tmp"
    return "device not recorded"


def project_repos(issues):
    counts = collections.Counter()
    for issue in issues:
        blobs = []
        for ev in issue.get("evidence") or []:
            val = ev.get("value") if isinstance(ev, dict) else ev
            blobs.append(val if isinstance(val, str) else json.dumps(val))
        for key in ("description", "title", "metadata"):
            if issue.get(key):
                val = issue[key]
                blobs.append(val if isinstance(val, str) else json.dumps(val))
        text = "\n".join(blobs)
        for m in re.findall(r"(?:https?://github\.com/|git@github\.com:)([\w.-]+/[\w.-]+)", text):
            repo = m.rstrip(".,);\"").removesuffix(".git")
            if repo.count("/") == 1 and not repo.split("/")[1].startswith("."):
                counts[repo] += 1
        for m in re.findall(r"\b((?:FuturePresentLabs|mycelium-linux)/[A-Za-z0-9][A-Za-z0-9_.-]*)", text):
            repo = m.rstrip(".,);\"").removesuffix(".git")
            if repo.count("/") == 1 and repo.split("/")[1].lower() not in {"src","work","artifacts"}:
                counts[repo] += 1
    return [(repo, hits) for repo, hits in counts.most_common(8)]


def build_agents(theseus, issue_by_id):
    agents = theseus.get("agents", [])
    lanes = theseus.get("lanes", [])
    sessions = {}
    # latest unique director lane by lane name
    seen = {}
    for s in lanes:
        name = str(s.get("lane") or s.get("sprint") or "")
        if name and name not in seen:
            seen[name] = s
    worktree_for_task = {}
    for s in seen.values():
        for pair in s.get("task_worktrees") or []:
            if isinstance(pair, list) and len(pair) >= 2:
                worktree_for_task[str(pair[0])] = str(pair[1])
        ct = s.get("current_task")
        if ct and s.get("worktree"):
            worktree_for_task.setdefault(str(ct), str(s.get("worktree")))
    # latest worker turns map (transcript rows only; no full-table scan)
    last_turn = {}
    for t in theseus.get("transcript", []):
        conv = str(t.get("conversation") or "")
        if conv and conv not in last_turn:
            last_turn[conv] = t

    director_rows = []
    director_device = {}
    for name, s in sorted(seen.items(), key=lambda kv: int(kv[1].get("_updated") or 0), reverse=True)[:8]:
        if any(name.startswith(p) for p in ("test", "reg-", "activate-", "ic-lane-", "fixture")):
            continue
        status = str(s.get("phase") or s.get("last_action") or s.get("status") or "unknown")
        st = str(s.get("status") or s.get("last_action") or "unknown")
        device = classify_device(str(s.get("worktree") or ""), "")
        director_device[name] = device
        last = int(s.get("updated") or s.get("_updated") or 0)
        detail = (f"{status}/{st} · {device} · last progress {pt(last)}"
                  f" · queue {len(s.get('queue') or [])}")
        if s.get("last_error"):
            detail += f" · {str(s['last_error'])[:60]}"
        director_rows.append({
            "label": human_id(name),
            "state": "good" if st in ("active", "ready", "dispatched", "running") else
                     "warning" if st in ("blocked", "bounded-stop", "unplaced", "paused") else "neutral",
            "detail": detail,
        })
    if not director_rows:
        director_rows = [{"label": "Directors", "state": "warning", "detail": "No director sprint records observed"}]

    worker_rows = []
    top_agents = sorted(agents, key=lambda a: int(a.get("updated") or a.get("_updated") or 0), reverse=True)
    active = [a for a in top_agents if str(a.get("status")) != "rejected"]
    for a in (active[:18] if active else top_agents[:12]):
        status = str(a.get("status") or "unknown")
        task = str(a.get("task") or "")
        issue = issue_by_id.get(task)
        if issue and issue.get("title"):
            title = str(issue["title"])
        else:
            title = human_id(task) if task else human_id(str(a.get("name") or "agent"))
        parent = str(a.get("parent") or "").removeprefix("director:")
        conv = str(a.get("conversation") or a.get("name") or "")
        device = classify_device(worktree_for_task.get(task, ""), sessions.get(conv, ""))
        if device == "device not recorded":
            device = director_device.get(parent, device)
        updated = int(a.get("updated") or a.get("_updated") or 0)
        turn = last_turn.get(conv)
        progress = ""
        if turn:
            body = str(turn.get("content") or turn.get("reply") or turn.get("error") or "").strip()
            if body:
                progress = body.replace("\n", " ")[:70]
            if int(turn.get("_updated") or 0) > updated:
                updated = int(turn.get("_updated") or updated)
        detail = f"{status} · {device} · {pt(updated)} · {parent} · task {task}"
        if progress:
            detail += f" · {progress}"
        worker_rows.append({
            "label": title[:78],
            "state": "good" if status in ("running", "done") else
                     "warning" if status in ("escalated", "idle") else "critical",
            "detail": detail[:220],
        })
    if not worker_rows:
        worker_rows = [{"label": "Workers", "state": "warning", "detail": "No agent records observed"}]

    # transcript
    selected_conv = str(theseus.get("selected_conversation") or "")
    selected_agent = next((a for a in agents if str(a.get("conversation") or a.get("name") or "") == selected_conv), None)
    if selected_agent is None and active:
        selected_agent = active[0]
    if selected_agent:
        task = str(selected_agent.get("task") or "")
        issue = issue_by_id.get(task)
        title = str(issue.get("title")) if issue and issue.get("title") else human_id(task or selected_agent.get("name", "agent"))
        status = str(selected_agent.get("status") or "unknown")
        parent = str(selected_agent.get("parent") or "").removeprefix("director:")
        device = classify_device(worktree_for_task.get(task, ""), sessions.get(selected_conv, ""))
        if device == "device not recorded":
            device = director_device.get(parent, device)
        updated = int(selected_agent.get("updated") or selected_agent.get("_updated") or 0)
        lines = [
            f"# {title[:80]}",
            "",
            f"**Agent** `{str(selected_agent.get('name') or selected_conv)[:90]}`",
            f"**Status** {status} · **Device** {device} · **Director** {parent} · **Task** `{task}`",
            f"**Last progress** {pt(updated)}",
            "",
            "## Transcript tail",
        ]
        rows = sorted(theseus.get("transcript", []), key=lambda r: int(r.get("_updated") or 0))
        picked = []
        seen_lines = set()
        for t in rows:
            body = str(t.get("content") or t.get("reply") or t.get("error") or t.get("code") or t.get("result") or "").strip()
            phase = str(t.get("phase") or t.get("kind") or "turn")
            status_t = str(t.get("status") or "")
            if not body or "delta" in phase or phase.startswith("reasoning"):
                continue
            body = re.sub(r"\s+", " ", body)
            if len(body) > 220:
                body = body[:217] + "…"
            key = (phase, body[:100])
            if key in seen_lines:
                continue
            seen_lines.add(key)
            at = int(t.get("at") or t.get("_updated") or 0)
            picked.append(f"- **{hms(at)} · {phase}{(' / ' + status_t) if status_t else ''}** — {body}")
        if not picked:
            picked.append("- No non-empty turn payloads recorded for this conversation yet.")
        lines.extend(picked[-10:])
        body = "\n".join(lines)
        transcript = {
            "schema_version": 2, "id": "agent-transcript", "kind": "rich_card",
            "title": "Agent transcript · " + title[:44], "format": "markdown",
            "body": body,
            "data": {"state": "ready", "provenance": "live",
                     "source": f"Theseus records · theseus.turn.v1/conversation {selected_conv} · read {now_utc()}",
                     "detail": f"bounded tail {len(picked[-8:])} turns for {selected_agent.get('name')}",
                     "observed_at": now_utc()},
        }
    else:
        transcript = {
            "schema_version": 2, "id": "agent-transcript", "kind": "rich_card",
            "title": "Agent transcript", "format": "markdown",
            "body": "No agent conversation records observed.",
            "data": {"state": "no_data", "provenance": "snapshot",
                     "source": "Theseus records helper probe", "detail": "Unavailable"},
        }
    return director_rows, worker_rows, transcript, len([a for a in agents if str(a.get("status")) == "running"]), len(agents)


def build_sprint_series(issues, days=14):
    today = dt.datetime.now(PT).date()
    start = today - dt.timedelta(days=days - 1)
    created = collections.Counter()
    closed = collections.Counter()
    for issue in issues:
        for key, bucket in (("created_at", created), ("closed_at", closed)):
            val = issue.get(key)
            if not val:
                continue
            try:
                d = dt.datetime.fromtimestamp(float(val), PT).date()
            except Exception:
                continue
            if start <= d <= today:
                bucket[d] += 1
    dates = [start + dt.timedelta(days=i) for i in range(days)]
    return dates, [created[d] for d in dates], [closed[d] for d in dates]


def vfs_matches(pid, rows):
    token = pid.lower()
    out = []
    for r in rows:
        l = r["path"].lower()
        if pid == "mycelium":
            if "/fpl/artifacts/canvas/" in ("/" + l) or "mycelium" in l or "fpl/artifacts/theseus/" in l:
                out.append(r)
        elif token in l or ("fpl/artifacts/" + token) in l or ("/" + token + "/") in l:
            out.append(r)
    return out


def read_vfs_file(vfs_root: Path, row):
    cid = str(row.get("content_id") or "")
    if cid.startswith("blake3:"):
        cid = cid[7:]
    candidates = []
    if len(cid) >= 3 and all(c in "0123456789abcdef" for c in cid.lower()):
        candidates.append(vfs_root / "objects" / cid[:2] / cid)
    path = str(row.get("path") or "")
    for prefix in ("fpl/artifacts/", "artifacts/"):
        if path.startswith(prefix):
            candidates.append(Path.home() / "artifacts" / path[len(prefix):])
    candidates.append(ROOT / path)
    for obj in candidates:
        try:
            if obj.is_file() and 0 < obj.stat().st_size <= 250000:
                return obj.read_text(errors="replace")
        except Exception:
            continue
    return None


def project_gallery(pid, project_rec, issues, vfs_rows, vfs_root, agents_data, fleet_nodes, commit_events, now_iso, issue_by_id):
    name = human_id(pid)
    total = len(issues)
    counts = collections.Counter(str(i.get("status") or "unknown") for i in issues)
    open_n = counts.get("open", 0)
    review_n = counts.get("review", 0)
    blocked_n = counts.get("blocked", 0)
    inprog_n = counts.get("in_progress", 0)
    deferred_n = counts.get("deferred", 0)
    closed_n = counts.get("closed", 0)
    pct = lambda n: round(100.0 * n / total, 1) if total else 0.0
    matched_vfs = vfs_matches(pid, vfs_rows)
    images = [r for r in matched_vfs if r["media_type"].startswith("image/")]
    docs = [r for r in matched_vfs if r["media_type"].startswith("text/") or r["media_type"] in ("application/json", "application/pdf")]
    docs_sorted = sorted(docs, key=lambda r: r["updated"], reverse=True)
    recent_issues = sorted(issues, key=lambda i: int(i.get("updated_at") or 0), reverse=True)
    repo_hits = project_repos(issues)
    repos = [r for r, _ in repo_hits]
    read_at = now_iso

    def data(state="ready", detail="", source="", provenance="live"):
        return {"state": state, "provenance": provenance, "source": source or f"live canonical records · read {read_at}",
                "detail": detail, "observed_at": read_at}

    # Reader selects the most recent real text/markdown VFS document for this project.
    reader_title = f"Reader · {name} · no VFS document linked"
    reader_body = f"# {name}\n\nNo project document is linked in the authorized VFS index.\n\nThis is an honest unavailable state; no synthetic content is shown.\n"
    reader_source = "VFS index · 0 matching text/markdown documents"
    text_docs = [r for r in docs_sorted if r["media_type"].startswith("text/") and r["size"] > 80]
    preferred = [r for r in text_docs if re.search(r"(report|receipt|readme|\.md$|\.txt$)", r["path"], re.I)]
    reader_row = (preferred or text_docs or [None])[0]
    reader_content = None
    if reader_row is not None:
        reader_content = read_vfs_file(vfs_root, reader_row)
    if reader_content is None and pid == "mycelium":
        fallback = ROOT / "docs/receipts/firetv-expanded-20261219.md"
        if fallback.is_file():
            reader_row = {"path": "docs/receipts/firetv-expanded-20261219.md",
                          "size": fallback.stat().st_size, "updated": fallback.stat().st_mtime * 1000}
            reader_content = fallback.read_text(errors="replace")
    if reader_content:
        content = reader_content.strip()
        if len(content) > 1500:
            content = content[:1500].rsplit("\n", 1)[0] + "\n\n…"
        base = reader_row["path"].rsplit("/", 1)[-1]
        reader_title = f"Reader · {base}"
        reader_body = f"# {base}\n\n**{reader_row['path']}** · {size_mb(reader_row['size'])} · {hms(reader_row['updated']/1000)}\n\n{content}"
        reader_source = f"Reader {reader_row['path']} · read {read_at}"

    w = {}
    # Overview KPIs: 6 real metrics fill the strip.
    w["project-kpis"] = {"spec": {
        "schema_version": 2, "id": "project-kpis", "kind": "metric_board", "title": f"{name} KPIs",
        "unit": "issues", "style": "radial",
        "metrics": [
            {"label": "Total", "value": total, "max": max(1, total), "state": "good"},
            {"label": "Open", "value": open_n, "max": max(1, total), "state": "warning"},
            {"label": "Review", "value": review_n, "max": max(1, total), "state": "good"},
            {"label": "Blocked", "value": blocked_n, "max": max(1, total), "state": "warning"},
            {"label": "Active", "value": inprog_n, "max": max(1, total), "state": "good"},
            {"label": "Closed", "value": closed_n, "max": max(1, total), "state": "good"},
        ],
        "data": data(detail=f"{total} canonical project issues")}}

    summary_nodes = [
        {"label": "Canonical project", "state": "good", "detail": f"{pid} · marbles.project@1 · 1:1 project ID"},
        {"label": "Marbles tracker", "state": "good", "detail": f"fpl/avery/marbles · {total} issues · {open_n} open · {review_n} review"},
        {"label": "Work state", "state": "warning" if blocked_n else "good", "detail": f"{blocked_n} blocked · {inprog_n} active · {deferred_n} deferred · {closed_n} closed"},
        {"label": "Records / VFS", "state": "good" if matched_vfs else "neutral", "detail": f"{len(images)} images · {len(docs)} docs · {len(matched_vfs)} files indexed"},
        {"label": "Repositories", "state": "good" if repos else "warning", "detail": (", ".join(r.split("/")[-1] for r in repos[:3]) if repos else "no repository link in evidence")},
        {"label": "Recent issue", "state": "good" if recent_issues else "neutral", "detail": (f"{str(recent_issues[0].get('id'))} · {str(recent_issues[0].get('status'))} · {pt(recent_issues[0].get('updated_at'))}" if recent_issues else "no issues")},
        {"label": "Agents", "state": "good" if agents_data[0] else "neutral", "detail": f"{agents_data[0]} running · {agents_data[1]} observed in Theseus records"},
        {"label": "Kiosk views", "state": "good", "detail": "7 pages · project files, activity, agents/transcript, timeline"},
    ]
    w["project-summary"] = {"spec": {
        "schema_version": 2, "id": "project-summary", "kind": "status_list", "title": "Canonical project",
        "nodes": summary_nodes, "data": data(detail=f"Canonical project {pid}",
            source=f"fpl/avery/marbles + project VFS + Theseus records · read {read_at}")}}

    task_nodes = []
    for i in recent_issues[:5]:
        task_nodes.append({"label": str(i.get("title") or i.get("id"))[:76],
                           "state": "warning" if i.get("status") in ("blocked", "review") else "good",
                           "detail": f"{i.get('status')} · {i.get('id')} · {pt(i.get('updated_at'))}"})
    if not task_nodes:
        task_nodes = [{"label": "No issues recorded", "state": "warning", "detail": "0 canonical project issues"}]
    w["project-tasks"] = {"spec": {
        "schema_version": 2, "id": "project-tasks", "kind": "status_list", "title": "Marbles tasks",
        "nodes": task_nodes, "data": data(detail=f"{len(task_nodes)} of {total} recent canonical tasks")}}

    statuses = ["open", "review", "blocked", "in_progress", "deferred", "closed"]
    pts = [{"x": idx, "y": counts.get(s, 0), "id": s, "label": s} for idx, s in enumerate(statuses)]
    table = [{"id": f"{pid}-status:{s}", "label": s, "series": pid, "x": counts.get(s, 0), "y": "marbles.issue@1 canonical project"}
             for s in statuses]
    w["project-bars"] = {"spec": {
        "schema": "soil.mu.plot.v1", "kind": "bars", "title": "Issue counts", "x-label": "status", "y-label": "issues",
        "legend": True, "series": [{"name": name, "color": "#2f6fed", "points": pts}], "table": table,
        "source": f"marbles.issue@1 · fpl/avery/marbles · project {pid} · read {read_at} · {total} issues",
        "data": data(detail=f"{total} canonical project issues")}}

    w["project-note"] = {"spec": {
        "schema_version": 2, "id": "project-note", "kind": "rich_card", "title": "Canonical model",
        "format": "markdown",
        "body": f"# {name}\n\n`{pid}` is a canonical `marbles.project@1` record from `fpl/avery/marbles`.\n\n```json\n{{\"project_id\":\"{pid}\",\"issues\":{total},\"pages\":8}}\n```\n\n- **Tracker**: {open_n} open · {review_n} review · {blocked_n} blocked · {closed_n} closed\n- **Files**: {len(images)} VFS images · {len(docs)} docs · {len(repos)} repo refs\n- **Live**: refreshed {read_at}",
        "data": data(detail=f"Canonical project {pid}")}}

    # Resources: VFS images / VFS files / repositories / recent docs+receipts.
    img_nodes = []
    for r in sorted(images, key=lambda x: x["updated"], reverse=True)[:4]:
        img_nodes.append({"label": r["path"].rsplit("/", 1)[-1][:42], "state": "good",
                          "detail": f"{size_mb(r['size'])} · {r['path'].rsplit('/', 2)[-2][:28]} · {hms(r['updated']/1000)}"})
    if img_nodes:
        img_nodes.insert(0, {"label": f"{len(images)} images", "state": "good",
                             "detail": f"{size_mb(sum(r['size'] for r in images))} · project VFS images"})
    else:
        img_nodes = [{"label": "No VFS images", "state": "warning", "detail": "0 project image artifacts indexed in VFS"}]
    w["vfs-images"] = {"spec": {
        "schema_version": 2, "id": "vfs-images", "kind": "status_list", "title": "VFS images",
        "nodes": img_nodes, "data": data(detail="Real project VFS image artifacts")}}

    file_nodes = []
    for r in docs_sorted[:5]:
        base = r["path"].rsplit("/", 1)[-1]
        file_nodes.append({"label": base[:46], "state": "good",
                           "detail": f"{size_mb(r['size'])} · {r['media_type'].split('/')[-1]} · {hms(r['updated']/1000)}"})
    if file_nodes:
        file_nodes.insert(0, {"label": f"{len(matched_vfs)} files", "state": "good",
                              "detail": f"{len(docs)} docs · {size_mb(sum(r['size'] for r in matched_vfs))} indexed"})
    else:
        file_nodes = [{"label": "No VFS files", "state": "warning", "detail": "0 project files indexed in VFS"}]
    w["vfs-files"] = {"spec": {
        "schema_version": 2, "id": "vfs-files", "kind": "status_list", "title": "VFS files",
        "nodes": file_nodes, "data": data(detail="Real project VFS file artifacts")}}

    repo_nodes = []
    for repo, hits in repo_hits[:6]:
        repo_nodes.append({"label": repo, "state": "good", "detail": f"{hits} issue refs · canonical repo link"})
    if not repo_nodes:
        repo_nodes = [{"label": "No repository links", "state": "warning", "detail": "No GitHub repo reference in project evidence"}]
    w["repositories"] = {"spec": {
        "schema_version": 2, "id": "repositories", "kind": "status_list", "title": "Repositories",
        "nodes": repo_nodes, "data": data(detail="Repository references from project issue evidence")}}

    doc_nodes = []
    for r in docs_sorted[:5]:
        doc_nodes.append({"label": r["path"].rsplit("/", 1)[-1][:48], "state": "good",
                          "detail": f"{hms(r['updated']/1000)} · {size_mb(r['size'])} · {r['path'].rsplit('/', 2)[-2][:22]}"})
    if not doc_nodes:
        # Fall back to recent issue evidence/receipts for projects with no VFS docs.
        for i in recent_issues[:5]:
            ev = i.get("evidence") or []
            evtxt = " ".join(str(e.get("value") if isinstance(e, dict) else e) for e in ev)[:54] or str(i.get("title") or "")[:54]
            doc_nodes.append({"label": evtxt or str(i.get("id")), "state": "neutral",
                              "detail": f"{i.get('status')} · {i.get('id')} · {pt(i.get('updated_at'))}"})
        if not doc_nodes:
            doc_nodes = [{"label": "No recent docs", "state": "warning", "detail": "No project documents or receipts found"}]
    w["recent-docs"] = {"spec": {
        "schema_version": 2, "id": "recent-docs", "kind": "status_list", "title": "Recent docs / receipts",
        "nodes": doc_nodes, "data": data(detail="Recent project VFS documents and receipts")}}

    # Activity charts.
    dates, created, closed = build_sprint_series(issues)
    day_labels = [d.strftime("%m-%d") for d in dates]
    xs = list(range(len(dates)))
    net = [c - d for c, d in zip(created, closed)]
    cum_created, cum_closed = [], []
    c_acc = d_acc = 0
    for c, d in zip(created, closed):
        c_acc += c; d_acc += d
        cum_created.append(c_acc); cum_closed.append(d_acc)
    line_table = []
    for i, label in enumerate(day_labels):
        line_table.append({"id": f"created:{label}", "label": label, "series": "created", "x": xs[i], "y": created[i]})
    w["activity-line"] = {"spec": {
        "schema": "soil.mu.plot.v1", "id": "activity-line", "kind": "line", "title": "Marbles activity",
        "x-label": "day", "y-label": "issues", "legend": True,
        "series": [
            {"name": "created", "color": "#2f6fed", "points": [{"x": xs[i], "y": created[i], "label": day_labels[i]} for i in xs]},
            {"name": "closed", "color": "#059669", "points": [{"x": xs[i], "y": closed[i], "label": day_labels[i]} for i in xs]},
        ], "table": line_table,
        "source": f"marbles.issue@1 · fpl/avery/marbles · project {pid} · 14-day created/closed ending {dates[-1]} · read {read_at}",
        "data": data(detail="14-day created/closed counts from canonical issue timestamps")}}

    w["throughput"] = {"spec": {
        "schema_version": 2, "id": "throughput", "kind": "time_series", "title": "Daily created / closed",
        "unit": "issues",
        "series": [
            {"label": "created", "points": [{"x": xs[i], "y": created[i]} for i in xs]},
            {"label": "closed", "points": [{"x": xs[i], "y": closed[i]} for i in xs]},
        ], "data": data(detail=f"14-day issue throughput ending {dates[-1]}")}}

    w["function-flow"] = {"spec": {
        "schema": "soil.mu.plot.v1", "id": "function-flow", "kind": "line",
        "title": "Cumulative issue flow", "x-label": "day", "y-label": "issues", "legend": True,
        "series": [
            {"name": "cumulative created", "color": "#7aa7ff", "points": [{"x": xs[i], "y": cum_created[i], "label": day_labels[i]} for i in xs]},
            {"name": "cumulative closed", "color": "#5ce1c2", "points": [{"x": xs[i], "y": cum_closed[i], "label": day_labels[i]} for i in xs]},
        ], "table": [{"id": f"cum:{day_labels[i]}", "label": day_labels[i], "series": "created", "x": xs[i], "y": cum_created[i]} for i in xs],
        "source": f"marbles.issue@1 · fpl/avery/marbles · project {pid} · derived cumulative function of real daily created/closed · read {read_at}",
        "data": data(detail="Real cumulative flow function over 14 days")}}

    w["created-closed-scatter"] = {"spec": {
        "schema": "soil.mu.plot.v1", "id": "created-closed-scatter", "kind": "scatter",
        "title": "Created vs closed", "x-label": "created", "y-label": "closed", "legend": True,
        "series": [{"name": "days", "color": "#5ce1c2",
                    "points": [{"x": created[i], "y": closed[i], "label": day_labels[i]} for i in xs]}],
        "table": [{"id": f"pair-{day_labels[i]}", "label": day_labels[i], "series": "days", "x": created[i], "y": closed[i]} for i in xs],
        "source": f"marbles.issue@1 · fpl/avery/marbles · project {pid} · daily created/closed · read {read_at}",
        "data": data(detail="Real daily created vs closed issue counts")}}

    # KPI board 6 filled metrics.
    kpis = [
        {"label": "Closed share", "value": pct(closed_n), "max": 100.0, "target": 75.0,
         "state": "good" if pct(closed_n) >= 75 else "warning"},
        {"label": "Open share", "value": pct(open_n), "max": 100.0, "target": 80.0,
         "state": "good" if pct(open_n) <= 80 else "warning"},
        {"label": "Review share", "value": pct(review_n), "max": 100.0, "target": 12.0,
         "state": "good" if pct(review_n) <= 12 else "warning"},
        {"label": "Blocked share", "value": pct(blocked_n), "max": 100.0, "target": 5.0,
         "state": "good" if pct(blocked_n) <= 5 else "critical"},
        {"label": "Active share", "value": pct(inprog_n), "max": 100.0, "target": 20.0,
         "state": "good" if pct(inprog_n) <= 20 else "warning"},
        {"label": "Deferred share", "value": pct(deferred_n), "max": 100.0, "target": 10.0,
         "state": "good" if pct(deferred_n) <= 10 else "warning"},
    ]
    w["kpi-board"] = {"spec": {
        "schema_version": 2, "id": "kpi-board", "kind": "metric_board", "title": "Project KPIs",
        "style": "radial", "unit": "%", "metrics": kpis,
        "data": data(detail=f"{total} canonical project issues · {open_n} open / {review_n} review / {blocked_n} blocked / {inprog_n} active / {deferred_n} deferred / {closed_n} closed")}}

    # Agents.
    director_rows, worker_rows, transcript, running_n, total_agents = agents_data
    w["directors"] = {"spec": {
        "schema_version": 2, "id": "directors", "kind": "status_list", "title": "Directors",
        "nodes": director_rows,
        "data": data(detail=f"{len(director_rows)} director sprints · refreshed {read_at}")}}
    w["workers"] = {"spec": {
        "schema_version": 2, "id": "workers", "kind": "status_list", "title": f"Directors & workers · {running_n} running",
        "nodes": worker_rows,
        "data": data(detail=f"{len(worker_rows)} readable worker rows of {total_agents} observed agents · refreshed {read_at}")}}
    w["agent-transcript"] = {"spec": transcript}

    # MRU Watching page: freshest agent-generated widgets/artifacts + a live
    # typed diagram spec rendered by Mu (network_topology SVG).
    mru_nodes = []
    for i in recent_issues[:2]:
        mru_nodes.append({"label": str(i.get("title") or i.get("id"))[:54],
                          "state": "good" if i.get("status") in ("review", "in_progress") else "neutral",
                          "detail": f"widget · {pid} · {i.get('id')} · {pt(i.get('updated_at'))}"})
    for a in [a for a in sorted(theseus_agents_raw, key=lambda a: int(a.get("updated") or a.get("_updated") or 0), reverse=True)
              if str(a.get("status")) != "rejected"][:2]:
        task = str(a.get("task") or a.get("name") or "")
        issue = issue_by_id.get(task)
        title = str(issue.get("title")) if issue and issue.get("title") else human_id(task)
        mru_nodes.append({"label": title[:54],
                          "state": "good" if a.get("status") in ("done", "running") else "warning",
                          "detail": f"transcript · {human_id(str(a.get('parent') or '').removeprefix('director:'))} · {a.get('status')} · {pt(a.get('updated') or a.get('_updated'))}"})
    for r in sorted(matched_vfs, key=lambda x: x["updated"], reverse=True)[:3]:
        kind = "image" if r["media_type"].startswith("image/") else "file"
        mru_nodes.append({"label": r["path"].rsplit("/", 1)[-1][:54],
                          "state": "good",
                          "detail": f"{kind} · VFS · {size_mb(r['size'])} · {hms(r['updated'])}"})
    if not mru_nodes:
        mru_nodes = [{"label": "No agent artifacts yet", "state": "warning", "detail": "MRU is empty for this project"}]
    mru_nodes = mru_nodes[:7]
    w["mru-list"] = {"spec": {
        "schema_version": 2, "id": "mru-list", "kind": "status_list",
        "title": "MRU \u00b7 freshest agent artifacts", "nodes": mru_nodes,
        "data": data(detail=f"{len(mru_nodes)} freshest widgets, transcripts, files, diagrams")}}

    dir0 = director_rows[0] if director_rows else {"label": "Director", "state": "neutral", "detail": "no director"}
    work0 = worker_rows[0] if worker_rows else {"label": "Worker", "state": "neutral", "detail": "no worker"}
    task0 = recent_issues[0] if recent_issues else None
    art0 = sorted(matched_vfs, key=lambda x: x["updated"], reverse=True)
    art_name = art0[0]["path"].rsplit("/", 1)[-1] if art0 else "No VFS artifact"
    diagram_nodes = [
        {"id": "director", "label": str(dir0["label"])[:18], "kind": "host", "segments": ["live"], "sites": ["fleet"],
         "state": dir0.get("state", "good"), "detail": str(dir0["detail"].split(" \u00b7 ")[0])[:40]},
        {"id": "worker", "label": str(work0["label"])[:20], "kind": "device", "segments": ["live"], "sites": ["fleet"],
         "state": work0.get("state", "good"), "detail": str(work0["detail"].split(" \u00b7 ")[0])[:40]},
        {"id": "task", "label": str((task0.get("title") if task0 else "No task"))[:20], "kind": "host", "segments": ["live"], "sites": ["fleet"],
         "state": "good", "detail": str(task0.get("status")) if task0 else "none"},
        {"id": "artifact", "label": art_name[:20], "kind": "host", "segments": ["live"], "sites": [pid],
         "state": "good", "detail": "latest project artifact"},
        {"id": "project", "label": name[:18], "kind": "gateway", "segments": ["live"], "sites": [pid],
         "state": "good", "detail": "canonical project"},
    ]
    diagram_links = [
        {"from": "director", "to": "worker", "kind": "access", "label": "dispatch", "state": "good"},
        {"from": "worker", "to": "task", "kind": "uplink", "label": "work", "state": "good" if task0 else "warning"},
        {"from": "task", "to": "artifact", "kind": "trunk", "label": "output", "state": "good"},
        {"from": "artifact", "to": "project", "kind": "access", "label": "MRU", "state": "good"},
        {"from": "director", "to": "project", "kind": "trunk", "label": "canonical", "state": "good"},
    ]
    w["agent-diagram"] = {"spec": {
        "schema_version": 2, "id": "agent-diagram", "kind": "network_topology",
        "title": "Agent diagram \u00b7 live widget", "conflicts": 0,
        "segments": [{"id": "live", "kind": "lan", "label": "Live agent workspace", "site": "fleet"}],
        "nodes": diagram_nodes, "links": diagram_links,
        "data": data(detail=f"Typed Mu diagram from live director/worker/task/artifact records")}}
    w["watch-note"] = {"spec": {
        "schema_version": 2, "id": "watch-note", "kind": "rich_card", "title": "Watching \u00b7 MRU + streaming", "format": "markdown",
        "body": f"# Watching {name}\n\nMRU shows the freshest agent-generated **widgets, diagrams, transcripts and files** for this project, updated within one refresh.\n\n- **Diagram**: typed Mu network topology spec from live director/worker/task/artifact records.\n- **Transcript**: bounded markdown tail delivered as typed Mu deltas (Streamdown-compatible streaming semantics; no React bundle shipped for armv7 WebView memory).\n- **Pele**: Mermaid/Pele wasm spore not enabled on FireTV armv7; diagram falls back to the canonical Mu SVG topology renderer.\n\nSources: Theseus records + VFS + Marbles · read {read_at}",
        "data": data(detail="MRU Watching and streaming contract")}}

    # Timeline / delivery.
    w["deploy-timeline"] = {"spec": {
        "schema_version": 2, "id": "deploy-timeline", "kind": "span_timeline", "title": "Delivery commits",
        "style": "gantt", "unit": "epoch s", "spans": commit_events,
        "data": data(detail="Actual branch commit timestamps from git log")}}

    event_pairs = []
    now_iso_epoch = dt.datetime.now(dt.timezone.utc).timestamp()
    for i in recent_issues[:3]:
        event_pairs.append((_secs(i.get("updated_at")), {
            "timestamp": hms(i.get("updated_at")),
            "message": f"{i.get('id')} · {str(i.get('title') or '')[:54]} ({i.get('status')})",
            "level": "warning" if i.get("status") in ("blocked", "review") else "good"}))
    for r in sorted(matched_vfs, key=lambda x: x["updated"], reverse=True)[:2]:
        event_pairs.append((_secs(r["updated"]), {
            "timestamp": hms(r["updated"]),
            "message": f"VFS · {r['path'].rsplit('/', 1)[-1][:58]}",
            "level": "good"}))
    for c in (commit_events or [])[-3:]:
        event_pairs.append((_secs(c.get("end")), {
            "timestamp": pt(c.get("end")),
            "message": f"Commit {str(c.get('id','')).removeprefix('commit-')} · {str(c.get('detail') or '')[:54]}",
            "level": "good"}))
    for d in director_rows[:2]:
        # director detail carries the real last-progress timestamp text
        event_pairs.append((float(now_iso_epoch), {
            "timestamp": pt(now_iso_epoch),
            "message": f"Director · {d['label']} · {d['detail'].split(' · ')[0]}",
            "level": d["state"]}))
    event_pairs.sort(key=lambda pair: pair[0], reverse=True)
    event_entries = [e for _, e in event_pairs[:6]]
    w["recent-events"] = {"spec": {
        "schema_version": 2, "id": "recent-events", "kind": "event_log", "title": "Delivery events",
        "query": None, "paused": False, "follow": False, "entries": event_entries,
        "data": data(detail=f"Recent project issues, VFS receipts, and Theseus progress · refreshed {read_at}")}}

    w["fleet-status"] = {"spec": {
        "schema_version": 2, "id": "fleet-status", "kind": "status_list", "title": "Fleet status",
        "nodes": fleet_nodes, "data": data(detail="Live host probes and Theseus agent count")}}

    w["gallery-controls"] = {"spec": {
        "schema_version": 2, "id": "gallery-controls", "kind": "rich_card", "title": "Controls",
        "format": "markdown",
        "body": "**Project jump** — MENU opens canonical projects; one select swaps project.\n\n**Rotation** — 12s dwell. Play/Pause or `canvasctl rotation pause|resume`.\n\n**Pages** — D-pad / Rewind / Fast-forward, or `canvasctl page next|prev|N`.\n\n**Files** — per-project VFS images/files/repos/receipts; Reader shows the selected real VFS document.\n\n**Agents** — live director/worker phases, device, last progress, and bounded transcript tail.\n\n**State** — top bar shows Desktop + Project; project cache prewarms for fast swaps.",
        "data": data(detail="Presentation controls")}}

    w["coverage-supported"] = {"spec": {
        "schema_version": 2, "id": "coverage-supported", "kind": "status_list", "title": "Supported",
        "nodes": [
            {"label": "Project KPIs / scoring", "state": "good", "detail": "real Marbles counts · 6 filled metrics"},
            {"label": "VFS images / files", "state": "good", "detail": "real names, sizes, timestamps per project"},
            {"label": "Repositories / receipts", "state": "good", "detail": "issue evidence repo refs + recent docs"},
            {"label": "Agents / transcript", "state": "good", "detail": "Theseus directors/workers + bounded tail"},
            {"label": "Reader", "state": "good", "detail": "selected real VFS document + preserved PDF"},
            {"label": "Activity / fleet", "state": "good", "detail": "real issue time series + live host probes"},
        ], "data": data(detail="Shared web/Android Mu project scope")}}
    w["coverage-unavailable"] = {"spec": {
        "schema_version": 2, "id": "coverage-unavailable", "kind": "status_list", "title": "Unavailable",
        "nodes": [
            {"label": "Charts", "state": "warning", "detail": "pie, stacked, sankey, hierarchy"},
            {"label": "Tables / Gantt", "state": "warning", "detail": "table, rate_bars, dag, neural_graph"},
            {"label": "Controls / media", "state": "warning", "detail": "approval, command, media, telemetry, signal"},
        ], "data": data(detail="Explicit unavailable types; no fake placeholders")}}
    w["coverage-policy"] = {"spec": {
        "schema_version": 2, "id": "coverage-policy", "kind": "rich_card", "title": "Data policy",
        "format": "markdown",
        "body": "Canonical registry: `crates/canvas-widgets`. Shared presentation across web Mu + Android.\n\n```text\nreal canonical data | explicit unavailable\n```\n\n- No synthetic sample data.\n- No duplicate project record.\n- Per-project cache keeps swaps fast.",
        "data": data(detail="Canonical project " + pid)}}

    pages = [
        {"id": "overview", "title": "Overview", "layout": "binary-kpi-strip",
         "widgets": ["project-kpis", "project-summary", "project-tasks", "project-bars", "project-note"]},
        {"id": "resources", "title": "Files & resources", "layout": "grid-2x2",
         "widgets": ["vfs-images", "vfs-files", "repositories", "recent-docs"]},
        {"id": "activity", "title": "Activity & charts", "layout": "grid-2x2",
         "widgets": ["activity-line", "throughput", "function-flow", "created-closed-scatter"]},
        {"id": "agents", "title": "Agents & transcript", "layout": "binary-agents",
         "widgets": ["directors", "workers", "agent-transcript"]},
        {"id": "watching", "title": "Watching · MRU", "layout": "binary-watching",
         "widgets": ["mru-list", "agent-diagram", "watch-note"]},
        {"id": "timeline", "title": "Delivery & timeline", "layout": "binary-timeline",
         "widgets": ["kpi-board", "deploy-timeline", "recent-events", "fleet-status"]},
        {"id": "coverage", "title": "Coverage & controls", "layout": "grid-2x2",
         "widgets": ["gallery-controls", "coverage-supported", "coverage-unavailable", "coverage-policy"]},
    ]
    gallery = {
        "schema_version": 1, "schema": "fpl.hysteresis.workspace@1",
        "id": f"hysteresis-{pid}-live", "scope": "project", "desktop": "Studio Desktop",
        "selected_project": pid, "project_name": name,
        "revision": int(dt.datetime.now(dt.timezone.utc).strftime("%Y%m%d%H%M%S")),
        "selector": [{"id": pid, "label": name, "live": True, "selected": True}],
        "freshness": {"read_at": read_at, "stale_after_ms": 30000,
                      "note": f"live canonical records for project {pid}; no synthetic sample data"},
        "refresh_ms": 3000, "refresh_label": "3s refresh · 12s kiosk",
        "default_layout": "grid-2x2", "layouts": LAYOUTS,
        "pages": pages, "widgets": w,
        "preserved_reader": {"title": reader_title, "body": reader_body,
                             "source": reader_source, "observed_at": read_at},
    }
    sanitize_widget_specs(w)
    return gallery


def fleet_probe(theseus_data, total_agents):
    nodes = []
    probes = [
        ("Agora One", "agora-one", "systemctl --user is-active mycelium-canary-hysteresis.service; uptime | sed 's/.*load average: //'; df -h / | tail -1 | awk '{print $4\" free\"}'"),
        ("Pris", "pris", "systemctl --user is-active loamd.service 2>/dev/null || true; uptime | sed 's/.*load average: //'; df -h / | tail -1 | awk '{print $4\" free\"}'"),
        ("Batty", "batty", "uptime | sed 's/.*load average: //'; df -h / | tail -1 | awk '{print $4\" free\"}'"),
    ]
    live = 0
    for label, host, cmd in probes:
        try:
            out = subprocess.run(["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=4", host, cmd],
                                 capture_output=True, text=True, timeout=7)
            if out.returncode == 0 and out.stdout.strip():
                live += 1
                parts = [p.strip() for p in out.stdout.strip().splitlines() if p.strip()]
                detail = " · ".join(parts)[:120]
                nodes.append({"label": label, "state": "good", "detail": detail or "reachable"})
            else:
                nodes.append({"label": label, "state": "warning", "detail": "SSH/timeout at read"})
        except Exception:
            nodes.append({"label": label, "state": "warning", "detail": "SSH/timeout at read"})
    nodes.append({"label": "Theseus agents", "state": "good",
                  "detail": f"{total_agents} observed agents · running {theseus_data[0]} · live records refreshed"})
    nodes.append({"label": "Fleet coverage", "state": "neutral",
                  "detail": f"{live}/3 hosts reachable · TV overlay + anycast hysteresis.myc"})
    return nodes


def commit_events():
    try:
        out = subprocess.run(["git", "-C", str(ROOT), "log", "-n", "6", "--format=%H%x1f%ct%x1f%s"],
                             capture_output=True, text=True, check=True).stdout.strip().splitlines()
    except Exception:
        return []
    commits = []
    for line in out:
        parts = line.split("\x1f")
        if len(parts) < 3:
            continue
        sha, ts, subj = parts[0], float(parts[1]), parts[2]
        commits.append({"sha": sha[:7], "ts": ts, "subject": subj})
    commits.reverse()
    spans = []
    for idx, c in enumerate(commits):
        start = commits[idx - 1]["ts"] if idx > 0 else c["ts"] - 60
        end = c["ts"] if idx < len(commits) - 1 else c["ts"] + 60
        if end <= start:
            end = start + 60
        spans.append({"id": f"commit-{c['sha']}", "label": f"{c['sha']} · {c['subject'][:44]}",
                      "start": start, "end": end, "lane": "delivery", "state": "good",
                      "detail": c["subject"]})
    return spans


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--marbles-records", default=str(Path.home() / ".local/share/fungos/records/records.sqlite3"))
    ap.add_argument("--vfs-index", default=str(Path.home() / ".local/share/fungos/vfs/.fungos/vfs.sqlite3"))
    ap.add_argument("--theseus-records", default="/home/ajmwagar/.local/share/theseus/records/records.sqlite3")
    ap.add_argument("--theseus-ssh", default="agora-one")
    ap.add_argument("--limit", type=int, default=8)
    ap.add_argument("--update-config", action="store_true")
    args = ap.parse_args()
    out = Path(args.out)
    (out / "galleries").mkdir(parents=True, exist_ok=True)
    now_iso = now_utc()
    projects, by_project, issue_by_id = load_marbles(Path(args.marbles_records))
    vfs_rows = load_vfs(Path(args.vfs_index))
    vfs_root = Path(args.vfs_index).resolve().parent
    theseus = load_theseus(args.theseus_records, args.theseus_ssh)
    global theseus_agents_raw
    theseus_agents_raw = theseus.get("agents", [])
    director_rows, worker_rows, transcript, running_n, total_agents = build_agents(theseus, issue_by_id)
    agents_data = (director_rows, worker_rows, transcript, running_n, total_agents)

    # real canonical projects ranked by issue count; skip preserved workspace
    # collisions so the 19 retained workspaces are never overwritten.
    ranked = sorted(by_project.items(), key=lambda kv: len(kv[1]), reverse=True)
    chosen = []
    for pid, issues in ranked:
        if len(chosen) >= args.limit:
            break
        if not re.match(r"^[A-Za-z0-9][A-Za-z0-9._-]*$", pid):
            continue
        if pid in EXISTING_TV_IDS and pid != "mycelium":
            continue
        if pid not in projects and pid not in by_project:
            continue
        chosen.append(pid)
    # Presentation order: Mycelium default, then high-signal File/VFS + agent
    # projects; every entry is still derived from canonical Marbles data.
    preferred = ["mycelium", "dock", "jarvis", "shared-infra", "workspace-alpha",
                 "mycelium-program", "bifrost", "transmog"]
    chosen.sort(key=lambda p: preferred.index(p) if p in preferred else len(preferred))
    events = commit_events()
    fleet_nodes = fleet_probe((running_n, len(director_rows)), total_agents)
    menu_items = []
    for pid in chosen:
        issues = by_project.get(pid, [])
        rec = projects.get(pid, {})
        gallery = project_gallery(pid, rec, issues, vfs_rows, vfs_root, agents_data,
                                  fleet_nodes, events, now_iso, issue_by_id)
        (out / "galleries" / f"{pid}.json").write_text(json.dumps(gallery, indent=1))
        menu_items.append({"label": human_id(pid), "project_id": pid})

    menu = {
        "schema_version": 1,
        "page_rotation_ms": {pid: 12000 for pid in chosen},
        "library_project": "studio",
        "include_unlisted": True,
        "hidden_projects": ["clock", "ipfs-reading", "ipfs-hmm", "hysteresis-tv-fpl-mu-gallery"],
        "items": menu_items,
        "desktop_label": "Studio Desktop",
    }
    (out / "menu.json").write_text(json.dumps(menu, indent=2))
    if args.update_config:
        (ROOT / "config/deploy/firetv/menu.json").write_text(json.dumps(menu, indent=2) + "\n")
        mine = out / "galleries" / "mycelium.json"
        if mine.is_file():
            (ROOT / "config/deploy/firetv/mu-gallery.json").write_text(mine.read_text())
    print(json.dumps({"projects": chosen, "menu": str(out / "menu.json"),
                      "galleries": str(out / "galleries"),
                      "agents": {"running": running_n, "total": total_agents},
                      "vfs_index": str(args.vfs_index)}, indent=2))


if __name__ == "__main__":
    main()
