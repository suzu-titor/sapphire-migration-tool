"""Regenerate Sapphire's monochrome split-circle SVG, PNG sizes, and Windows icon."""
from pathlib import Path
import struct
import zlib

ROOT = Path(__file__).resolve().parent
SIZES = (16, 24, 32, 48, 64, 128, 256)

# Minimal monochrome near-white (#F3F4F6) split-circle centered on an OLED dark
# (#111218) rounded-rectangle badge with a subtle hairline border (#242733) so
# the application icon stays crisp on both dark and light OS taskbars/shortcuts.
SVG = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" role="img" aria-label="Sapphire">
  <rect x="2" y="2" width="60" height="60" rx="14" fill="#111218" stroke="#242733" stroke-width="1.25"/>
  <path fill="#F3F4F6" d="M29 18A17 17 0 0 0 29 52Z"/>
  <path fill="#F3F4F6" d="M35 12A17 17 0 0 1 35 46Z"/>
</svg>
"""

BADGE_BG = (0x11, 0x12, 0x18)
BADGE_BORDER = (0x24, 0x27, 0x33)
GLYPH_FG = (0xF3, 0xF4, 0xF6)


def rounded_rect_sdf(px: float, py: float, cx: float, cy: float, half_w: float, half_h: float, radius: float) -> float:
    qx = abs(px - cx) - (half_w - radius)
    qy = abs(py - cy) - (half_h - radius)
    ox = max(qx, 0.0)
    oy = max(qy, 0.0)
    outside = (ox * ox + oy * oy) ** 0.5
    inside = min(max(qx, qy), 0.0)
    return outside + inside - radius


def in_split_circle(px: float, py: float) -> bool:
    if px <= 29.0 and (px - 29.0) ** 2 + (py - 35.0) ** 2 <= 17.0 ** 2:
        return True
    if px >= 35.0 and (px - 35.0) ** 2 + (py - 29.0) ** 2 <= 17.0 ** 2:
        return True
    return False


def png(size: int) -> bytes:
    def chunk(kind: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + kind
            + data
            + struct.pack(">I", zlib.crc32(kind + data) & 0xFFFFFFFF)
        )

    samples = 4
    inv_samples = 1.0 / (samples * samples)
    scale = 64.0 / size
    border_half_width = 0.625

    rows = bytearray()
    for y in range(size):
        rows.append(0)
        for x in range(size):
            r_acc = 0.0
            g_acc = 0.0
            b_acc = 0.0
            a_acc = 0.0
            for sy in range(samples):
                py = (y + (sy + 0.5) / samples) * scale
                for sx in range(samples):
                    px = (x + (sx + 0.5) / samples) * scale
                    dist = rounded_rect_sdf(px, py, 32.0, 32.0, 30.0, 30.0, 14.0)
                    if dist <= border_half_width:
                        if in_split_circle(px, py):
                            cr, cg, cb = GLYPH_FG
                        elif dist >= -border_half_width:
                            cr, cg, cb = BADGE_BORDER
                        else:
                            cr, cg, cb = BADGE_BG
                        r_acc += cr
                        g_acc += cg
                        b_acc += cb
                        a_acc += 1.0
            if a_acc > 0.0:
                r = round(r_acc / a_acc)
                g = round(g_acc / a_acc)
                b = round(b_acc / a_acc)
                a = round(255.0 * a_acc * inv_samples)
                rows.extend((r, g, b, a))
            else:
                rows.extend((0, 0, 0, 0))

    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(bytes(rows), 9))
        + chunk(b"IEND", b"")
    )


def main() -> None:
    (ROOT / "sapphire.svg").write_text(SVG, encoding="utf-8")
    directory = bytearray(struct.pack("<HHH", 0, 1, len(SIZES)))
    images = bytearray()
    offset = 6 + 16 * len(SIZES)
    for size in SIZES:
        image = png(size)
        (ROOT / f"logo-{size}.png").write_bytes(image)
        directory.extend(
            struct.pack(
                "<BBBBHHII",
                size % 256,
                size % 256,
                0,
                0,
                1,
                32,
                len(image),
                offset,
            )
        )
        images.extend(image)
        offset += len(image)
    (ROOT / "sapphire.ico").write_bytes(directory + images)


if __name__ == "__main__":
    main()
