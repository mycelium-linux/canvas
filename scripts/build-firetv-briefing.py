#!/usr/bin/env python3
"""Build the FireTV Jarvis briefing timeline manifest + Bifrost-cached TTS audio.

All narration is pre-generated through Bifrost model fpl/tts-jarvis (VoxCPM) and
stored content-addressed by sha256 alongside the manifest so the TV preloads and
plays local cached WAV segments with zero network buffering during the cutscene.
"""
import argparse, hashlib, json, os, pathlib, subprocess, sys, time

BEATS = [
    {
        "id": "title", "page_index": 0, "caption": "Mycelium · Executive update",
        "kicker": "MYCELIUM",
        "description": "Live cutscene briefing built from the canonical Mycelium project: 388 Marbles issues, 9 Hysteresis pages, 36 project surfaces.",
        "narration": "Good evening. This is Jarvis with the Mycelium executive update. Mycelium remains one canonical project: three hundred eighty-eight Marbles issues, nine Hysteresis views, and thirty-six live surfaces across the fleet.",
        "focus": [], "reveal": ["studio"], "links": [],
        "camera": {"x": 0.50, "y": 0.50, "scale": 1.02},
    },
    {
        "id": "core", "page_index": 0, "caption": "Canonical project model",
        "kicker": "IDENTITY",
        "description": "Studio originates the workspace; Agora One carries the overlay gateway and canary; Batty and Pris carry failover origin and artifact VFS.",
        "narration": "At the center is one governed workspace. Studio renders the desktop, Agora One carries the overlay gateway, and Batty and Pris share origin and artifact storage so a single machine loss is only a placement event.",
        "focus": ["studio", "agora"], "reveal": ["agora"], "links": [{"from": "studio", "to": "agora"}],
        "camera": {"x": 0.44, "y": 0.47, "scale": 1.08},
    },
    {
        "id": "fleet", "page_index": 1, "caption": "Fleet placement failover",
        "kicker": "FLEET",
        "description": "Placement spans Agora One, Batty, and Pris. Builds route through Bob; workspace artifacts publish to Pris VFS with CID and sha256 receipts.",
        "narration": "Placement is deliberately redundant. When one worker runs out of disk or the network drops, the work fails over across Agora One, Batty, and Pris. Bob routes builds, Theseus dispatches work, and Pris VFS holds the content-addressed receipts.",
        "focus": ["agora", "batty", "pris"], "reveal": ["batty", "pris"],
        "links": [{"from": "agora", "to": "batty"}, {"from": "agora", "to": "pris"}],
        "camera": {"x": 0.58, "y": 0.52, "scale": 1.00},
    },
    {
        "id": "issues", "page_index": 2, "caption": "Marbles issue flow",
        "kicker": "EXECUTION",
        "description": "Issue flow is real: 338 open, 39 in review, 8 blocked, 1 in progress, 2 deferred. Daily created and closed series drive the activity view.",
        "narration": "Execution is visible in the real tracker: three hundred thirty-eight issues open, thirty-nine in review, eight blocked, and only a sliver in progress or deferred. The activity chart shows real daily created versus closed pairs, so the trend is not synthesized.",
        "focus": ["hysteresis", "marbles"], "reveal": ["hysteresis", "marbles"],
        "links": [{"from": "agora", "to": "hysteresis"}, {"from": "hysteresis", "to": "marbles"}],
        "camera": {"x": 0.55, "y": 0.56, "scale": 1.10},
    },
    {
        "id": "surfaces", "page_index": 4, "caption": "Live surfaces & Hysteresis",
        "kicker": "SURFACES",
        "description": "Hysteresis composes 9 pages and 36 surfaces from real project data; density, mixed-size binary tiling, markdown code blocks, and fast pre-rendered swaps.",
        "narration": "Hysteresis turns that data into a live display. Nine pages, thirty-six surfaces, binary tiling with smaller KPI widgets and larger charts and lists, markdown with code blocks, and pre-rendered swaps that land in tens of milliseconds.",
        "focus": ["hysteresis", "firetv"], "reveal": ["firetv"],
        "links": [{"from": "hysteresis", "to": "firetv"}],
        "camera": {"x": 0.48, "y": 0.57, "scale": 1.06},
    },
    {
        "id": "receipt", "page_index": 6, "caption": "Receipts · VFS · next",
        "kicker": "DELIVERY",
        "description": "Every slice lands on physical FireTV with same-key installs, preserved workspaces, a contact sheet, logcat, and CID plus sha256 receipts in Pris VFS.",
        "narration": "Every slice closes with evidence: physical FireTV verification, screenshots at every transition, logcat proof, and a CID plus sha256 receipt in Pris VFS. Workspaces stay preserved and no reboot is required. Mycelium is current, verified, and ready for the next slice.",
        "focus": ["pris", "firetv", "canvas"], "reveal": ["canvas", "vfs"],
        "links": [{"from": "agora", "to": "canvas"}, {"from": "pris", "to": "vfs"}],
        "camera": {"x": 0.52, "y": 0.48, "scale": 0.98},
    },
]
NODES = [
    {"id": "studio", "label": "Studio", "kind": "desktop", "detail": "Canvas workspace + Hysteresis host", "badge": "19 workspaces", "x": 0.18, "y": 0.34},
    {"id": "agora", "label": "Agora One", "kind": "gateway", "detail": "Overlay gateway · SSO · canary origin", "badge": "universal", "x": 0.40, "y": 0.24},
    {"id": "batty", "label": "Batty", "kind": "worker", "detail": "Build + failover placement", "badge": "failover", "x": 0.66, "y": 0.22},
    {"id": "pris", "label": "Pris", "kind": "worker", "detail": "Bifrost + VFS artifact host", "badge": "VFS", "x": 0.82, "y": 0.43},
    {"id": "hysteresis", "label": "Hysteresis", "kind": "compositor", "detail": "9 pages · 36 live surfaces · binary tiling", "badge": "live", "x": 0.45, "y": 0.55},
    {"id": "marbles", "label": "Marbles", "kind": "tracker", "detail": "388 canonical issues · fpl/avery/marbles", "badge": "338 open", "x": 0.72, "y": 0.66},
    {"id": "firetv", "label": "FireTV", "kind": "display", "detail": "AFTTIFF43 · 1920×1080 · real data kiosk", "badge": "live", "x": 0.33, "y": 0.78},
    {"id": "canvas", "label": "Canvas", "kind": "surface", "detail": "Mu widget tiles · pre-rendered swaps", "badge": "sub-300ms", "x": 0.58, "y": 0.84},
    {"id": "vfs", "label": "Pris VFS", "kind": "receipts", "detail": "CID + sha256 artifacts", "badge": "receipt", "x": 0.84, "y": 0.82},
]
LINKS = [
    {"from": "studio", "to": "agora"}, {"from": "agora", "to": "batty"},
    {"from": "agora", "to": "pris"}, {"from": "agora", "to": "hysteresis"},
    {"from": "hysteresis", "to": "marbles"}, {"from": "hysteresis", "to": "firetv"},
    {"from": "agora", "to": "canvas"}, {"from": "pris", "to": "vfs"},
]

