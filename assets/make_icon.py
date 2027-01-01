"""Generate assets/winstats.ico: a blue panel with white load bars, drawn after the Windows 11 app icon
guidelines (the large sizes match assets/winstats.svg, the small ones have their own simpler layouts).
Pure Python, no dependencies. Every size Windows asks for at 100% to 400% scaling, bars on whole pixels.

With --iconset DIR it writes the PNGs of a macOS iconset instead (16 to 1024 px, the square on
Apple's icon grid), for `iconutil -c icns DIR` to turn into the agent app's icon."""
import math, struct, os, sys, zlib

SIZES = [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 128, 256]
PANEL = ((0x34, 0x92, 0xEE), (0x15, 0x60, 0xD4))  # gradient, light from the top left
BAR = ((0xFF, 0xFF, 0xFF), (0xD3, 0xE8, 0xFF))  # gradient, top to bottom
SHADOW = (0x06, 0x29, 0x6B)
BARS4 = [0.45, 0.78, 0.36, 1.0]
BARS3 = [0.5, 1.0, 0.7]
# icon size -> panel width; other sizes scale the 48 px one
PANELS = {16: 16, 20: 18, 24: 22, 32: 28, 48: 42}
# layouts by panel width: levels, bar width, gap, top, bottom, bar radius, panel radius
LAYOUTS = [
    (42, BARS4, 6, 2, 8, 34, 2.0, 7.0),
    (28, BARS4, 4, 2, 5, 23, 1.2, 5.0),
    (22, BARS3, 4, 1, 4, 18, 1.0, 4.0),
    (18, BARS3, 4, 1, 3, 15, 0.8, 3.5),
    (16, BARS3, 2, 2, 3, 13, 0.5, 3.0),
]


def distance(cx, cy, x, y, w, h, r):
    """signed distance from a point to the edge of a rounded rect, negative inside"""
    qx = abs(cx - x - w / 2) - w / 2 + r
    qy = abs(cy - y - h / 2) - h / 2 + r
    return math.hypot(max(qx, 0.0), max(qy, 0.0)) + min(max(qx, qy), 0.0) - r


def coverage(d):
    return max(0.0, min(1.0, 0.5 - d))


def mix(a, b, f):
    return tuple(p + (q - p) * f for p, q in zip(a, b))


def bar_grid(panel, n, bw, gap):
    """whole-pixel bar width and gap closest to the wanted ones that centre in the panel"""
    fits = [
        (abs(b - bw) + abs(g - gap), b, g)
        for b in range(1, int(bw) + 3)
        for g in range(1, int(gap) + 3)
        if (panel - b * n - g * (n - 1)) % 2 == 0
    ]
    return min(fits)[1:]


def render(size, panel=None, radius=None):
    """rows top-down, each pixel (r, g, b, a) straight (not premultiplied)"""
    if panel is None:
        panel = PANELS.get(size) or round(size * 42 / 48)
    panel -= (size - panel) % 2  # same margin on both sides
    off = (size - panel) // 2
    base, levels, bw, gap, top, bottom, br, pr = next((l for l in LAYOUTS if panel >= l[0] * 0.9), LAYOUTS[-1])
    k = panel / base
    bw, gap = bar_grid(panel, len(levels), bw * k, gap * k)
    top, bottom, br = off + round(top * k), off + round(bottom * k), br * k
    pr = panel * radius if radius else pr * k
    full = bottom - top
    x0 = off + (panel - bw * len(levels) - gap * (len(levels) - 1)) // 2
    bars = [(x0 + i * (bw + gap), round(full * v)) for i, v in enumerate(levels)]
    detailed = base >= 28  # the empty part of each bar and the shadows; too much for the small sizes
    # two soft shadows below the bars: offset and blur at 48 px, opacity
    shadows = [(o * size / 48, o * size / 48 * math.sqrt(2), a) for o, a in ((0.5, 0.35), (1.6, 0.3))]
    rows = []
    for y in range(size):
        row = []
        cy = y + 0.5
        for x in range(size):
            cx = x + 0.5
            a = coverage(distance(cx, cy, off, off, panel, panel, pr))
            if a <= 0:
                row.append((0, 0, 0, 0))
                continue
            # along the line from (1/4, 0) to (3/4, 1) of the icon
            f = ((cx / size - 0.25) * 0.5 + cy / size) / 1.25
            c = mix(*PANEL, max(0.0, min(1.0, f)))
            if detailed:
                track = max(coverage(distance(cx, cy, bx, top, bw, full, br)) for bx, _ in bars)
                c = mix(c, (255, 255, 255), 0.2 * track)
                for dy, blur, alpha in shadows:
                    d = min(distance(cx, cy - dy, bx, bottom - h, bw, h, br) for bx, h in bars)
                    c = mix(c, SHADOW, alpha * (0.5 - 0.5 * math.erf(d / blur)))
            bar = max(coverage(distance(cx, cy, bx, bottom - h, bw, h, br)) for bx, h in bars)
            if bar > 0:
                c = mix(c, mix(*BAR, max(0.0, min(1.0, (cy - top) / full))), bar)
            row.append(tuple(round(v) for v in c) + (round(255 * a),))
        rows.append(row)
    return rows


def dib(size, rows):
    """32-bit BGRA DIB with straight alpha, bottom-up, plus an empty AND mask"""
    px = bytearray()
    for row in reversed(rows):
        for r, g, b, a in row:
            px += struct.pack("<BBBB", b, g, r, a)
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, len(px), 0, 0, 0, 0)
    mask = bytes((size + 31) // 32 * 4 * size)
    return header + bytes(px) + mask


def png(size, rows):
    """PNG entry (allowed in ICO since Vista); straight RGBA, filter type 0 per row"""
    raw = bytearray()
    for row in rows:
        raw.append(0)
        for r, g, b, a in row:
            raw += bytes((r, g, b, a))

    def chunk(tag, data):
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

    sig = bytes((0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A))
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return sig + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b"")


def iconset(dir):
    os.makedirs(dir, exist_ok=True)
    for base in (16, 32, 128, 256, 512):
        for scale in (1, 2):
            sz = base * scale
            name = f"icon_{base}x{base}{'@2x' if scale == 2 else ''}.png"
            open(os.path.join(dir, name), "wb").write(png(sz, render(sz, round(sz * 824 / 1024), 0.22)))
    print("wrote", dir)


def main():
    if len(sys.argv) == 3 and sys.argv[1] == "--iconset":
        iconset(sys.argv[2])
        return
    images = []
    for sz in SIZES:
        rows = render(sz)
        images.append((sz, dib(sz, rows) if sz <= 48 else png(sz, rows)))
    out = bytearray(struct.pack("<HHH", 0, 1, len(images)))
    offset = 6 + 16 * len(images)
    for sz, data in images:
        out += struct.pack("<BBBBHHII", sz % 256, sz % 256, 0, 0, 1, 32, len(data), offset)
        offset += len(data)
    for _, data in images:
        out += data
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "winstats.ico")
    open(path, "wb").write(out)
    print("wrote", path, len(out), "bytes")


if __name__ == "__main__":
    main()
