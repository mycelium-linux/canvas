#!/usr/bin/env python3
"""Dual screenshot: live TV window + a specific page, side by side.

Avery Dec 21 02:45 PT: "You should be able to ask for a screenshot of
both the live window and then the specific page you're asking for so
you can compare the two and then also so that if I say, hey, take a
screenshot and it changes out from under me, I'm not embarrassed and
you're not confused."

One command, no TV disturbance:
  python3 shot_compare.py mycelium
  python3 shot_compare.py "Mission control" --out tv-cmp-mission
  python3 shot_compare.py fpl        # aliases: mission fpl mycelium
                                     # feed deadwax music switcher person
                                     # or any exact page name / index

How it works, in ONE ssh session to agora (nothing written there --
agora disk quota is full; helper runs from stdin, tar back on stdout):
  1. inspect            -> active_page / owner_rev / env_rev BEFORE
  2. adb screencap      -> live.png (what Avery actually sees)
  3. inspect again      -> AFTER; if active_page moved during the
                           capture, changed_during_capture=true and
                           the live shot is labelled with BOTH pages
                           instead of silently claiming one.
  4. The requested page is rendered OFFLINE from that same inspect
     snapshot: page placements + each surface's widget spec body
     (mu-ssr HTML) composed at 1920x1080 in agora's headless shell. The TV
     is never switched, so Avery's screen cannot change under him.
     Surfaces with no spec in the snapshot (non-watching pages)
     render as labelled placeholders -- honest, never faked.
Outputs: <out>-live.png, <out>-page.png, <out>-compare.png (stacked,
labelled), <out>.json manifest. Prints one summary line per shot.
Never force-stops Canvas; read-only on the TV (inspect + screencap).
"""
import html, io, json, os, re, subprocess, sys, tarfile, time

HERE = os.path.dirname(os.path.abspath(__file__))
ALIASES = {"mission": "Mission control", "fpl": "FPL desktop",
           "mycelium": "Mycelium desktop", "feed": "Feed",
           "deadwax": "Deadwax", "music": "Deadwax",
           "switcher": "Switcher", "person": "Person"}
# Offline render runs on agora's Playwright headless shell (local Meta
# Chromium refuses headless startup; agora disk quota is full so all
# render scratch is /dev/shm and the PNG comes back on stdout).
RENDER_CMD = (
    "f=/dev/shm/cmp-$$.html; p=/dev/shm/cmp-$$.png; cat > $f; "
    "~/.cache/ms-playwright/chromium_headless_shell-*/"
    "chrome-headless-shell-linux64/chrome-headless-shell "
    "--disable-gpu --no-sandbox --hide-scrollbars "
    "--user-data-dir=/dev/shm/cmp-prof-$$ --window-size=960,540 "
    "--force-device-scale-factor=2 "
    "--virtual-time-budget=4000 --screenshot=$p file://$f >/dev/null 2>&1; "
    "cat $p; rm -rf $f $p /dev/shm/cmp-prof-$$")

# Runs ON agora, from stdin. Emits ONLY a tar on stdout:
# live.png + capture.json (before/after + document + mu snapshot).
HELPER = r'''
import io, json, socket, subprocess, sys, tarfile, time
ADB = "/home/ajmwagar/tools/android/platform-tools/adb"; S = "192.168.2.97:5555"
def adb(*a): return subprocess.check_output([ADB, "-s", S] + list(a))
ns = {"adb": adb}; exec(open("/tmp/tvctl.py").read().splitlines()[3], ns); token = ns["token"]
port = int(adb("forward", "tcp:0", "tcp:27841").strip())
def inspect(rid):
    with socket.create_connection(("127.0.0.1", port), timeout=25) as s:
        s.sendall(token + b"\n" + json.dumps(
            {"schema_version": 1, "request_id": rid, "expected_revision": None,
             "command": {"command": "inspect"}}).encode() + b"\n"); d = b""
        while not d.endswith(b"\n"):
            c = s.recv(262144)
            if not c: break
            d += c
    return json.loads(d)
def stamp(r):
    doc = r["data"]["document"]; names = [p["name"] for p in doc["pages"]]
    ap = doc.get("active_page")
    return {"owner_rev": r.get("revision"),
            "env_rev": (r["data"].get("mu_surface") or {}).get("revision"),
            "active_page": ap,
            "active_name": names[ap - 1] if ap and 1 <= ap <= len(names) else None,
            "page_count": len(names), "at": time.time()}
try:
    before_r = inspect("cmp-before"); before = stamp(before_r)
    png = adb("exec-out", "screencap", "-p")
    png = png[png.find(b"\x89PNG"):]
    after_r = inspect("cmp-after"); after = stamp(after_r)
    # Render data from the AFTER inspect (freshest specs); page identity
    # for the live shot comes from before/after stamps.
    data = after_r["data"]
    capture = {"before": before, "after": after,
               "changed_during_capture":
                   before["active_page"] != after["active_page"],
               "document": data["document"],
               "palette": data.get("palette"),
               "mu_surface": data.get("mu_surface")}
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w") as tf:
        for name, blob in (("live.png", png),
                           ("capture.json", json.dumps(capture).encode())):
            info = tarfile.TarInfo(name); info.size = len(blob)
            tf.addfile(info, io.BytesIO(blob))
    sys.stdout.buffer.write(buf.getvalue())
finally:
    subprocess.run([ADB, "-s", S, "forward", "--remove", "tcp:%d" % port])
'''


