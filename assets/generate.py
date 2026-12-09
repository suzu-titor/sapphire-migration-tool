"""Regenerate Sapphire's flat split-circle SVG, PNG sizes and Windows icon."""
from pathlib import Path
import struct
import zlib

ROOT = Path(__file__).resolve().parent
SIZES = (16, 24, 32, 48, 64, 128, 256)
SVG = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" role="img" aria-label="Sapphire">
  <path fill="#CBA6F7" d="M29 13A22 22 0 0 0 29 57Z"/>
  <path fill="#B4BEFE" d="M35 7A22 22 0 0 1 35 51Z"/>
</svg>
"""


def png(size):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    rows = bytearray()
    for y in range(size):
        rows.append(0)
        for x in range(size):
            coverage = [0, 0]
            for sy in range(4):
                for sx in range(4):
                    px = (x + (sx + 0.5) / 4) * 64 / size
                    py = (y + (sy + 0.5) / 4) * 64 / size
                    if px <= 29 and (px - 29) ** 2 + (py - 35) ** 2 <= 22 ** 2:
                        coverage[0] += 1
                    if px >= 35 and (px - 35) ** 2 + (py - 29) ** 2 <= 22 ** 2:
                        coverage[1] += 1
            left, right = coverage
            total = left + right
            if total:
                rgb = [(a * left + b * right) // total for a, b in zip((203, 166, 247), (180, 190, 254))]
                rows.extend((*rgb, round(255 * total / 16)))
            else:
                rows.extend((0, 0, 0, 0))
    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


def main():
    (ROOT / "sapphire.svg").write_text(SVG, encoding="utf-8")
    directory = bytearray(struct.pack("<HHH", 0, 1, len(SIZES)))
    images = bytearray()
    offset = 6 + 16 * len(SIZES)
    for size in SIZES:
        image = png(size)
        (ROOT / f"logo-{size}.png").write_bytes(image)
        directory.extend(struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(image), offset))
        images.extend(image)
        offset += len(image)
    (ROOT / "sapphire.ico").write_bytes(directory + images)


if __name__ == "__main__":
    main()
