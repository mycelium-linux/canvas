#!/usr/bin/env python3
"""Live GitHub events for the Canvas TV feed. No fixtures.

Primary source (verified 2026-12-20 23:xx PT): `gh` on pris
(~/.local/bin/gh, logged in as ajmwagar, scopes repo/read:org) reached
over tailnet SSH from the Muse sandbox. One SSH call runs three
authenticated REST reads:
  users/ajmwagar/events           (Avery's own activity, incl. private)
  users/ajmwagar/received_events  (watched/followed activity; WatchEvents)
  notifications?all=true          (private notifications)
Rate limit there is 5000/hr, so polling every minute is fine.

Fallback if SSH/pris is unreachable: unauthenticated public API from
wherever this runs (events/public + received_events/public only;
notifications and subscriptions return 401 without auth, and the
unauthenticated limit is 60/hr per IP, so poll >= 1/min and expect
public repos only).

Other sources checked 2026-12-20: FPL MCP (397 tools) has no
github/git tool; sandbox gh is unauthenticated; batty has no gh;
Studio gh (/opt/homebrew/bin/gh) token is invalid; agora SSH closed
twice (proxy "Connection closed by UNKNOWN port 65535"); Geode
profile edgerunner-github exists on pris but was not needed since
pris gh is already authenticated -- no secret was read or printed.
Local ~/workspace git clones are stale snapshots (newest checked:
land-1220/fungos-vfs 2026-12-20) and are not used.

Output: JSON list on stdout, newest first:
  [{timestamp (ISO 8601 UTC), actor, action, repo,
    kind: commit|pr|notification|watch}]
Source/fallback notes go to stderr. Usage: github_events.py [limit]
"""
import json
import os
import subprocess
import sys
import urllib.request

USER = "ajmwagar"
PRIS = "ajmwagar@pris.tail5ba253.ts.net"
SEP = "\n@@@GH_SECTION@@@\n"


def normalize_event(e):
    """GitHub event -> feed row, or None for kinds outside the schema."""
    t, p = e.get("type"), e.get("payload") or {}
    actor = (e.get("actor") or {}).get("login", "?")
    repo = (e.get("repo") or {}).get("name", "?")
    ts = e.get("created_at")
    if t == "PushEvent":
        branch = (p.get("ref") or "").removeprefix("refs/heads/")
        head = (p.get("head") or "")[:7]
        return dict(timestamp=ts, actor=actor, repo=repo, kind="commit",
                    action=f"pushed to {branch}" + (f" ({head})" if head else ""))
    if t in ("PullRequestEvent", "PullRequestReviewEvent",
             "PullRequestReviewCommentEvent"):
        if p.get("action") in ("labeled", "unlabeled", "assigned", "unassigned",
                               "review_requested", "review_request_removed",
                               "synchronize", "edited", "converted_to_draft",
                               "ready_for_review"):
            return None  # label/assignment spam drowns the feed
        num = p.get("number") or (p.get("pull_request") or {}).get("number")
        verb = {"opened": "opened", "closed": "closed", "reopened": "reopened",
                "created": "reviewed/commented on"}.get(p.get("action"), p.get("action") or "updated")
        return dict(timestamp=ts, actor=actor, repo=repo, kind="pr",
                    action=f"{verb} PR #{num}" if num else f"{verb} a PR")
    if t == "WatchEvent":
        return dict(timestamp=ts, actor=actor, repo=repo, kind="watch",
                    action="starred/watched")
    return None  # Create/Release/Issue/Member/...: outside kind schema


def normalize_notification(n):
    subj = n.get("subject") or {}
    repo = (n.get("repository") or {}).get("full_name", "?")
    return dict(timestamp=n.get("updated_at"),
                actor=repo.split("/")[0],
                repo=repo, kind="notification",
                action=f"{subj.get('type', 'Notification')}: "
                       f"{subj.get('title', '')} ({n.get('reason', '')})")


def merge(event_lists, notifications, limit):
    rows, seen = [], set()
    for lst in event_lists:
        for e in lst or []:
            if e.get("id") in seen:
                continue
            seen.add(e.get("id"))
            row = normalize_event(e)
            if row:
                rows.append(row)
    for n in notifications or []:
        rows.append(normalize_notification(n))
    seen_rows, uniq = set(), []
    for r in rows:
        key = (r["timestamp"], r["actor"], r["action"], r["repo"], r["kind"])
        if r["timestamp"] and key not in seen_rows:
            seen_rows.add(key); uniq.append(r)
    rows = uniq
    rows.sort(key=lambda r: r["timestamp"], reverse=True)
    return rows[:limit]


def fetch_via_pris(limit):
    per = 100
    remote = (
        "GH=~/.local/bin/gh; "
        f"$GH api 'users/{USER}/events?per_page={per}'; "
        f"printf '{SEP}'; "
        f"$GH api 'users/{USER}/received_events?per_page={per}'; "
        f"printf '{SEP}'; "
        f"$GH api 'notifications?all=true&per_page=30'"
    )
    env = dict(os.environ)
    # Sandbox proxy: tailnet tunnels need :3130, not :3128 (TOOLS.md).
    for k in ("https_proxy", "HTTPS_PROXY", "http_proxy", "HTTP_PROXY"):
        if env.get(k):
            env[k] = env[k].replace(":3128", ":3130")
    cmd = ["ssh", "-o", "ConnectTimeout=10", "-o", "BatchMode=yes",
           "-o", "UserKnownHostsFile=/home/hatch/.ssh/known_hosts",
           "-o", "StrictHostKeyChecking=accept-new",
           "-F", "/home/hatch/.ssh/config",
           "-i", "/home/hatch/.ssh/id_ed25519",
           "-o", "ProxyCommand=/home/hatch/workspace/tools/ssh-proxy-connect.sh %h %p",
           PRIS, remote]
    out = subprocess.run(cmd, capture_output=True, text=True, timeout=90, env=env)
    if out.returncode != 0:
        raise RuntimeError(f"pris ssh/gh rc={out.returncode}: {out.stderr.strip()[:300]}")
    parts = out.stdout.split(SEP.strip())
    if len(parts) != 3:
        raise RuntimeError(f"expected 3 gh sections, got {len(parts)}")
    events, received, notifs = (json.loads(p) for p in parts)
    return merge([events, received], notifs, limit)


def fetch_public(limit):
    per = max(limit, 30)
    lists = []
    for path in (f"users/{USER}/events/public", f"users/{USER}/received_events/public"):
        req = urllib.request.Request(
            f"https://api.github.com/{path}?per_page={per}",
            headers={"Accept": "application/vnd.github+json",
                     "User-Agent": "canvas-feed"})
        with urllib.request.urlopen(req, timeout=20) as r:
            lists.append(json.load(r))
    return merge(lists, [], limit)


def main():
    limit = int(sys.argv[1]) if len(sys.argv) > 1 else 30
    try:
        rows = fetch_via_pris(limit)
        print("source: pris ~/.local/bin/gh (ajmwagar, authenticated)", file=sys.stderr)
    except Exception as e:
        print(f"pris source failed ({e}); falling back to public API "
              "(no notifications, 60/hr)", file=sys.stderr)
        rows = fetch_public(limit)
        print("source: api.github.com public events (unauthenticated)", file=sys.stderr)
    json.dump(rows, sys.stdout, indent=2)
    print()


if __name__ == "__main__":
    main()
