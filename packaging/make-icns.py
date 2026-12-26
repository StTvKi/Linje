"""Package the PNG sizes for the macOS application icon."""

import struct
import sys
from pathlib import Path


ICON_REPRESENTATIONS = {
    b"icp4": "icon_16x16.png",
    b"ic11": "icon_16x16@2x.png",
    b"icp5": "icon_32x32.png",
    b"ic12": "icon_32x32@2x.png",
    b"ic07": "icon_128x128.png",
    b"ic13": "icon_128x128@2x.png",
    b"ic08": "icon_256x256.png",
    b"ic14": "icon_256x256@2x.png",
    b"ic09": "icon_512x512.png",
    b"ic10": "icon_512x512@2x.png",
}


def record(kind: bytes, data: bytes) -> bytes:
    return struct.pack(">4sI", kind, len(data) + 8) + data


iconset, destination = map(Path, sys.argv[1:])
representations = b"".join(
    record(kind, (iconset / filename).read_bytes())
    for kind, filename in ICON_REPRESENTATIONS.items()
)
destination.write_bytes(record(b"icns", representations))
