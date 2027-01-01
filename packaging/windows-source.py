"""Create a reproducible source transfer without build outputs or local state."""
import re
import tempfile
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

root = Path(__file__).resolve().parents[1]
paths = set()
for pattern in (
    "README.md", "RELEASE_NOTES.md", "BUILD.md", "LICENSE", "legal/THIRD-PARTY.txt",
    ".cargo/config.toml", "Cargo.toml", "Cargo.lock", "BYGG.cmd", "Bygg.ps1",
    "test.sh", "build.sh", "packaging/make-icns.py", "packaging/make-icons.py",
    "packaging/Icons.swift", "packaging/CheckIcon.swift",
    "packaging/macos_install.py", "packaging/test_macos_install.py", "packaging/test_mcp.py",
    "packaging/windows-source.py", "packaging/notices.rs", "packaging/release.rs", "packaging/resources.rs",
    "packaging/app.manifest", "packaging/audit.py", "packaging/test_audit.py",
    "packaging/test_documentation.py", "packaging/test_docx.py", "packaging/prepare-cmaps.py",
    "Shared/palette.json", "Shared/build.rs",
    "Shared/tests/display_language.rs",
    "Shared/tests/fixtures/font-audit.md", "Shared/tests/fixtures/math.md", "Shared/tests/fixtures/pagination.md",
    "Shared/tests/compare-pdf-samples.swift", "Shared/tests/inspect-pdf-accessibility.swift",
    "Shared/tests/inspect-pdf-columns.swift", "Shared/tests/inspect-pdf-fonts.swift",
    *(f"Shared/assets/Adobe-{name}-UCS2.cmap.z" for name in ("Japan1", "Korea1", "KR", "GB1", "CNS1")),
    "Shared/assets/feature.md", "Shared/examples/sidebar.rs",
    "Shared/assets/sRGB-v2-magic.icc",
    "Shared/assets/latinmodern-math.otf",
    *(f"{base}{suffix}" for base in ("Shared/assets/Writer", "Linje Solve/assets/Linje Solve",
                                      "Linje Binder/assets/Linje Binder", "Linje Layout/assets/Linje Layout")
      for suffix in (".png", "-16.png", ".ico")),
    "Linje Binder/examples/01 - Document control.md", "Linje Binder/examples/02 - Team onboarding.md",
    "Linje Binder/examples/03 - Workshop schedule.md", "Linje Binder/examples/04 - Handover.md",
    "Linje Solve/assets/guide.json",
    "Linje Layout/build.rs",
    *(f"{app}/README.md" for app in ("Linje Writer", "Linje Binder", "Linje Solve", "Linje Layout")),
    "Linje Layout/GUIDE.md",
    "Linje Layout/SYNTAX.md",
    "Linje Layout/GUIDE-nb.md",
    "Linje Layout/SYNTAX-nb.md",
    "Linje Layout/macOS/Panels.m",
    "Linje Layout/macOS/prepare-notarization.sh",
    "Linje Layout/examples/Tour.layout",
    "Linje Layout/templates/Corporate.layout",
    "Linje Layout/templates/Editorial.layout",
    "Linje Layout/templates/Minimal.layout",
    "Linje Layout/templates/covers/Contemporary.layout",
    "Linje Layout/templates/covers/Signature.layout",
    "Linje Layout/templates/covers/Corporate.layout",
    "Linje Layout/templates/covers/Editorial.layout",
    "Linje Layout/templates/covers/Literary.layout",
    "Linje Layout/templates/covers/Technical.layout",
    "Linje Layout/templates/covers/Journal.layout",
    "Linje Layout/tests/PDFCheck.swift",
    "Linje Layout/tests/Panels.m",
    "Linje Layout/tests/fixtures/Between.layout",
    "Linje Layout/tests/fixtures/Boxes.md",
    "Linje Layout/tests/fixtures/Colors.layout",
    "Linje Layout/tests/fixtures/Edges.layout",
    "Linje Layout/tests/fixtures/Flow.md",
    "Linje Layout/tests/fixtures/Harbour.layout",
    "Linje Layout/tests/fixtures/Harbour.md",
    "Linje Layout/tests/fixtures/InstalledFonts.layout",
    "Linje Layout/tests/fixtures/Layers.layout",
    "Linje Layout/tests/fixtures/Rotation.layout",
    "Linje Layout/tests/fixtures/Rows.md",
    "Linje Layout/tests/fixtures/ShapeBackground.layout",
    "Linje Layout/tests/fixtures/ShapeEdits.layout",
    "Linje Layout/tests/fixtures/SharedValues.layout",
    "Linje Layout/tests/fixtures/Studio.layout",
    "Linje Layout/tests/fixtures/Typography.layout",
    "Linje Layout/tests/panels.sh",
    "Linje Layout/tests/verify.sh",

    "Linje Writer/help/markdown-nb.md",
    "Linje Writer/help/user-guide-nb.md",
    "Linje Binder/help/user-guide-nb.md",
    "Linje Solve/assets/guide-nb.json",
    *(f"Linje Solve/examples/{name}.{ext}" for name in ("Measurements", "Studio") for ext in ("solve", "md")),
    "Linje Writer/help/markdown.md", "Linje Writer/help/user-guide.md",
    "Linje Binder/help/user-guide.md", "Linje Solve/help/calculations.md", "Linje Solve/help/calculations-nb.md",
    *(f"{package}/{part}" for package in ("Linje Writer", "Linje Binder", "Linje Solve", "Linje Layout", "Shared", "Shared/core")
      for part in ("Cargo.toml", "src/**/*.rs")),
    *(f"{app}/{part}" for app in ("Linje Writer", "Linje Binder", "Linje Solve", "Linje Layout")
      for part in ("macOS/Info.plist", "build.sh", "BYGG.cmd")),
):
    matches = [
        path for path in root.glob(pattern)
        if "*" not in pattern or (
            not any(part.startswith(".") or part in {"target", "dist", "local", "Recovery"}
                    for part in path.relative_to(root).parts)
            and not re.search(r" (?:[0-9]+|\([0-9]+\))\.rs$", path.name)
        )
    ]
    if not matches:
        raise FileNotFoundError(pattern)
    paths.update(matches)

