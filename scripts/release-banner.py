#!/usr/bin/env python3
"""Draw the banners and the forum signature of a release (needs Pillow).

    scripts/release-banner.py --version 0.1.0 --out dist \
        [--date 2026-12-26] [--channel beta] [--library 2026-11] [--shot picture.jpg]

Writes into --out:
    banner-v<version>.jpg       what the release looked like (kept with that release)
    banner-latest.jpg           the same with a download button: the file to link from outside
    signature-v<version>.png    forum signature (500x120; a PNG: flat colours, 20 KB)
    signature-latest.png        the same, to be linked as "latest"

The banners are JPEG (a rendered picture, no transparency: about a tenth of the weight of a PNG).
The release workflow commits them to the `banners` branch of the repository, so that
https://raw.githubusercontent.com/<org>/tessera-studio/banners/banner-latest.jpg always shows the newest release,
pre-releases included, and nothing is attached to the release itself.
The layout follows the mockup, page "9 · Bannières de version" of tessera-doc.figcraft.
"""
import argparse
import datetime
import pathlib
import sys

from PIL import Image, ImageDraw, ImageFont

ROOT = pathlib.Path(__file__).resolve().parent.parent
FONTS = ROOT / "crates/tessera-studio-ui/assets"
BG, ORANGE, WHITE, SOFT = (27, 31, 40), (245, 140, 30), (255, 255, 255), (200, 206, 218)
BRICKS = [((139, 92, 246), (0, 0, 60, 34)), ((22, 179, 100), (66, 0, 126, 34)),
          ((242, 140, 30), (0, 40, 126, 74)), ((47, 111, 235), (0, 80, 126, 114))]


def bold(size):
    return ImageFont.truetype(str(FONTS / "Inter-Bold.ttf"), size)


def regular(size):
    return ImageFont.truetype(str(FONTS / "Inter-Regular.ttf"), size)


def tracked(d, xy, text, font, fill, track):
    x, y = xy
    for c in text:
        d.text((x, y), c, font=font, fill=fill)
        x += font.getlength(c) + track
    return x


def pill(d, x, y, text, font, fill, ink, pad=(28, 12), outline=None):
    w = font.getlength(text) + 2 * pad[0]
    h = font.size + 2 * pad[1]
    d.rounded_rectangle([x, y, x + w, y + h], radius=h // 2, fill=fill, outline=outline, width=2)
    d.text((x + pad[0], y + pad[1] - font.size * 0.08), text, font=font, fill=ink)
    return x + w, y + h


def logo(d, x, y, scale=1.0):
    for color, (a, b, c, e) in BRICKS:
        d.rounded_rectangle([x + a * scale, y + b * scale, x + c * scale, y + e * scale], radius=6 * scale, fill=color)


def background(w, h, shot):
    im = Image.new("RGB", (w, h), BG)
    right = Image.new("RGB", (w, h), BG)
    if shot and pathlib.Path(shot).exists():
        s = Image.open(shot).convert("RGB")
        s = s.resize((round(s.width * h / s.height), h), Image.LANCZOS)
        right.paste(s, (w - s.width, 0))
        x0 = w - s.width
    else:                                   # no picture: a warm gradient, as in the mockup
        x0 = round(w * 0.46)
        for x in range(x0, w):
            t = (x - x0) / (w - x0)
            right.paste(tuple(round(BG[i] + t * (c - BG[i])) for i, c in enumerate((201, 138, 75))), (x, 0, x + 1, h))
    mask = Image.new("L", (w, h), 0)
    md = ImageDraw.Draw(mask)
    fade = round(w * 0.3)
    for x in range(w):
        md.line([(x, 0), (x, h)], fill=0 if x <= x0 else min(255, round(255 * (x - x0) / fade)))
    return Image.composite(right, im, mask)


def banner(version, date, channel, library, shot, latest):
    w, h = 2400, 800
    im = background(w, h, shot)
    d = ImageDraw.Draw(im)
    logo(d, 130, 110, 1.0)
    tracked(d, (290, 128), "LATEST RELEASE · TESSERA STUDIO" if latest else "TESSERA STUDIO", bold(40), ORANGE, 6)
    d.text((122, 250), f"v{version}", font=bold(230), fill=WHITE)
    x, _ = pill(d, 130, 520, channel.upper(), bold(40), ORANGE, BG, pad=(40, 12)) if channel else (130, 0)
    d.text((x + 32, 530), f"Released {date.day} {date:%B %Y}", font=regular(46), fill=SOFT)
    x = 130
    chips = ["macOS · Windows · Linux"] + ([f"LDraw library {library}"] if library else []) + ["Apache 2.0"]
    for chip in chips:
        x, _ = pill(d, x, 650, chip, regular(32), None, (229, 233, 242), outline=(110, 114, 124))
        x += 18
    if latest:
        pill(d, 1500, 620, f"Download v{version}", bold(52), ORANGE, BG, pad=(110, 22))
    return im


def signature(version, channel, latest):
    k = 3                                   # drawn three times larger, then reduced: smooth edges
    im = Image.new("RGB", (500 * k, 120 * k), (21, 66, 128))
    d = ImageDraw.Draw(im)
    logo(d, 20 * k, 20 * k, 0.7 * k * 0.95)
    tracked(d, (133 * k, 19 * k), "CREATOR OF", bold(12 * k), ORANGE, 2 * k)
    d.text((131 * k, 35 * k), "Tessera", font=bold(50 * k), fill=WHITE)
    d.text((133 * k, 93 * k), "tessera-bricks.github.io", font=regular(12 * k), fill=(229, 233, 242))
    label = f"v{version}" + (f" {channel}" if channel else "")
    pill(d, 336 * k, 90 * k, label, bold(10 * k), ORANGE, (20, 22, 27), pad=(8 * k, 3 * k))
    d.ellipse([427 * k, 13 * k, 493 * k, 79 * k], fill=(66, 100, 150))
    return im.resize((500, 120), Image.LANCZOS)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--version", required=True)
    p.add_argument("--out", required=True)
    p.add_argument("--date", default=datetime.date.today().isoformat())
    p.add_argument("--channel", default="beta", help="empty for a stable release")
    p.add_argument("--library", default="", help="LDraw library release, e.g. 2026-11")
    p.add_argument("--shot", default="", help="picture of a model, shown on the right of the banner")
    a = p.parse_args()
    date = datetime.date.fromisoformat(a.date)
    out = pathlib.Path(a.out)
    out.mkdir(parents=True, exist_ok=True)
    for latest, tag in ((False, f"v{a.version}"), (True, "latest")):
        banner(a.version, date, a.channel, a.library, a.shot, latest).save(out / f"banner-{tag}.jpg", quality=90, optimize=True)
        signature(a.version, a.channel, latest).save(out / f"signature-{tag}.png")
    print("wrote", *sorted(f.name for f in out.glob("banner-*.jpg")), *sorted(f.name for f in out.glob("signature-*.png")))


if __name__ == "__main__":
    sys.exit(main())