def tts_via_bifrost(text, endpoint, key, cache_dir, out_dir, name, force=False):
    """Call Bifrost /v1/audio/speech (fpl/tts-jarvis) and cache by sha256."""
    cache_dir.mkdir(parents=True, exist_ok=True)
    text_hash = hashlib.sha256(text.encode()).hexdigest()
    text_cache = cache_dir / f"text-{text_hash}.json"
    if not force and text_cache.exists():
        meta = json.loads(text_cache.read_text())
        audio_file = out_dir / (f"{meta['sha256']}.{meta.get('format','wav')}")
        if audio_file.exists() and audio_file.stat().st_size == meta['bytes']:
            print(f"cache hit {name} sha256={meta['sha256'][:12]} bytes={meta['bytes']}", file=sys.stderr)
            return meta
    body = json.dumps({
        "model": "fpl/tts-jarvis", "input": text, "voice": "clone",
        "response_format": "wav", "postprocess_preset": "forward", "tempo": 0.94,
    })
    cmd = ["ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10", endpoint,
           f"curl -sS -m 600 -X POST -H 'Authorization: Bearer {key}' -H 'Content-Type: application/json' --data-binary @- http://127.0.0.1:4041/v1/audio/speech"]
    started = time.time()
    proc = subprocess.run(cmd, input=body.encode(), capture_output=True)
    if proc.returncode != 0:
        raise RuntimeError(f"bifrost ssh failed: {proc.stderr.decode(errors='replace')[:500]}")
    data = proc.stdout
    if not data.startswith(b"RIFF"):
        raise RuntimeError(f"bifrost TTS failed: {data[:400]!r}")
    sha = hashlib.sha256(data).hexdigest()
    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / f"{sha}.wav").write_bytes(data)
    # Compress the camera-ready segment to compact MP3 for instant TV preload.
    wav_path = out_dir / f"{sha}.wav"
    mp3_path = out_dir / f"{sha}.mp3"
    ffmpeg = "/opt/homebrew/bin/ffmpeg"
    if os.path.exists(ffmpeg):
        subprocess.run([ffmpeg, "-y", "-loglevel", "error", "-i", str(wav_path), "-codec:a", "libmp3lame",
                        "-b:a", "96k", "-ac", "1", str(mp3_path)], check=True)
        media = mp3_path.read_bytes(); media_sha = hashlib.sha256(media).hexdigest()
        final_path = out_dir / f"{media_sha}.mp3"
        if mp3_path != final_path: mp3_path.rename(final_path)
        media_url = f"https://hysteresis.myc/briefing/audio/{media_sha}.mp3"
        media_ext, media_bytes, wav_sha = "mp3", len(media), sha
    else:
        media_sha, media_url, media_ext, media_bytes, wav_sha = sha, f"https://hysteresis.myc/briefing/audio/{sha}.wav", "wav", len(data), sha
    meta = {
        "url": media_url, "sha256": media_sha, "bytes": media_bytes, "format": media_ext,
        "wav_sha256": wav_sha, "text_sha256": text_hash,
        "model": "fpl/tts-jarvis", "provider": "bifrost", "generated_ms": int((time.time()-started)*1000),
    }
    text_cache.write_text(json.dumps(meta, indent=2))
    print(f"generated {name} sha256={sha[:12]} bytes={len(data)} ms={meta['generated_ms']}", file=sys.stderr)
    return meta

