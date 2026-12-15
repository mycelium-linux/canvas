#!/usr/bin/env python3
"""Compose a contact sheet from a canvas --headless-qualify trace.

Each cell is the desk-wide stitched frame when present, otherwise the three
display frames laid out at their virtual desktop coordinates. Missing frames
(e.g. a deliberately pruned before-fix subset) are skipped.
"""
import argparse
import json
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont


def safe(label: str) -> str:
    return "".join(c if c.isalnum() or c in "-_" else "_" for c in label)


def load_font(size: int):
    for candidate in (
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/System/Library/Fonts/Helvetica.ttc",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ):
        try:
            return ImageFont.truetype(candidate, size)
        except Exception:
            pass
    return ImageFont.load_default()


def frame_image(entry, directory: Path):
    seq = entry["seq"]
    label = safe(entry["label"])
    stitched = directory / f"stitched-{seq:04}-{label}.png"
    if stitched.exists():
        return Image.open(stitched).convert("RGB")
    if entry["label"] == "final":
        final = directory / "stitched-final.png"
        if final.exists():
            return Image.open(final).convert("RGB")
    parts = []
    for frame in entry["frames"]:
        p = directory / frame["png"]
        if not p.exists():
            return None
        parts.append((frame, Image.open(p).convert("RGB")))
    if not parts:
        return None
    # Place per-display frames at their shared desktop coordinates.
    min_x = min(f["x"] for f, _ in parts)
    min_y = min(f["y"] for f, _ in parts)
    max_x = max(f["x"] + f["width"] for f, _ in parts)
    max_y = max(f["y"] + f["height"] for f, _ in parts)
    sheet = Image.new("RGB", (max_x - min_x, max_y - min_y), (0, 0, 0))
    for frame, image in parts:
        sheet.paste(image, (frame["x"] - min_x, frame["y"] - min_y))
    return sheet


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--trace", required=True)
    parser.add_argument("--dir", required=True)
    parser.add_argument("--out", required=True)
    parser.add_argument("--cols", type=int, default=4)
    parser.add_argument("--thumb-width", type=int, default=480)
    parser.add_argument("--select", default="all")
    args = parser.parse_args()

    trace = json.loads(Path(args.trace).read_text())
    directory = Path(args.dir)
    entries = trace["frames"]
    if args.select == "key":
        chosen = []
        for entry in entries:
            label = entry["label"]
            if label == "cold" or label == "final":
                chosen.append(entry)
            elif label.endswith(("-t000", "-t030", "-t060", "-t100")):
                chosen.append(entry)
        entries = chosen

    cells = []
    font = load_font(14)
    for entry in entries:
        image = frame_image(entry, directory)
        if image is None:
            continue
        w, h = image.size
        tw = args.thumb_width
        th = max(1, round(h * tw / w))
        thumb = image.resize((tw, th), Image.Resampling.LANCZOS)
        first = entry["frames"][0]
        sentinel = sum(f["bg_sentinel_fraction"] for f in entry["frames"]) / len(entry["frames"])
        caption = (
            f"#{entry['seq']:04} {entry['label']} | {entry['phase']} "
            f"f={entry['transition_factor_start']} proj={entry['project_id']} "
            f"sentinel={sentinel:.3f} dup={first['duplicate_of_previous']}"
        )
        cells.append((thumb, caption))

    if not cells:
        raise SystemExit("no frames found for contact sheet")
    cols = max(1, args.cols)
    rows = (len(cells) + cols - 1) // cols
    cell_w = args.thumb_width + 8
    max_thumb_h = max(img.height for img, _ in cells)
    caption_h = 20
    cell_h = max_thumb_h + caption_h + 8
    sheet = Image.new("RGB", (cols * cell_w, rows * cell_h), (12, 14, 16))
    draw = ImageDraw.Draw(sheet)
    for index, (thumb, caption) in enumerate(cells):
        col = index % cols
        row = index // cols
        x = col * cell_w + 4
        y = row * cell_h + 4
        sheet.paste(thumb, (x, y))
        draw.text((x, y + thumb.height + 2), caption, fill=(230, 232, 236), font=font)
    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    sheet.save(args.out)
    print(f"wrote {args.out} ({len(cells)} frames, {sheet.size[0]}x{sheet.size[1]})")


if __name__ == "__main__":
    main()
