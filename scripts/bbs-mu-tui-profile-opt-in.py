#!/usr/bin/env python3
"""Reversible opt-in staging for the Mu TUI BBS workspace profile.

Default is a dry run. `--apply --workspace-store PATH` writes a timestamped
backup next to the store, merges the profile's project documents while
preserving every existing graphical workspace, and prints the exact rollback
command. It never talks to the Canvas control socket, switches a workspace,
restarts an app or activates anything live; the live Studio store is refused
unless an operator passes both --allow-live and --founder-approved.
"""
import argparse, hashlib, json, shutil, sys, time
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
PROFILE = HERE / "crates/canvas/tests/fixtures/mu-bbs-workspaces.json"
LIVE_STORE = Path.home() / "Library/Application Support/Dock/canvas/workspaces.json"


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--workspace-store", type=Path, required=True)
    ap.add_argument("--profile", type=Path, default=PROFILE)
    ap.add_argument("--apply", action="store_true")
    ap.add_argument("--rollback", type=Path, help="restore this backup verbatim and exit")
    ap.add_argument("--allow-live", action="store_true")
    ap.add_argument("--founder-approved", action="store_true")
    args = ap.parse_args()
    store = args.workspace_store.resolve()
    if args.rollback:
        if store == LIVE_STORE.resolve() and not (args.allow_live and args.founder_approved):
            raise SystemExit("refusing live rollback without --allow-live --founder-approved")
        shutil.copy2(args.rollback, store)
        print(json.dumps({"rolled_back": str(store), "from": str(args.rollback), "sha256": digest(store)}, indent=2))
        return 0
    profile = json.loads(args.profile.read_text())
    if store == LIVE_STORE.resolve() and not (args.allow_live and args.founder_approved):
        raise SystemExit("refusing live Studio store without --allow-live --founder-approved")
    if store.exists():
        base = json.loads(store.read_text())
    else:
        base = {"schema_version": 3, "definitions": {}, "projects": {}}
    before_sha = digest(store) if store.exists() else None
    base_projects = base.setdefault("projects", {})
    existing_before = sorted(base_projects)
    merged = json.loads(json.dumps(base))
    changed = []
    for pid, document in profile.get("projects", {}).items():
        if pid in merged["projects"] and merged["projects"][pid] != document:
            changed.append(pid)
        merged["projects"][pid] = document
    report = {
        "mode": "apply" if args.apply else "dry-run",
        "workspace_store": str(store),
        "profile": str(args.profile.resolve()),
        "profile_sha256": digest(args.profile),
        "existing_projects_before": existing_before,
        "existing_projects_preserved": all(pid in merged["projects"] for pid in existing_before),
        "profile_projects": sorted(profile.get("projects", {})),
        "replaced_projects": changed,
        "live_store": store == LIVE_STORE.resolve(),
    }
    if not args.apply:
        print(json.dumps(report, indent=2))
        return 0
    stamp = time.strftime("%Y%m%dT%H%M%SZ", time.gmtime())
    backup = store.with_name(store.name + f".bak-bbs-mu-{stamp}")
    if store.exists():
        shutil.copy2(store, backup)
    store.parent.mkdir(parents=True, exist_ok=True)
    tmp = store.with_name(store.name + ".tmp")
    tmp.write_text(json.dumps(merged, indent=2) + "\n")
    # Canvas refuses any workspace store with group/other permissions; match
    # the owner-only mode the live app writes instead of inheriting umask 022.
    tmp.chmod(0o600)
    tmp.replace(store)
    report.update({
        "backup": str(backup) if backup.exists() else None,
        "before_sha256": before_sha,
        "after_sha256": digest(store),
        "rollback_command": f"cp -f {backup} {store}" if backup.exists() else None,
        "live_control_socket_touched": False,
    })
    print(json.dumps(report, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