def wav_duration_ms(path):
    import wave
    with wave.open(str(path), 'rb') as w:
        frames = w.getnframes(); rate = w.getframerate()
        return int(round(frames * 1000 / max(1, rate)))

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", required=True)
    ap.add_argument("--cache-dir", default=os.path.expanduser("~/artifacts/briefing-tts-cache"))
    ap.add_argument("--ssh-host", default="pris")
    ap.add_argument("--key", default="sk-local-54439984397f7ac8fec4f687caafbdba0725fcbbe5edd248")
    ap.add_argument("--force", action="store_true")
    ap.add_argument("--manifest-only", action="store_true")
    args = ap.parse_args()
    out = pathlib.Path(args.out); audio = out / "audio"; cache = pathlib.Path(args.cache_dir)
    beats = []
    for i, raw in enumerate(BEATS):
        beat = dict(raw)
        if not args.manifest_only:
            meta = tts_via_bifrost(raw["narration"], args.ssh_host, args.key, cache, audio, raw["id"], args.force)
            meta["duration_ms"] = wav_duration_ms(audio / f"{meta.get('wav_sha256', meta['sha256'])}.wav") if (audio / f"{meta.get('wav_sha256', meta['sha256'])}.wav").exists() else 0
            beat["audio"] = meta
        beats.append(beat)
    manifest = {
        "schema": "canvas.briefing.timeline@1",
        "id": "mycelium-exec-20261219",
        "title": "Mycelium", "subtitle": "Executive update · live cutscene",
        "project": "mycelium", "project_title": "Mycelium",
        "source_label": "388 canonical issues · 9 pages · 36 surfaces",
        "summary": "A live cutscene update on the canonical Mycelium project, JARVIS narration synced to animated diagram build-up, camera moves, highlights and reveals.",
        "generated_at": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "tts": {"provider": "bifrost", "model": "fpl/tts-jarvis", "cache": "sha256 CAS + local TV cache", "voice": "clone"},
        "data": {"issues_total": 388, "open": 338, "review": 39, "blocked": 8, "in_progress": 1, "deferred": 2, "pages": 9, "surfaces": 36},
        "nodes": NODES, "links": LINKS, "beats": beats,
    }
    out.mkdir(parents=True, exist_ok=True)
    (out / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
    print(json.dumps({"out": str(out), "beats": len(beats), "audio": len(list(audio.glob("*.wav"))) if audio.exists() else 0, "manifest_bytes": (out/"manifest.json").stat().st_size}, indent=2))

if __name__ == "__main__":
    main()