out = root / "dist" / "Linje-Windows.zip"
out.parent.mkdir(exist_ok=True)
tmp = out.with_suffix(".tmp")
with ZipFile(tmp, "w") as archive:
    for path in sorted(paths):
        if path.is_symlink() or root not in path.resolve().parents:
            raise ValueError(path)
        entry = ZipInfo("Linje/" + path.relative_to(root).as_posix())
        entry.create_system = 3
        entry.external_attr = (0o100755 if path.suffix == ".sh" else 0o100644) << 16
        archive.writestr(entry, path.read_bytes(), compress_type=ZIP_DEFLATED)
with ZipFile(tmp) as archive:
    for path in paths:
        if archive.read("Linje/" + path.relative_to(root).as_posix()) != path.read_bytes():
            raise ValueError(path)
if out.is_file() and tmp.read_bytes() == out.read_bytes():
    tmp.unlink()
else:
    tmp.replace(out)

# Synced folders can leave a second copy of an earlier transfer. Keep it
# outside dist, just as the macOS build does for numbered app archives.
previous = None
for item in out.parent.iterdir():
    if (item.is_symlink() or not item.is_file()
            or not re.fullmatch(r"Linje-Windows(?: ?[0-9]+| \([0-9]+\))\.zip", item.name)):
        continue
    if previous is None:
        (root / "target").mkdir(exist_ok=True)
        previous = Path(tempfile.mkdtemp(prefix="previous.", dir=root / "target"))
    saved = previous / (item.name + ".previous")
    item.rename(saved)
    print(f"Moved {item.name} out of dist to {saved}")
print(f"{out} ({len(paths)} files)")