def capture():
    env = dict(os.environ)
    if ":3128" in env.get("https_proxy", ""):
        env["https_proxy"] = env["https_proxy"].replace(":3128", ":3130")
    ssh = subprocess.run(
        ["ssh", "-o", "ConnectTimeout=10",
         "-o", "UserKnownHostsFile=/home/hatch/.ssh/known_hosts",
         "-o", "StrictHostKeyChecking=accept-new",
         "-F", "/home/hatch/.ssh/config", "-i", "/home/hatch/.ssh/id_ed25519",
         "-o", "ProxyCommand=/home/hatch/workspace/tools/ssh-proxy-connect.sh %h %p",
         "ajmwagar@agora-one.tail5ba253.ts.net", "python3 -"],
        input=HELPER.encode(), capture_output=True, env=env, timeout=90)
    if ssh.returncode != 0 or not ssh.stdout:
        raise SystemExit("capture failed rc=%s: %s" % (
            ssh.returncode, ssh.stderr.decode(errors="replace")[:500]))
    out = {}
    with tarfile.open(fileobj=io.BytesIO(ssh.stdout)) as tf:
        for m in tf.getmembers():
            out[m.name] = tf.extractfile(m).read()
    return out["live.png"], json.loads(out["capture.json"])


def nerd_font_face():
    """Reuse the embedded Symbols Nerd Font from mu-widget.html so
    glyphs render offline exactly as on the TV tile."""
    try:
        src = open(os.path.join(HERE, "mu-widget.html")).read()
        m = re.search(r"@font-face\{[^}]*Symbols Nerd Font Mono[^}]*\}", src)
        return m.group(0) if m else ""
    except Exception:
        return ""


def render_page(capture_data, page, out_png):
    doc = capture_data["document"]
    surfaces = {sf["id"]: sf for sf in doc.get("surfaces", [])}
    widgets = {}
    snap = (capture_data.get("mu_surface") or {}).get("snapshot") or {}
    for w in snap.get("widgets", []):
        widgets[w["id"]] = w.get("spec") or {}
    tiles, missing = [], []
    for pl in page["layout"]["placements"]:
        b = pl["bounds"]; sid = pl["surface_id"]
        sf = surfaces.get(sid) or {}
        wid = (sf.get("content") or {}).get("widget_id")
        spec = widgets.get(wid) if wid else None
        style = ("position:absolute;left:%.4f%%;top:%.4f%%;width:%.4f%%;"
                 "height:%.4f%%;z-index:%d;overflow:hidden"
                 % (b["x"] * 100, b["y"] * 100, b["width"] * 100,
                    b["height"] * 100, pl.get("layer", 0)))
        if spec and isinstance(spec.get("body"), str) and spec["body"].strip():
            body = spec["body"]
            if "renderer:mu-ssr" not in str((spec.get("data") or {}).get("detail")):
                body = "<pre style='white-space:pre-wrap'>%s</pre>" % html.escape(body)
            inner = ("<!doctype html><html><head><meta charset='utf-8'><style>"
                     + nerd_font_face()
                     + "*{box-sizing:border-box}html,body{height:100%;margin:0;"
                       "background:transparent;color:#e8f1f8;"
                       "font:500 14px system-ui,sans-serif;overflow:hidden}"
                       ".mu-ssr{height:100%}</style></head><body>"
                       "<div class='mu-ssr'>" + body + "</div></body></html>")
            tiles.append("<iframe style='%s;border:0' srcdoc=\"%s\"></iframe>"
                         % (style, html.escape(inner, quote=True)))
        elif wid == "debug-overlay":
            continue  # transparent overlay; nothing to render offline
        else:
            missing.append(sid)
            tiles.append(
                "<div style='%s;background:#0a141f;border:1px dashed #3b4a5a;"
                "border-radius:14px;color:#8b98a5;font:600 15px system-ui;"
                "display:flex;align-items:center;justify-content:center;"
                "text-align:center;padding:12px'>%s<br>"
                "<span style='font-weight:400;font-size:12px'>no spec in "
                "snapshot (offline render)</span></div>"
                % (style, html.escape(sid)))
    bg = (capture_data.get("palette") or {}).get("background", "#101418")
    page_html = ("<!doctype html><html><head><meta charset='utf-8'><style>"
                 "html,body{margin:0;width:960px;height:540px;overflow:hidden;"
                 "background:%s}</style></head><body>%s</body></html>"
                 % (bg, "".join(tiles)))
    open(out_png + ".html", "w").write(page_html)
    env = dict(os.environ)
    if ":3128" in env.get("https_proxy", ""):
        env["https_proxy"] = env["https_proxy"].replace(":3128", ":3130")
    r = subprocess.run(
        ["ssh", "-o", "ConnectTimeout=10",
         "-o", "UserKnownHostsFile=/home/hatch/.ssh/known_hosts",
         "-o", "StrictHostKeyChecking=accept-new",
         "-F", "/home/hatch/.ssh/config", "-i", "/home/hatch/.ssh/id_ed25519",
         "-o", "ProxyCommand=/home/hatch/workspace/tools/ssh-proxy-connect.sh %h %p",
         "ajmwagar@agora-one.tail5ba253.ts.net", RENDER_CMD],
        input=page_html.encode(), capture_output=True, env=env, timeout=90)
    png = r.stdout[r.stdout.find(b"\x89PNG"):] if b"\x89PNG" in r.stdout else b""
    if not png:
        raise SystemExit("agora headless render failed rc=%s: %s" % (
            r.returncode, r.stderr.decode(errors="replace")[:500]))
    open(out_png, "wb").write(png)
    return missing


