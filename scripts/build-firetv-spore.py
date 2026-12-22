#!/usr/bin/env python3
"""Assemble the installable Hysteresis Spore package from Canvas assets.

Copies only runtime assets (web surface, Mu tile/surface programs, briefing
manifest + cached MP3) into a Loam-installable package directory and runs
`soil-spore lock/check` when the tool is available.
"""
import argparse, json, shutil, subprocess, sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

INDEX = """<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Hysteresis · Mycelium</title>
<style>:root{color-scheme:dark}body{margin:0;min-height:100vh;background:#081018;color:#e8f1f8;font:16px/1.5 system-ui,sans-serif;display:grid;place-items:center}
main{max-width:760px;padding:36px}h1{font-size:30px;margin:0 0 8px}p{color:#b2c4d5}ul{padding-left:20px}code{color:#9ff3dc}li{margin:4px 0}
.bar{display:flex;gap:10px;flex-wrap:wrap;margin-top:20px}.bar span{border:1px solid #244052;border-radius:999px;padding:4px 10px;font-size:13px;color:#9fb8cb}</style></head>
<body><main><h1>Hysteresis</h1><p>Installable presentation Spore · canonical Mycelium project · Loam placement on Agora, Batty, Pris.</p>
<div class="bar"><span>dev.fpl.hysteresis</span><span>9 pages · 36 surfaces</span><span>388 issues · 338 open</span><span>hysteresis.myc</span></div>
<h2>Surfaces</h2><ul><li><a href="mu-surface">Mu surface page</a> / <a href="mu-surface.js">program</a></li>
<li><a href="mu-widget">Mu widget tile</a> / <a href="mu-widget.js">program</a></li>
<li><a href="briefing">Jarvis briefing</a> / <a href="briefing/manifest">manifest</a></li>
<li><a href="health">health</a></li></ul>
<p>The kiosk receives live typed data from the authorized host; this package never invents or fetches project data.</p></main></body></html>
"""

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--briefing-dir", default=str(ROOT / "artifacts/briefing"))
    ap.add_argument("--mobile-dir", default=str(ROOT / "crates/canvas-web/mobile"))
    ap.add_argument("--pack", action="store_true")
    args = ap.parse_args()
    out = Path(args.out)
    if out.exists():
        shutil.rmtree(out)
    web = out / "web"
    (web / "briefing-audio").mkdir(parents=True)
    shutil.copy(ROOT / "spores/hysteresis/spore.toml", out / "spore.toml")
    shutil.copy(ROOT / "spores/hysteresis/README.md", out / "README.md")
    (out / "ui").mkdir()
    shutil.copy(ROOT / "spores/hysteresis/ui/index.lua", out / "ui" / "index.lua")
    (web / "index.html").write_text(INDEX)
    mobile = Path(args.mobile_dir)
    shutil.copy(mobile / "mu_widget_page.html", web / "mu-widget")
    shutil.copy(mobile / "mu_widget_page.js", web / "mu-widget.js")
    shutil.copy(mobile / "mu_surface_page.html", web / "mu-surface")
    shutil.copy(mobile / "mu_surface_page.js", web / "mu-surface.js")
    shutil.copy(mobile / "briefing_page.html", web / "briefing")
    (web / "health").write_text(json.dumps({"ok": True, "spore": "dev.fpl.hysteresis", "health": "ready"}) + "\n")
    briefing = Path(args.briefing_dir)
    manifest = briefing / "manifest.json"
    if manifest.is_file():
        shutil.copy(manifest, web / "briefing-manifest")
        for audio in sorted((briefing / "audio").glob("*.mp3")):
            shutil.copy(audio, web / "briefing-audio" / audio.name)
    else:
        (web / "briefing-manifest").write_text(json.dumps({
            "schema": "canvas.briefing.timeline@1", "beats": [],
            "note": "briefing manifest not generated for this package build"}) + "\n")
    tool = shutil.which("soil-spore") or str(Path.home() / ".local/share/fungos/bin/soil-spore")
    if Path(tool).exists():
        subprocess.run([tool, "lock", str(out)], check=True)
        subprocess.run([tool, "check", str(out)], check=True)
        if args.pack:
            subprocess.run([tool, "pack", str(out), "-o", str(out.with_suffix(".spore"))], check=True)
    else:
        print("soil-spore not found; skipped lock/check", file=sys.stderr)
    files = sorted(str(p.relative_to(out)) for p in out.rglob("*") if p.is_file())
    print(json.dumps({"out": str(out), "files": files, "count": len(files),
                      "briefing_audio": len(list((web / "briefing-audio").glob("*.mp3")))}, indent=2))

if __name__ == "__main__":
    main()
