#!/usr/bin/env python3
"""Now-playing producer -> now-playing.json (Deadwax facts, Avery
2026-12-21 01:56 PT: album art, remaining, album, year, facts; no
device/Home Pi text anywhere in display fields).

Sources, all grounded:
- spotify-api now-playing: title/artist/duration/progress/context.
- Album/year/track#: spotify-api search ALBUMS, then experience on
  candidates until the exact track URI appears in the tracklist.
  Cached per track URI in now-playing-meta-cache.json.
- Art: Spotify oEmbed thumbnail for the matched album, downscaled
  to 96px JPEG data URI (TV WebView CSP is img-src data: only).
- Remaining: Spotify progress_ms when plausible; the partner API
  currently reports ~202ms stuck, so otherwise estimate from first
  observation of the track and mark remaining_estimated=true.
Honest: paused/nothing keeps state; unknown album stays blank."""
import base64, fcntl, io, json, os, subprocess, sys, time, urllib.parse, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "now-playing.json")
CACHE = os.path.join(HERE, "now-playing-meta-cache.json")
STATE = os.path.join(HERE, "now-playing-state.json")
API = "/opt/hatch/bin/spotify-api"


def api(*args, timeout=25):
    out = subprocess.check_output([API] + list(args), timeout=timeout, text=True)
    return json.loads(out)


def load(path, default):
    try:
        return json.load(open(path))
    except Exception:
        return default


def album_meta(track_uri, title, artist):
    """Exact-match album for a track URI; {} when not proven."""
    cache = load(CACHE, {})
    if track_uri in cache:
        meta = cache[track_uri]
        if meta.get("album_uri") and not meta.get("art"):
            meta["art"] = art_data_uri(meta["album_uri"])
            if meta["art"]:
                cache[track_uri] = meta
                json.dump(cache, open(CACHE, "w"), indent=1)
        return meta
    meta = {}
    try:
        d = api("search", "--query", title, "--artist", artist,
                "--search-type", "ALBUMS")
        items = []
        for sec in d.get("sections", []):
            items += sec.get("items", [])
        for cand in items[:6]:
            uri = cand.get("spotify_uri") or ""
            if not uri.startswith("spotify:album:"):
                continue
            try:
                exp = api("experience", "--id", uri)
            except Exception:
                continue
            tracks = []
            for sec in exp.get("sections", []):
                tracks += sec.get("items", [])
            uris = [t.get("spotify_uri") for t in tracks]
            if track_uri in uris:
                meta = {
                    "album": cand.get("title") or exp.get("title") or "",
                    "year": (cand.get("release_date") or "")[:4],
                    "album_uri": uri,
                    "track_number": uris.index(track_uri) + 1,
                    "track_total": len(uris),
                }
                break
    except Exception as e:
        print("album lookup failed:", e, file=sys.stderr)
    if meta:
        meta["art"] = art_data_uri(meta["album_uri"])
    if not meta.get("art") and track_uri.startswith("spotify:track:"):
        # Fallback (Avery Dec 21 02:57 PT): track oEmbed art when the
        # exact album match fails; album/year stay unproven/blank.
        meta["art"] = art_data_uri(track_uri)
    if meta.get("art"):
        cache[track_uri] = meta
        json.dump(cache, open(CACHE, "w"), indent=1)
    return meta


def art_data_uri(album_uri):
    try:
        kind = "track" if ":track:" in album_uri else "album"
        album_id = album_uri.rsplit(":", 1)[-1]
        url = "https://open.spotify.com/oembed?url=" + urllib.parse.quote(
            "https://open.spotify.com/%s/" % kind + album_id, safe="")
        with urllib.request.urlopen(url, timeout=15) as r:
            thumb = json.load(r).get("thumbnail_url") or ""
        if not thumb:
            return ""
        with urllib.request.urlopen(thumb, timeout=15) as r:
            raw = r.read()
        from PIL import Image
        im = Image.open(io.BytesIO(raw)).convert("RGB")
        im.thumbnail((96, 96))
        buf = io.BytesIO()
        im.save(buf, "JPEG", quality=72)
        return "data:image/jpeg;base64," + base64.b64encode(buf.getvalue()).decode()
    except Exception as e:
        print("art fetch failed:", e, file=sys.stderr)
        return ""


def main():
    lock = open(os.path.join(HERE, ".now-playing.lock"), "w")
    try:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except BlockingIOError:
        return
    d = api("now-playing")
    item = d.get("item") or {}
    title = item.get("name") or "nothing playing"
    artist = ", ".join(c.get("name", "") for c in d.get("creators", [])) or ""
    state = (d.get("playback_status") or "").lower()
    track_uri = item.get("uri") or ""
    duration = int(item.get("duration_ms") or 0)
    progress = int(d.get("progress_ms") or 0)
    context = (d.get("context") or {}).get("name") or ""
    now = time.time()

    st = load(STATE, {})
    estimated = False
    if track_uri and st.get("track_uri") == track_uri:
        first_seen = st.get("first_seen", now)
        base = st.get("base_progress_ms", 0)
    else:
        first_seen, base = now, progress if progress >= 5000 else 0
        estimated = progress < 5000
    if progress >= 5000:
        elapsed = progress
        first_seen, base = now - progress / 1000.0, progress
    elif state == "playing":
        elapsed = base + int((now - first_seen) * 1000)
        estimated = True
    else:
        prev = load(OUT, {})
        elapsed = prev.get("elapsed_ms", base) if prev.get("track_uri") == track_uri else base
        estimated = True
    elapsed = max(0, min(elapsed, duration)) if duration else 0
    remaining = max(0, duration - elapsed) if duration else 0
    json.dump({"track_uri": track_uri, "first_seen": first_seen,
               "base_progress_ms": base}, open(STATE, "w"), indent=1)

    meta = album_meta(track_uri, title, artist) if track_uri and title != "nothing playing" else {}
    out = {
        "title": title, "artist": artist, "state": state,
        "track_uri": track_uri, "duration_ms": duration,
        "elapsed_ms": elapsed, "remaining_ms": remaining,
        "remaining_estimated": estimated,
        "context": context, "source": "spotify",
        "album": meta.get("album", ""), "year": meta.get("year", ""),
        "album_uri": meta.get("album_uri", ""),
        "track_number": meta.get("track_number"),
        "track_total": meta.get("track_total"),
        "art": meta.get("art", ""),
        "updated_at": int(now),
    }
    json.dump(out, open(OUT, "w"), indent=1)
    print(title, "|", artist, "|", out["album"], out["year"],
          "| -%ds%s" % (remaining // 1000, "~" if estimated else ""))


if __name__ == "__main__":
    try:
        main()
    except Exception as e:
        print("now-playing failed, keeping last:", e, file=sys.stderr)
