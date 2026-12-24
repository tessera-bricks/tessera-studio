#!/usr/bin/env python3
"""Writes a small procedural sky panorama (Radiance .hdr, equirectangular, run-length coded, no dependency).

    scripts/make_env_hdr.py [out.hdr] [width]      (default: web/src/assets/models/env.hdr, 1024)

A low sun in a clear sky with a few thin clouds, a warm haze on the horizon and a dark ground that
fades into it. The sun is the only very bright thing (about 90 times the sky), as in a real HDRI.
"""
import math, struct, sys

out = sys.argv[1] if len(sys.argv) > 1 else "web/src/assets/models/env.hdr"
W = int(sys.argv[2]) if len(sys.argv) > 2 else 1024
H = W // 2

SUN_AZ, SUN_EL = math.radians(-60.0), math.radians(17.0)   # azimuth from the centre of the picture, elevation
SUN_RADIUS = math.radians(2.5)   # angular radius of the disk
SUN_DIR = (math.cos(SUN_EL) * math.sin(SUN_AZ), math.sin(SUN_EL), math.cos(SUN_EL) * math.cos(SUN_AZ))

def mix(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))

def smooth(t):
    t = max(0.0, min(1.0, t))
    return t * t * (3 - 2 * t)

def hash2(ix, iy):
    n = (ix * 374761393 + iy * 668265263) & 0xFFFFFFFF
    n = ((n ^ (n >> 13)) * 1274126177) & 0xFFFFFFFF
    return ((n ^ (n >> 16)) & 0xFFFF) / 65535.0

def noise(x, y, period):
    # value noise, wrapping horizontally so the panorama has no seam
    ix, iy = math.floor(x), math.floor(y)
    fx, fy = smooth(x - ix), smooth(y - iy)
    v = lambda i, j: hash2(i % period, j)
    return (v(ix, iy) * (1 - fx) + v(ix + 1, iy) * fx) * (1 - fy) + (v(ix, iy + 1) * (1 - fx) + v(ix + 1, iy + 1) * fx) * fy

def fbm(x, y, period):
    total, amp = 0.0, 0.5
    for _ in range(5):
        total += amp * noise(x, y, period)
        x, y, period, amp = x * 2, y * 2, period * 2, amp * 0.5
    return total

ZENITH = (0.10, 0.24, 0.62)
MID = (0.34, 0.52, 0.80)
HORIZON = (0.95, 0.72, 0.52)
GROUND_NEAR = (0.045, 0.040, 0.036)
GROUND_FAR = (0.30, 0.24, 0.19)

def radiance(dx, dy, dz, u, v):
    if dy >= 0.0:
        sky = mix(HORIZON, MID, smooth(dy / 0.22))
        sky = mix(sky, ZENITH, smooth((dy - 0.15) / 0.85) ** 0.8)
        cosg = dx * SUN_DIR[0] + dy * SUN_DIR[1] + dz * SUN_DIR[2]
        ang = math.acos(max(-1.0, min(1.0, cosg)))
        # warm glow around the sun, a tight halo, then the disk
        glow = math.exp(-ang * 3.2) * 0.9 + math.exp(-ang * 14.0) * 2.5
        sky = tuple(c + g * w for c, g, w in zip(sky, (1.0, 0.78, 0.5), (glow,) * 3))
        # the disk: a true circle on the sphere (angular distance), 5° wide so it is round at this resolution,
        # with a soft edge a pixel or two wide
        edge = SUN_RADIUS * 0.12
        disk = 1.0 - smooth((ang - (SUN_RADIUS - edge)) / (2 * edge))
        sky = tuple(c + 80.0 * disk * w for c, w in zip(sky, (1.0, 0.93, 0.80)))
        # thin clouds, lit from the sun's side, fading near the horizon and the zenith
        c = fbm(u * 6.0, v * 10.0, 6)
        cloud = smooth((c - 0.52) / 0.22) * smooth(dy / 0.12) * (1 - 0.6 * smooth((dy - 0.6) / 0.4))
        lit = 0.55 + 0.45 * smooth(cosg * 0.5 + 0.5)
        return mix(sky, tuple(min(1.6, s + 0.5) * lit for s in (1.0, 0.95, 0.9)), cloud * 0.55)
    # ground: dark under the viewer, brighter and hazier toward the horizon where it meets the sky
    t = smooth(1.0 + dy / 0.35)
    g = mix(GROUND_NEAR, GROUND_FAR, t * t)
    return mix(g, HORIZON, smooth(1.0 + dy / 0.04) * 0.55)

def rgbe(r, g, b):
    m = max(r, g, b)
    if m < 1e-32:
        return bytes(4)
    mant, exp = math.frexp(m)
    s = mant * 256.0 / m
    return bytes((int(r * s), int(g * s), int(b * s), exp + 128))

rows = []
for y in range(H):
    v = (y + 0.5) / H
    el = (0.5 - v) * math.pi
    row = bytearray()
    for x in range(W):
        u = (x + 0.5) / W
        az = (u - 0.5) * 2 * math.pi
        dx, dy, dz = math.cos(el) * math.sin(az), math.sin(el), math.cos(el) * math.cos(az)
        row += rgbe(*radiance(dx, dy, dz, u, v))
    rows.append(bytes(row))

def rle_scanline(row):
    """New-style Radiance RLE: a scanline header, then each of the four channels as runs and literals."""
    out = bytearray([2, 2, (W >> 8) & 255, W & 255])
    for c in range(4):
        ch = row[c::4]
        i = 0
        while i < W:
            run = 1
            while i + run < W and run < 127 and ch[i + run] == ch[i]:
                run += 1
            if run >= 4:
                out += bytes([128 + run, ch[i]])
                i += run
                continue
            j = i
            while j < W and j - i < 128:   # literal bytes up to the next run of 4 or more
                if j + 3 < W and ch[j] == ch[j + 1] == ch[j + 2] == ch[j + 3]:
                    break
                j += 1
            j = max(j, i + 1)
            out += bytes([j - i]) + bytes(ch[i:j])
            i = j
    return bytes(out)

with open(out, "wb") as f:
    f.write(b"#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n" + f"-Y {H} +X {W}\n".encode() + b"".join(rle_scanline(r) for r in rows))
print(f"{out}: {W}x{H}")
