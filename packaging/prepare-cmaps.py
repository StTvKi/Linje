"""Prepare local Adobe pdf2unicode resources for inclusion in Linje."""
import re
import sys
import zlib
from pathlib import Path

ASSETS = Path(__file__).resolve().parents[1] / "Shared/assets"
BLOCK = re.compile(rb"(?m)^(\d+) beginbfrange\n((?:<[^\n]+\n)+)endbfrange\n")


def split_ranges(match):
    # Some readers increment only the final destination byte. Keep the
    # original sequence of UTF-16 values but start a new range at each carry.
    rows = match[2].splitlines()
    if len(rows) != int(match[1]):
        raise ValueError("Unexpected bfrange count")
    result = []
    for row in rows:
        a, b, target = (s.strip(b"<>") for s in row.split())
        first, last, value = int(a, 16), int(b, 16), int(target, 16)
        if first > last or len(target) not in (4, 8):
            raise ValueError(row)
        if (value & 255) + last - first <= 255:
            result.append(row)
            continue
        while first <= last:
            size = min(256 - (value & 255), last - first + 1)
            result.append(f"<{first:04x}> <{first+size-1:04x}> <{value:0{len(target)}x}>".encode())
            first += size
            value += size
    blocks = []
    for start in range(0, len(result), 100):
        group = result[start:start + 100]
        blocks.extend([f"{len(group)} beginbfrange".encode(), *group, b"endbfrange"])
    return b"\n".join(blocks) + b"\n"


def prepare(directory):
    for collection in ("Japan1", "Korea1", "KR", "GB1", "CNS1"):
        name = f"Adobe-{collection}-UCS2"
        data = (directory / name).read_bytes()
        output, count = BLOCK.subn(split_ranges, data)
        if not count or count != data.count(b"beginbfrange"):
            raise ValueError(f"Unexpected range syntax in {name}")
        (ASSETS / (name + ".cmap.z")).write_bytes(zlib.compress(output, 9))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit("Usage: python3 packaging/prepare-cmaps.py /path/to/pdf2unicode")
    prepare(Path(sys.argv[1]))
