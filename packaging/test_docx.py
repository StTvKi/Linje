"""Check the packages produced by Linje Writer and Solve's ARK_DOCX_SAMPLES tests, offline."""
import posixpath
import sys
from pathlib import Path
from xml.etree import ElementTree as ET
from zipfile import ZipFile

W = "{http://schemas.openxmlformats.org/wordprocessingml/2006/main}"
R = "{http://schemas.openxmlformats.org/officeDocument/2006/relationships}"
WP = "{http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing}"


def require(condition, detail):
    if not condition:
        raise ValueError(detail)


def unique(values, label):
    items = list(values)
    require(None not in items and len(set(items)) == len(items), f"Missing or duplicate {label}")
    return set(items)


def relationships(parts, names):
    """Resolve against the owning part. IDs are local, even for a shared image."""
    targets = {}
    for path, tree in parts.items():
        if not path.endswith(".rels"):
            continue
        folder, filename = posixpath.split(path)
        base = posixpath.dirname(folder)
        owner = posixpath.join(base, filename[:-5])
        require(not owner or owner in names, f"Missing owner of {path}")
        unique((rel.get("Id") for rel in tree), f"relationship ID in {path}")
        for rel in tree:
            target = rel.attrib["Target"]
            kind = rel.attrib["Type"].rsplit("/", 1)[-1]
            if rel.get("TargetMode") == "External":
                require(kind == "hyperlink" and target.partition(":")[0].lower() in
                        {"https", "http", "mailto"}, f"Unexpected external target in {path}")
            else:
                target = posixpath.normpath(posixpath.join(base, target))
                require(target in names, f"Broken target {target} in {path}")
                if kind == "image":
                    require(target.startswith("word/media/"), f"Unexpected image in {path}")
            targets[owner, rel.attrib["Id"]] = (kind, target)
    return targets


def check(path):
    with ZipFile(path) as archive:
        names = unique(archive.namelist(), "package entry")
        require(archive.testzip() is None, "Bad ZIP checksum")
        parts = {p: ET.fromstring(archive.read(p)) for p in names if p.endswith((".xml", ".rels"))}
        for name in names:
            if name.startswith("word/media/"):
                with archive.open(name) as image:
                    require(image.read(8) == b"\x89PNG\r\n\x1a\n", f"Invalid PNG in {name}")

    rels = relationships(parts, names)
    require(rels.get(("", "document")) == ("officeDocument", "word/document.xml"),
            "Invalid main document relationship")
    types = parts["[Content_Types].xml"]
    defaults = {node.get("Extension") for node in types if "Extension" in node.attrib}
    overrides = {node.get("PartName").lstrip("/") for node in types if "PartName" in node.attrib}
    require(overrides <= names, f"Content types for missing parts {overrides - names}")
    for name in names - {"[Content_Types].xml"}:
        if name.endswith(".xml"):
            require(name in overrides, f"Missing specific content type for {name}")
        else:
            require(name.rsplit(".", 1)[-1] in defaults, f"Missing default content type for {name}")
    doc = parts["word/document.xml"]
    styles = unique((s.get(W + "styleId") for s in parts["word/styles.xml"].iter(W + "style")), "style")
    bookmarks = unique((b.get(W + "name") for b in doc.iter(W + "bookmarkStart")), "bookmark name")
    starts = unique((b.get(W + "id") for b in doc.iter(W + "bookmarkStart")), "bookmark start")
    ends = unique((b.get(W + "id") for b in doc.iter(W + "bookmarkEnd")), "bookmark end")
    require(starts == ends, "Unmatched bookmarks")
    for tag in ("footnote", "endnote"):
        refs = unique((r.get(W + "id") for r in doc.iter(W + tag + "Reference")), tag + " reference")
        library = parts.get(f"word/{tag}s.xml", ())
        definitions = unique((n.get(W + "id") for n in library if not n.get(W + "type")), tag)
        require(refs == definitions, f"Mismatched {tag} references and definitions")

    drawings = []
    for name, part in parts.items():
        if not name.startswith("word/") or not name.endswith(".xml"):
            continue
        for node in part.iter():
            if node.tag == WP + "docPr":
                drawings.append(node.get("id"))
            if node.tag in {W + "pStyle", W + "rStyle", W + "basedOn", W + "next"}:
                require(node.get(W + "val") in styles, f"Unknown style in {name}")
            if W + "anchor" in node.attrib:
                require(node.get(W + "anchor") in bookmarks, f"Missing link target in {name}")
            field = node.get(W + "instr", "").split()
            if node.tag == W + "instrText":
                tokens = (node.text or "").split()
                if tokens[:1] == ["TOC"] and r"\b" in tokens:
                    index = tokens.index(r"\b") + 1
                    require(index < len(tokens) and tokens[index] in bookmarks, f"Missing TOC scope in {name}")
            if field and field[0] == "NOTEREF":
                require(len(field) > 1 and field[1] in bookmarks, f"Broken NOTEREF in {name}")
            for key in (R + "id", R + "embed"):
                if key in node.attrib:
                    rel = rels.get((name, node.attrib[key]))
                    expected = "image" if key == R + "embed" else node.tag.removeprefix(W).removesuffix("Reference")
                    require(rel and rel[0] == expected, f"Invalid {expected} relationship {node.attrib[key]} in {name}")
    unique(drawings, "picture ID")


def main(folder):
    samples = sorted(folder.glob("*.docx"))
    require((folder / "Feltarbeid ø.docx") in samples, "Missing combined Linje Writer DOCX sample")
    for path in samples:
        try:
            check(path)
        except (KeyError, ValueError, ET.ParseError) as error:
            raise SystemExit(f"{path.name}: {error}") from error
    print(f"Linje DOCX checks passed for {len(samples)} packages")


if __name__ == "__main__":
    main(Path(sys.argv[1]))
