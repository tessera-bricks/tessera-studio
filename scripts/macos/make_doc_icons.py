"""Draws the Finder icons of the documents Tessera opens (needs Pillow, macOS iconutil): a page with a folded corner, the Tessera
bricks on it and a label with the file's extension. Run once; the .icns files are kept in this folder and copied into the bundle.

    python3 scripts/macos/make_doc_icons.py
"""
import os, subprocess, tempfile
from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = os.path.dirname(os.path.abspath(__file__))
ASSETS = os.path.join(HERE, "..", "..", "crates", "tessera-studio-ui", "assets")
ART = Image.open(os.path.join(ASSETS, "tessera-icon-256.png")).convert("RGBA")
FONT = os.path.join(ASSETS, "Inter-Bold.ttf")
N = 1024


def page(label, accent):
    img = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    left, top, right, bottom, fold = 176, 64, 848, 960, 200
    outline = [(left, top), (right - fold, top), (right, top + fold), (right, bottom), (left, bottom)]
    # soft shadow
    shadow = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    ImageDraw.Draw(shadow).polygon([(x + 0, y + 22) for x, y in outline], fill=(0, 0, 0, 95))
    img.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(26)))
    d = ImageDraw.Draw(img)
    # the page: rounded corners through a mask
    mask = Image.new("L", (N, N), 0)
    ImageDraw.Draw(mask).polygon(outline, fill=255)
    rounded = Image.new("L", (N * 2, N * 2), 0)
    ImageDraw.Draw(rounded).polygon([(x * 2, y * 2) for x, y in outline], fill=255)
    rounded = rounded.filter(ImageFilter.GaussianBlur(14)).point(lambda v: 255 if v > 127 else 0).resize((N, N), Image.LANCZOS)
    body = Image.new("RGBA", (N, N), (255, 255, 255, 255))
    img.paste(body, (0, 0), rounded)
    d = ImageDraw.Draw(img)
    d.line(outline + [outline[0]], fill=(205, 209, 218, 255), width=5, joint="curve")
    # the folded corner
    tri = [(right - fold, top), (right - fold, top + fold), (right, top + fold)]
    d.polygon(tri, fill=(228, 231, 238, 255), outline=(205, 209, 218, 255))
    # the bricks, crisp (flat colours on a pixel grid: nearest neighbour keeps the edges straight)
    art = ART.resize((460, 460), Image.NEAREST)
    amask = Image.new("L", (460, 460), 0)
    ImageDraw.Draw(amask).rounded_rectangle((0, 0, 459, 459), radius=34, fill=255)
    img.paste(art, (N // 2 - 230 - 18, 250), amask)
    # the label
    d = ImageDraw.Draw(img)
    band = (left + 70, 770, right - 70 - 0, 900)
    d.rounded_rectangle(band, radius=40, fill=accent)
    font = ImageFont.truetype(FONT, 92)
    w = d.textlength(label, font=font)
    d.text(((band[0] + band[2]) / 2 - w / 2, (band[1] + band[3]) / 2 - 56), label, font=font, fill=(255, 255, 255, 255))
    return img


def write_icns(img, name):
    iconset = os.path.join(tempfile.mkdtemp(), name + ".iconset")
    os.makedirs(iconset)
    for size in (16, 32, 128, 256, 512):
        img.resize((size, size), Image.LANCZOS).save(os.path.join(iconset, f"icon_{size}x{size}.png"))
        img.resize((size * 2, size * 2), Image.LANCZOS).save(os.path.join(iconset, f"icon_{size}x{size}@2x.png"))
    out = os.path.join(HERE, name + ".icns")
    subprocess.run(["iconutil", "-c", "icns", iconset, "-o", out], check=True)
    print("wrote", out)


write_icns(page("TSRA", (245, 139, 31, 255)), "TesseraArchive")
write_icns(page("LDRAW", (47, 111, 237, 255)), "TesseraModel")
