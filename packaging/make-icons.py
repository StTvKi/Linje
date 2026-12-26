"""Generate Windows icon assets from each application's macOS master PNG."""
import struct
import subprocess
import tempfile
from pathlib import Path


def make_icon(base):
    sizes = (16, 32, 48, 64, 256)
    table = struct.pack("<HHH", 0, 1, len(sizes))
    offset = 6 + 16 * len(sizes)
    body = b""
    with tempfile.TemporaryDirectory() as directory:
        output = Path(directory) / "icon.png"
        for size in sizes:
            subprocess.run(["sips", "-z", str(size), str(size), base.with_suffix(".png"),
                            "--out", output], check=True, stdout=subprocess.DEVNULL)
            png = output.read_bytes()
            table += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0,
                                 1, 32, len(png), offset)
            body += png
            offset += len(png)
    dest = base.with_suffix(".ico")
    if not dest.exists() or dest.read_bytes() != table + body:
        dest.write_bytes(table + body)


if __name__ == "__main__":
    root = Path(__file__).resolve().parent.parent
    make_icon(root / "Shared/assets/Writer")
    for app in ("Linje Solve", "Linje Binder", "Linje Layout"):
        make_icon(root / app / "assets" / app)
