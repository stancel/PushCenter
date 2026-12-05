#!/usr/bin/env python3
"""Pack rendered PNG icons into a Windows .ico (PNG-compressed entries).

Usage: make-ico.py HICOLOR_DIR OUT.ico
HICOLOR_DIR is the output of render-icons.sh (hicolor/NxN/apps/<id>.png).
Standard library only.
"""
import pathlib
import struct
import sys

APP_ID = "io.github.stancel.PushCenter"
SIZES = [16, 24, 32, 48, 64, 128, 256]


def main() -> None:
    root = pathlib.Path(sys.argv[1])
    out = pathlib.Path(sys.argv[2])
    images = [(n, (root / f"{n}x{n}" / "apps" / f"{APP_ID}.png").read_bytes()) for n in SIZES]
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = len(header) + 16 * len(images)
    entries, blobs = b"", b""
    for size, data in images:
        dim = 0 if size >= 256 else size  # 0 means 256 in the ICO format
        entries += struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(data), offset)
        blobs += data
        offset += len(data)
    out.write_bytes(header + entries + blobs)
    print(f"wrote {out} ({len(images)} sizes)")


if __name__ == "__main__":
    main()
