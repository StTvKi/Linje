"""Check the public product names, help and relative links without network access."""

import json
import plistlib
import re
import shlex
import struct
import subprocess
import unittest
from pathlib import Path
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parents[1]
GUIDES = {
    "Linje Writer": "help/user-guide",
    "Linje Binder": "help/user-guide",
    "Linje Solve": "help/calculations",
    "Linje Layout": "GUIDE",
}


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def prose(path):
    # A Markdown example can itself contain code fences or sample image links.
    fence = None
    for line in read(path).splitlines():
        if fence:
            if line.strip() == fence:
                fence = None
        elif match := re.match(r"^(`{3,})", line):
            fence = match[1]
        else:
            yield re.sub(r"`[^`]*`", "", line)


class Documentation(unittest.TestCase):
    def test_license_and_build_label(self):
        title, credit = read("LICENSE").splitlines()[:2]
        self.assertEqual(title, "Linje Community License 1.0")
        self.assertEqual(credit, "Copyright (c) 2026 StTvKi")
        self.assertIn(f"[{title}](LICENSE)", read("README.md"))
        self.assertTrue(read("RELEASE_NOTES.md").startswith("# Linje development build"))
        for name in GUIDES:
            self.assertIn(f"[{title}](../LICENSE)", read(Path(name) / "README.md"))

    def test_products(self):
        result = subprocess.check_output(
            ["cargo", "metadata", "--locked", "--offline", "--no-deps", "--format-version", "1"],
            cwd=ROOT,
        )
        packages = {p["name"]: p for p in json.loads(result)["packages"]}
        for name, guide in GUIDES.items():
            with self.subTest(product=name):
                product = ROOT / name
                package = packages[name.lower().replace(" ", "-")]
                # With eframe defaults off, Copy/Cut still emit CopyText even when
                # only an in-process clipboard is available. Native Paste reads the OS.
                eframe = next(d for d in package["dependencies"] if d["name"] == "eframe")
                self.assertIn("clipboard", eframe["features"])
                version = package["version"]
                info = plistlib.loads((product / "macOS/Info.plist").read_bytes())
                self.assertEqual(info["CFBundleName"], name)
                self.assertEqual(info["CFBundleDisplayName"], name)
                self.assertEqual(info["CFBundleExecutable"], package["name"])
                self.assertEqual(info["CFBundleIconFile"], name + ".icns")
                formats = {"Linje Solve": ["solve", "tall"], "Linje Layout": ["layout", "folio"]}
                if name in formats:
                    declaration, = info["UTExportedTypeDeclarations"]
                    tags = declaration["UTTypeTagSpecification"]
                    self.assertEqual(tags["public.filename-extension"], formats[name])
                self.assertEqual(info["CFBundleVersion"], version)
                self.assertEqual(info["CFBundleShortVersionString"], version.split("-")[0])
                self.assertIn(f"[{name} {version}]", read("BUILD.md"))
                self.assertEqual((product / package["license_file"]).resolve(), ROOT / "LICENSE")
                overview = read(product / "README.md")
                self.assertIn(f"Version {version} ·", overview)
                self.assertIn(f"**{name} {version}**", read("README.md"))
                self.assertIn(f"{name} {version}", read("RELEASE_NOTES.md").splitlines()[2])
                self.assertIn(package["description"], read("README.md"))
                self.assertIn(package["description"], overview)
                for link in ("../LICENSE", "../legal/THIRD-PARTY.txt", "../BUILD.md"):
                    self.assertIn(f"]({link})", overview)
                for suffix, title, notices in [
                    (".md", f"{name} User Guide", "Third-Party Licenses"),
                    ("-nb.md", f"Brukerveiledning for {name}", "Tredjepartslisenser"),
                ]:
                    self.assertIn(f"]({guide}{suffix})", overview)
                    help_text = read(product / (guide + suffix))
                    self.assertEqual(help_text.splitlines()[0], "# " + title)
                    self.assertIn(notices, help_text)
                    self.assertNotIn("{spelling-", help_text)

    def test_appearance_choices(self):
        for name, guide in GUIDES.items():
            for suffix, section, choices in [
                (".md", "Appearance", ("System", "Light", "Dark", "High contrast", "Midnight", "Office")),
                ("-nb.md", "Utseende", ("System", "Lys", "Mørk", "Høy kontrast", "Midnatt", "Kontor")),
            ]:
                with self.subTest(product=name, language=suffix):
                    help_text = read(Path(name) / (guide + suffix))
                    self.assertIn(f"## {section}", help_text)
                    for choice in choices:
                        self.assertIn(f"**{choice}**", help_text)

    def test_windows_icons(self):
        for name in GUIDES:
            with self.subTest(product=name):
                base = ROOT / "Shared/assets/Writer" if name == "Linje Writer" else ROOT / name / "assets" / name
                ico = base.with_suffix(".ico").read_bytes()
                sizes = (16, 20, 24, 32, 40, 48, 64, 128, 256)
                self.assertEqual(struct.unpack_from("<HHH", ico), (0, 1, len(sizes)))
                for index, size in enumerate(sizes):
                    w, h, _, _, planes, depth, length, start = struct.unpack_from(
                        "<BBBBHHII", ico, 6 + 16 * index)
                    self.assertEqual((w or 256, h or 256, planes, depth), (size, size, 1, 32))
                    png = ico[start:start + length]
                    self.assertEqual(len(png), length)
                    self.assertEqual(png[:8], b"\x89PNG\r\n\x1a\n")
                    self.assertEqual(struct.unpack_from(">II", png, 16), (size, size))
                    if size == 16:
                        self.assertEqual(png, base.with_name(base.name + "-16.png").read_bytes())

    def test_links(self):
        documents = [ROOT / "README.md", ROOT / "BUILD.md", ROOT / "RELEASE_NOTES.md"]
        for name, guide in GUIDES.items():
            product = ROOT / name
            documents.append(product / "README.md")
            documents.extend(product / (guide + suffix) for suffix in (".md", "-nb.md"))
        documents.extend((ROOT / "Linje Layout").glob("SYNTAX*.md"))
        documents.extend((ROOT / "Linje Writer/help").glob("markdown*.md"))
        for path in documents:
            for line in prose(path):
                for link in re.findall(r"\]\(([^)]+)\)", line):
                    url = urlsplit(link)
                    if url.scheme or url.netloc:
                        continue
                    with self.subTest(source=path.name, link=link):
                        target = path.parent / unquote(url.path) if url.path else path
                        self.assertTrue(target.exists(), target)
                        if url.fragment:
                            headings = [
                                re.sub(r"[^\w -]", "", h.lstrip("# ").lower()).replace(" ", "-")
                                for h in prose(target) if h.startswith("#")
                            ]
                            self.assertIn(url.fragment, headings)

    def test_example_launches_use_copies(self):
        build = read("BUILD.md")
        for name in GUIDES:
            package = name.lower().replace(" ", "-")
            self.assertIn(f"`cargo run --locked -p {package}`", build)
        # Opening tracked examples directly lets Auto Save change regression fixtures.
        for command in re.findall(r"`cargo run --locked -p linje-\w+ -- ([^`]+)`", build):
            for path in shlex.split(command):
                self.assertTrue((ROOT / path).exists(), path)
                self.assertNotIn("examples", Path(path).parts, path)
        for doc in (build, read("README.md")):
            self.assertIn("Help → Open Example Notebook", doc)
            self.assertIn("Help → Create Example Folder…", doc)
            self.assertIn("](Linje%20Solve/examples/Studio.solve)", doc)

    def test_editor_menu_names(self):
        for suffix, copy, old, example in [
            ("", "Edit → Copy Document as Markdown", "Copy as Markdown", "Help → Open Example Notebook"),
            ("-nb", "Rediger → Kopier dokument som Markdown", "Kopier som Markdown", "Hjelp → Åpne eksempelnotatbok"),
        ]:
            writer = read(f"Linje Writer/help/user-guide{suffix}.md")
            solve = read(f"Linje Solve/help/calculations{suffix}.md")
            for guide in (writer, solve):
                self.assertIn(copy, guide)
                self.assertNotIn(f"**{old}**", guide)
            self.assertIn(example, solve)
        self.assertIn("Edit → Copy Document as Markdown", read("Linje Writer/README.md"))

    def test_tall_examples(self):
        def inputs(filename):
            sections = json.loads(read("Linje Solve/assets/" + filename))["sections"]
            return [[row[0] for row in section["examples"]] for section in sections]

        self.assertEqual(inputs("guide.json"), inputs("guide-nb.json"))


if __name__ == "__main__":
    unittest.main()