def stack_compare(live_png, page_png, labels, out_png):
    from PIL import Image, ImageDraw, ImageFont
    font_path = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"
    font = ImageFont.truetype(font_path, 30) if os.path.exists(font_path) \
        else ImageFont.load_default()
    imgs = [Image.open(p).convert("RGB") for p in (live_png, page_png)]
    w = max(i.width for i in imgs); bar = 52
    canvas = Image.new("RGB", (w, sum(i.height for i in imgs) + bar * 2),
                       (8, 12, 18))
    d = ImageDraw.Draw(canvas); y = 0
    for img, label in zip(imgs, labels):
        d.rectangle([0, y, w, y + bar], fill=(16, 26, 38))
        d.text((18, y + 10), label, fill=(215, 227, 238), font=font)
        y += bar; canvas.paste(img, (0, y)); y += img.height
    canvas.save(out_png)


def main():
    args = [a for a in sys.argv[1:] if not a.startswith("--")]
    out = "tv-compare"
    if "--out" in sys.argv:
        out = sys.argv[sys.argv.index("--out") + 1]
    if not args:
        print(__doc__); return 2
    want = ALIASES.get(args[0].lower(), args[0])
    live_png, cap = capture()
    doc = cap["document"]; names = [p["name"] for p in doc["pages"]]
    if want.isdigit() and 1 <= int(want) <= len(names):
        idx = int(want) - 1
    elif want in names:
        idx = names.index(want)
    else:
        print("no page %r; pages: %s" % (want, ", ".join(names))); return 2
    page = doc["pages"][idx]
    before, after = cap["before"], cap["after"]
    live_label = "LIVE TV: %s (page %s/%s, owner_rev %s, env_rev %s)" % (
        before["active_name"], before["active_page"] + 1, before["page_count"] + 1,
        before["owner_rev"], before["env_rev"])
    if cap["changed_during_capture"]:
        live_label += "  !! CHANGED during capture -> %s (page %s)" % (
            after["active_name"], after["active_page"] + 1)
    page_label = ("REQUESTED PAGE (offline render, TV untouched): %s "
                  "(page %d/%s, env_rev %s)" % (
                      page["name"], idx + 2, after["page_count"] + 1,
                      after["env_rev"]))
    live_path, page_path = out + "-live.png", out + "-page.png"
    open(live_path, "wb").write(live_png)
    missing = render_page(cap, page, page_path)
    compare_path = out + "-compare.png"
    stack_compare(live_path, page_path, [live_label, page_label], compare_path)
    manifest = {"requested_page": page["name"], "requested_index": idx + 1,
                "live_before": before, "live_after": after,
                "changed_during_capture": cap["changed_during_capture"],
                "live_is_requested": before["active_name"] == page["name"]
                and not cap["changed_during_capture"],
                "offline_missing_surfaces": missing,
                "files": {"live": live_path, "page": page_path,
                          "compare": compare_path},
                "captured_at": time.strftime("%Y-%m-%dT%H:%M:%S%z")}
    json.dump(manifest, open(out + ".json", "w"), indent=1)
    print(live_label)
    print(page_label + ("  missing: %s" % ",".join(missing) if missing else ""))
    print("compare:", compare_path, "| manifest:", out + ".json")
    return 0


if __name__ == "__main__":
    sys.exit(main())
