"""Exercise the four local stdio servers against disposable UTF-8 files."""
import atexit
import base64
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from contextlib import ExitStack
from pathlib import Path
from zipfile import ZipFile

root = Path(__file__).resolve().parent.parent
smoke = "--smoke" in sys.argv
if smoke:
    sys.argv.remove("--smoke")
if len(sys.argv) > 2 or not __debug__:
    raise SystemExit("Run test_mcp.py [--smoke] [binary-directory] with assertions enabled.")

metadata = subprocess.check_output(
    ["cargo", "metadata", "--locked", "--offline", "--no-deps", "--format-version", "1"],
    cwd=root,
)
versions = {p["name"]: p["version"] for p in json.loads(metadata)["packages"]}

# Keep even the real release binaries away from the user's settings and history.
scratch = tempfile.TemporaryDirectory(prefix="Linje test ø ")
atexit.register(scratch.cleanup)
home = Path(scratch.name)
environment = os.environ.copy()
if sys.platform == "win32":
    environment["LOCALAPPDATA"] = str(home)
else:
    environment["CFFIXED_USER_HOME"] = str(home)


def executable(app):
    package = app.lower().replace(" ", "-")
    if len(sys.argv) == 2:
        directory = Path(sys.argv[1]).resolve()
        if sys.platform == "win32":
            installed = directory / app / (app + ".exe")
            return installed if installed.is_file() else directory / (package + ".exe")
        return directory / package
    if sys.platform != "win32":
        return root / "dist/macos" / (app + ".app") / "Contents/MacOS" / package
    # Use the verified ZIP, never a similarly named executable on PATH.
    out = home / app / (app + ".exe")
    if not out.exists():
        directory = root / "dist/windows"
        archive = directory / f"{app}-{versions[package]}-windows-x64.zip"
        found = list(directory.glob(app + "-*-windows-x64.zip"))
        if found != [archive]:
            raise SystemExit(f"Expected only {archive.name} in {directory}, found {[p.name for p in found]}. "
                             "Rebuild with BYGG.cmd before testing.")
        with ZipFile(archive) as z:
            member, = [n for n in z.namelist() if n.replace("\\", "/") == app + "/" + out.name]
            out.parent.mkdir(exist_ok=True)
            out.write_bytes(z.read(member))
    return out


def check_pdf_details(proof, file, creator):
    report = proof["pdf_details"]
    assert report["metadata"]["Creator"] == creator, report
    assert report["language"] in ("nb", "en")
    assert report["fonts"] and not report["missing_embedded_fonts"], report
    assert report["fonts_without_to_unicode"] == [], report
    assert report["tagged"], report
    assert report["headings"]["level_jumps"] == 0, report
    assert report["headings"]["first_jump"] is None, report
    if creator == "Linje Layout" and sum(report["headings"]["by_level"]):
        assert report["bookmarks"], report
    assert report["xmp"]
    data = file.read_bytes()
    if creator == "Linje Writer":
        assert b"/S/Formula" in data and b"/Alt" in data
        if sys.platform == "darwin":
            # Krilla puts the replacement text inside a compressed page stream.
            assert b"/ActualText" in data
    assert b"/DisplayDocTitle true" in data
    start = data.index(b"<x:xmpmeta")
    end = data.index(b"</x:xmpmeta>", start) + len(b"</x:xmpmeta>")
    xmp = ET.fromstring(data[start:end])
    assert xmp.findtext(".//{http://ns.adobe.com/xap/1.0/}CreatorTool") == creator
    assert xmp.findtext(".//{http://ns.adobe.com/pdf/1.3/}Producer")
    for field in ("CreateDate", "ModifyDate"):
        assert xmp.findtext(".//{http://ns.adobe.com/xap/1.0/}" + field).endswith("Z")
    assert xmp.findtext(".//{http://purl.org/dc/elements/1.1/}title//{*}li") == report["metadata"]["Title"]


def check_archive(call, folder, name, **source):
    path = name + "-archive.pdf"
    call("export_pdf", pdf_path=path, pdf_a="yes", fail=True, **source)
    assert not (folder / path).exists()
    call("export_pdf", pdf_path=path, pdf_a=True, **source)
    proof = call("inspect_pdf", path=path)
    check_pdf_details(proof, folder / path, name)
    assert proof["pdf_details"]["print"] is None, proof
    assert proof["pdf_details"]["preflight"] is None, proof
    verify_archive(folder / path)
    check_press(call, folder, name, **source)


def check_press(call, folder, name, **source):
    dest = folder / (name + "-print.pdf")
    invalid = folder / "Skjerm.icc"
    invalid.write_bytes((root / "Shared/assets/sRGB-v2-magic.icc").read_bytes())
    for profile in (invalid.name, ".hidden.icc", "../outside.icm", "bad.txt"):
        call("export_pdf", pdf_path=dest.name, pdf_x_icc=profile, fail=True, **source)
    assert not dest.exists()
    fixture = os.environ.get("ARK_CMYK_PROFILE")
    if not fixture and sys.platform == "darwin":
        fixture = "/System/Library/ColorSync/Profiles/Generic CMYK Profile.icc"
    if not fixture:
        return
    profile = folder / "Trykk blå.icm"
    profile.write_bytes(Path(fixture).read_bytes())
    args = dict(source, pdf_path=dest.name, pdf_x_icc=profile.name)
    call("export_pdf", **args, pdf_a=True, fail=True)
    assert not dest.exists()
    saved = call("export_pdf", **args)
    proof = call("inspect_pdf", path=dest.name)
    check_pdf_details(proof, dest, name)
    scan = proof["pdf_details"]["preflight"]
    assert scan["advisory_ppi"] == 300 and scan["incomplete_pages"] == [], scan
    report = proof["pdf_details"]["print"]
    assert report["pdfx_version"] == "PDF/X-4" and report["pdfx_intents"] == 1, report
    assert report["output_condition"] == profile.stem, report
    assert report["profile"]["supported_cmyk"] and report["profile"]["components"] == 4, report
    assert report["profile"]["sha256"] == hashlib.sha256(profile.read_bytes()).hexdigest(), report
    assert report["trim_box_pages"] == report["trim_matches_media_pages"] == proof["pages"], report
    assert report["bleed_box_pages"] == 0, report
    assert not proof["pdf_details"]["links"]
    data = dest.read_bytes()
    assert data.startswith(b"%PDF-1.6") and profile.read_bytes() in data
    assert b"/GTS_PDFX" in data and b"/DefaultRGB" in data
    assert data.count(b"/TrimBox") == proof["pages"] and b"/Annots" not in data
    assert b"/GTS_PDFA1" not in data and b"<pdfaid:part>" not in data
    xmp = ET.fromstring(data[data.index(b"<x:xmpmeta"):data.index(b"</x:xmpmeta>")+len(b"</x:xmpmeta>")])
    assert xmp.findtext(".//{http://www.npes.org/pdfx/ns/id/}GTS_PDFXVersion") == "PDF/X-4"
    if name == "Linje Layout":
        # Check rendered colours through a translucent layer in the print copy.
        layers = folder / "Layers.layout"
        layers.write_bytes((root / "Linje Layout/tests/fixtures/Layers.layout").read_bytes())
        printed = folder / "Layers.layout.pdf"
        call("export_pdf", path=layers.name, pdf_path=printed.name, pdf_x_icc=profile.name)
        detail = call("inspect_pdf", path=printed.name)["pdf_details"]
        assert detail["print"] == report
        assert detail["preflight"]["transparency_pages"] == [1], detail
        # A known 72 x 72 image at one inch, in a transparent group.
        import struct
        import zlib
        def chunk(kind, data):
            return (struct.pack(">I", len(data)) + kind + data +
                    struct.pack(">I", zlib.crc32(kind + data)))
        header = struct.pack(">IIBBBBB", 72, 72, 8, 2, 0, 0, 0)
        pixels = (b"\0" + b"\x99\x22\x33" * 72) * 72
        (folder / "Photo.png").write_bytes(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) +
                                          chunk(b"IDAT", zlib.compress(pixels)) + chunk(b"IEND", b""))
        (folder / "Photo.layout").write_text(
            "Box\n  opacity: 70%\n  image: Photo.png\n  image height: 25.4\n  image alt: Test\n")
        call("export_pdf", path="Photo.layout", pdf_path="Photo.pdf", pdf_x_icc=profile.name)
        photo = call("inspect_pdf", path="Photo.pdf")["pdf_details"]["preflight"]
        assert photo["image_placements"] == 1 and photo["minimum_ppi"] in (71, 72), photo
        assert photo["low_ppi_pages"] == [1] and not photo["incomplete_pages"], photo
        assert "RGB" in photo["color_spaces"], photo
        # The pixel expectations belong to the system test profile. Another
        # press condition can change the appearance of transparent overlaps.
        if sys.platform == "darwin" and not os.environ.get("ARK_CMYK_PROFILE"):
            subprocess.run(["swift", root / "Linje Layout/tests/PDFCheck.swift", printed], check=True)

    # Reproduce a bad v4 transform with plausible but overlapping offsets.
    # The existing PDF must survive a failed replacement with its current revision.
    damaged = bytearray(profile.read_bytes())
    damaged[8:12] = b"\x04\x20\0\0"
    for pos in range(132, 132 + int.from_bytes(damaged[128:132], "big") * 12, 12):
        if damaged[pos:pos+4] == b"A2B0":
            start = int.from_bytes(damaged[pos+4:pos+8], "big")
            damaged[start:start+4] = b"mAB "
            for field in (12, 24, 28):
                damaged[start+field:start+field+4] = (32).to_bytes(4, "big")
            break
    profile.write_bytes(damaged)
    call("export_pdf", **args, pdf_revision=saved["pdf_revision"], fail=True)
    assert dest.read_bytes() == data
    profile.write_bytes(b"truncated")
    call("export_pdf", **args, pdf_revision=saved["pdf_revision"], fail=True)
    assert dest.read_bytes() == data
    invalid.unlink()
    profile.unlink()


def verify_archive(file):
    data = file.read_bytes()
    assert b"/GTS_PDFA1" in data and b"/DestOutputProfile" in data
    xmp = ET.fromstring(data[data.index(b"<x:xmpmeta"):data.index(b"</x:xmpmeta>")+len(b"</x:xmpmeta>")])
    ns = "{http://www.aiim.org/pdfa/ns/id/}"
    assert xmp.findtext(".//" + ns + "part") == "2"
    assert xmp.findtext(".//" + ns + "conformance") == "B"
    if validator := os.environ.get("ARK_VERAPDF"):
        report = subprocess.check_output([validator, "-f", "2b", "--format", "xml", file])
        result = ET.fromstring(report).find(".//validationReport")
        assert result is not None and result.get("isCompliant") == "true", report[:3000]


def stop_server(process):
    # Release the working directory before TemporaryDirectory removes it.
    if process.poll() is None:
        process.kill()
    process.wait()
    process.stdin.close()
    process.stdout.close()


def check_server(app, init):
    package = app.lower().replace(" ", "-")
    info = init["serverInfo"]
    assert info["name"] == package, (app, info)
    assert info["version"] == versions[package], (app, "expected", versions[package], "got", info)


def server(servers, app, folder):
    process = subprocess.Popen([executable(app), "--mcp"], cwd=folder, env=environment,
                               stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                               text=True, encoding="utf-8")

    servers.callback(stop_server, process)

    def request(method, **params):
        process.stdin.write(json.dumps(dict(jsonrpc="2.0", id=1, method=method, params=params)) + "\n")
        process.stdin.flush()
        return json.loads(process.stdout.readline())["result"]

    def call(tool, fail=False, **args):
        result = request("tools/call", name=tool, arguments=args)
        if bool(result.get("isError")) != fail:
            raise AssertionError((app, tool, result))
        if tool in ("preview", "preview_pdf") and not fail:
            assert result["content"][1]["mimeType"] == "image/png"
            if tool == "preview_pdf":
                png = base64.b64decode(result["content"][1]["data"], validate=True)
                assert png.startswith(b"\x89PNG\r\n\x1a\n"), (app, args)
                return png
        return result.get("structuredContent")

    init = request("initialize", protocolVersion="2025-06-18")
    check_server(app, init)
    tools = {tool["name"] for tool in request("tools/list")["tools"]}
    assert {"export_pdf", "inspect_pdf", "preview_pdf"} <= tools
    assert "inspect_pdf" in init["instructions"]
    assert ("save_document" in tools) == (app != "Linje Binder")
    assert ("create_project" in tools) == (app == "Linje Binder")
    assert ("set_membership" in tools) == (app == "Linje Binder")
    guide = call("guide")
    if app in ("Linje Writer", "Linje Solve"):
        sample = call("validate", source=guide["example_source"])
        assert sample["valid"], sample
        if app == "Linje Solve":
            assert "12" in sample["details"]["results"][-1]["result"], sample
        else:
            assert sample["details"]["settings"]["header"]["right"] == "{pdf.author}"
            assert not sample["details"]["field_suggestions"]
    return process, call


def check_background_server(process):
    # A hidden Dock icon is insufficient. Launch Services must not route
    # a later Finder launch to the stdio server instead of opening a window.
    if sys.platform == "darwin":
        subprocess.run(["swift", "-e", """
            import AppKit
            let pid = Int32(CommandLine.arguments.last!)!
            if let app = NSRunningApplication(processIdentifier: pid) {
                print("MCP server registered as an app", pid, app.activationPolicy.rawValue)
                exit(1)
            }
        """, str(process.pid)], check=True, timeout=60)
    assert process.poll() is None


def check_calculation_grid(call, **args):
    first = call("inspect_layout", **args)["layout"]
    regular, local = [], []
    for page in range(1, first["pages"] + 1):
        layout = first if page == 1 else call("inspect_layout", page=page, **args)["layout"]
        for element in layout["elements"]:
            text = element.get("text") or ""
            if text == "Basis":
                regular.append((page, element["bounds"]["x"]))
            elif text.startswith("Local"):
                local.append(element["bounds"]["x"])
    assert len(regular) > 4 and regular[0][0] == regular[1][0], regular
    assert regular[0][0] != regular[-1][0] and len({x for _, x in regular}) == 1, regular
    assert len(local) == 1 and local[0] != regular[0][1], local
    return regular[0][1], first["pages"]


def preview_shutdown(app, folder, widths):
    # Send EOF immediately after preview, with no later calls to mask teardown
    # failures. Check both the image and the actual process exit status.
    requests = [
        ("initialize", dict(protocolVersion="2025-06-18")),
        ("tools/list", {}),
        ("tools/call", dict(name="guide", arguments={})),
    ]
    requests.extend(("tools/call", dict(name="preview_pdf", arguments={
        "path": "Åpen prøve.pdf", "width": w})) for w in widths)
    data = "".join(json.dumps(dict(jsonrpc="2.0", id=i, method=m, params=p)) + "\n"
                   for i, (m, p) in enumerate(requests))
    run = subprocess.run([executable(app), "--mcp"], cwd=folder, env=environment,
                         input=data, text=True, encoding="utf-8", stdout=subprocess.PIPE,
                         timeout=45)
    # A process can deliver every image and still crash during shutdown.
    # Report both results, including partial replies on an abnormal exit.
    status = f"exit 0x{run.returncode & 0xffffffff:08X}"
    lines = run.stdout.splitlines()
    received = []
    try:
        for i, (width, line) in enumerate(zip(widths, lines[3:]), start=3):
            reply = json.loads(line)
            assert reply["id"] == i, "unexpected response ID"
            result = reply["result"]
            assert not result.get("isError"), result["content"][0]["text"]
            image = base64.b64decode(result["content"][1]["data"], validate=True)
            assert image.startswith(b"\x89PNG\r\n\x1a\n"), "invalid PNG"
            actual = int.from_bytes(image[16:20], "big")
            assert actual == width, f"expected width {width}, got {actual}"
            received.append(actual)
        assert len(lines) == len(requests), f"{len(lines)}/{len(requests)} replies"
        check_server(app, json.loads(lines[0])["result"])
    except (AssertionError, ValueError, KeyError, IndexError, TypeError) as error:
        raise AssertionError(f"valid PNG widths {received}, {status}, {error}") from error
    assert run.returncode == 0, f"valid PNG widths {received}, {status}"
    print(app, "preview_pdf", received, "and exit OK", flush=True)


def check_shutdown():
    with tempfile.TemporaryDirectory(prefix="Linje PDF ø ") as tmp, ExitStack() as servers:
        folder = Path(tmp).resolve()
        (folder / "Source.solve").write_text("Total = 12 + 3", encoding="utf-8")
        process, call = server(servers, "Linje Solve", folder)
        call("export_pdf", path="Source.solve", pdf_path="Åpen prøve.pdf")
        assert call("inspect_pdf", path=str(folder / "Åpen prøve.pdf"))["pages"] == 1
        outside = home.resolve() / "Outside.pdf"
        outside.write_bytes((folder / "Åpen prøve.pdf").read_bytes())
        call("inspect_pdf", path=str(outside), fail=True)
        process.stdin.close()
        assert process.wait(timeout=10) == 0
        failures = []
        for app in ("Linje Writer", "Linje Solve", "Linje Layout", "Linje Binder"):
            for widths in ([256], [256, 400, 256]):
                try:
                    preview_shutdown(app, folder, widths)
                except (AssertionError, subprocess.TimeoutExpired) as error:
                    failures.append(f"{app} {widths} {error}")
        return failures


def check_linje_authoring():
    source = """<!-- linje:document
{"pdf_metadata":{"title":"Lek","author":"Kandidat 214"},"header":{"right":"Kandidat 214"},"footer":{"right":"Side {page} av {pages}"}}
-->

# Innledning

På gulvet ligger et blått teppe.
"""
    with tempfile.TemporaryDirectory(prefix="Linje skriveprøve ø ") as tmp, ExitStack() as servers:
        process, call = server(servers, "Linje Writer", Path(tmp))
        try:
            draft = call("inspect_document", source=source)
            assert draft["valid"] and draft["details"]["field_suggestions"] == [
                {"field": "header.right", "token": "{pdf.author}"}
            ], draft
            saved = call("save_document", path="Åpen lek.md", source=source)
            path = saved["path"]
            assert call("read_document", path=path)["source"] == source
            call("export_pdf", path=path, revision=saved["revision"], pdf_path="Fast.pdf")
            linked = call("patch_document", path=path, revision=saved["revision"],
                          find='"right":"Kandidat 214"', replace='"right":"{pdf.author}"')
            assert not linked["details"]["field_suggestions"]
            changed = call("patch_document", path=path, revision=linked["revision"],
                           find="Kandidat 214", replace="Kandidat 315")
            document = dict(path=path, revision=changed["revision"])
            elements = call("inspect_layout", **document)["layout"]["elements"]
            assert any(e.get("text") == "Kandidat 315" for e in elements), elements
            call("preview", **document, width=256)
            saved_pdf = call("export_pdf", **document, pdf_path="Åpen lek.pdf")
            pdf = dict(path=saved_pdf["pdf_path"], pdf_revision=saved_pdf["pdf_revision"])
            proof = call("inspect_pdf", **pdf)
            assert proof["pdf_details"]["metadata"]["Author"] == "Kandidat 315", proof
            call("preview_pdf", **pdf, width=256)
            placed = "Deler ø.md"
            source = """<!-- linje:document
{"title_pages":{"1":{"title":"Manual"},"2":{"title":"Del 2","subtitle":"Vedlegg"}},"header":{"left":"H {page}/{pages}","show_on_contents":false},"footer":{"right":"F {page}/{pages}","show_on_contents":true}}
-->

Foreword

<!-- linje:title 1 -->

<!-- linje:contents -->

<!-- linje:pagebreak -->

# A

<!-- linje:contents local 2 | Local list -->

## B

## Skipped {-toc}

<!-- linje:title 2 -->

# C

$$ x = 12 $$"""
            info = call("save_document", path=placed, source=source)
            document = dict(path=placed, revision=info["revision"])
            details = call("inspect_document", **document)["details"]
            assert details["structure"] == {
                "title_pages": [{"number": 1, "first_page": 2, "last_page": 2},
                                {"number": 2, "first_page": 5, "last_page": 5}],
                "contents_pages": [3, 4],
            }, details
            assert details["settings"]["document_style"] == "contemporary"
            assert details["settings"]["contents_depth"] == 2
            assert not {"title_page", "contents", "contents_own_page"} & details["settings"].keys()
            assert call("read_document", path=placed)["source"] == source
            def lines(page):
                layout = call("inspect_layout", **document, page=page)["layout"]
                return [e.get("text") for e in layout["elements"] if e.get("kind") == "text"]
            assert "Manual" in lines(2)
            contents = lines(3)
            assert "H 3/6" not in contents and "F 3/6" in contents, contents
            assert contents.count("4") == 2 and "6" in contents, contents
            mixed = lines(4)
            assert "Local list" in mixed and "Skipped" not in contents and mixed.count("Skipped") == 1, mixed
            assert "H 4/6" in mixed and "F 4/6" in mixed and "C" not in mixed, mixed
            assert "Del 2" in lines(5) and "Vedlegg" in lines(5)
            call("export_pdf", **document, pdf_path="Deler ø.pdf")
            assert call("inspect_pdf", path="Deler ø.pdf")["pages"] == 6
            if not smoke:
                check_archive(call, Path(tmp), "Linje Writer", **document)
        finally:
            process.stdin.close()
            assert process.wait(timeout=10) == 0
    print("Linje Writer draft, fixed text, linked author and PDF OK", flush=True)


def check_studio_membership():
    with tempfile.TemporaryDirectory(prefix="Linje chapters ø ") as tmp, ExitStack() as servers:
        base = Path(tmp)
        folder = "Håndbok"
        studio, call = server(servers, "Linje Binder", base)
        linje, write = server(servers, "Linje Writer", base)

        def apply(tool, **args):
            plan = call(tool, folder=folder, **args)
            assert plan["state"] == "proposal"
            result = call(tool, folder=folder, **args, apply=True,
                          snapshot=plan["snapshot"], review=plan["review"])
            assert result["state"] == "saved"
            assert result["snapshot"] == call("inspect_project", folder=folder)["snapshot"]
            return result

        try:
            call("create_folder", folder=folder)
            empty = apply("create_project", name="Manual")
            assert empty["membership"]["mode"] == "fixed" and not empty["documents"]
            path = "Del ø.md"
            file = folder + "/" + path
            first = write("save_document", path=file, source="# Version 1")
            info = call("inspect_project", folder=folder)
            assert info["membership"]["outside"] == [path] and not info["documents"]
            for bad in ["../Other.md", ".hidden.md", "Missing.md"]:
                call("set_membership", folder=folder, mode="fixed", add=[bad], fail=True)
            change = dict(mode="fixed", add=[path])
            stale = call("set_membership", folder=folder, **change)
            assert stale["proposal"]["membership"]["added"][0]["path"] == path
            write("save_document", path=file, revision=first["revision"], source="# Chapter One")
            call("set_membership", folder=folder, **change, apply=True, fail=True,
                 snapshot=stale["snapshot"], review=stale["review"])
            saved = apply("set_membership", **change)
            assert saved["documents"][0]["path"] == path and not saved["membership"]["outside"]
            write("save_document", path=folder + "/Next.md", source="# Chapter Two")
            follow = apply("set_membership", mode="follow_folder")
            assert len(follow["documents"]) == 2
            fixed = apply("set_membership", mode="fixed", remove=["Next.md"])
            assert fixed["membership"]["outside"] == ["Next.md"]
            assert (base / folder / "Next.md").read_text() == "# Chapter Two"
            apply("set_membership", mode="fixed", add=["Next.md"])
            ordered = apply("set_reading_order", order=[path, "Next.md"])
            assert [doc["path"] for doc in ordered["documents"]] == [path, "Next.md"]
            assert call("validate_project", folder=folder)["valid"]
            call("preview", folder=folder, width=256)
            call("export_pdf", folder=folder, pdf_path="Manual.pdf")
            proof = call("inspect_pdf", path="Manual.pdf")
            assert sum(proof["pdf_details"]["headings"]["by_level"]) >= 2
            call("preview_pdf", path="Manual.pdf", width=256)
            (base / folder / "Totals.solve").write_text("2 + 2", encoding="utf-8")
            apply("set_inserts", items=[dict(path="Totals.solve", before="Next.md")])
            (base / folder / "Next.md").rename(base / folder / "Later.md")
            remove = dict(mode="fixed", remove=["Next.md"])
            call("set_membership", folder=folder, **remove, fail=True)
            moved = apply("set_inserts", items=[dict(path="Totals.solve", before=path)])
            assert moved["incomplete"] and moved["membership"]["missing"] == ["Next.md"]
            call("export_pdf", folder=folder, pdf_path="Incomplete.pdf", fail=True)
            repaired = apply("set_membership", **remove)
            assert not repaired["incomplete"] and repaired["membership"]["outside"] == ["Later.md"]
            assert repaired["settings"]["inserts"][0]["before"] == path
            assert call("validate_project", folder=folder)["valid"]
        finally:
            for process in (linje, studio):
                process.stdin.close()
                assert process.wait(timeout=10) == 0
    print("Binder empty project, Linje Writer chapters, membership review and book PDF OK", flush=True)


failures = check_shutdown()
check_linje_authoring()
for failure in failures:
    print(failure, file=sys.stderr)

with tempfile.TemporaryDirectory(prefix="ark columns ø ") as tmp, ExitStack() as servers:
    folder = Path(tmp)
    titles = '// @document-columns ["Item","Basis","Total"]\n'
    wide = "W" * 48
    special = f'// @columns ["{wide}","Local{wide}","{wide}"]\nExtra = 2\n\n'
    first = "A = 2\n\nAnnual costs = A * 3\n\n" + special + "2 + 2\n" * 90
    last = "Administration = 12 + 3"
    (folder / "All.solve").write_text(titles + first + "\n" + last)
    process, call = server(servers, "Linje Solve", folder)
    x, pages = check_calculation_grid(call, path="All.solve")
    call("export_pdf", path="All.solve", pdf_path="Linje Solve.pdf")
    assert call("inspect_pdf", path="Linje Solve.pdf")["pages"] == pages
    assert b"/S/Table" in (folder / "Linje Solve.pdf").read_bytes()
    process.stdin.close()
    assert process.wait(timeout=10) == 0

    # Split the same calculations across inserts. A Markdown table of the
    # same shape must neither set nor inherit the notebook column widths.
    (folder / "Body.md").write_text("# Report\n\n| Other | Notes | Value |\n| --- | --- | --- |\n| Independent | Prose | 1 |")
    (folder / "One.solve").write_text(titles + first)
    (folder / "Two.solve").write_text(titles + last)
    process, call = server(servers, "Linje Binder", folder)
    for tool, args in [
        ("create_project", dict(name="Report", style="Technical")),
        ("set_inserts", dict(items=[dict(path="One.solve"), dict(path="Two.solve")])),
    ]:
        plan = call(tool, **args)
        call(tool, **args, apply=True, snapshot=plan["snapshot"], review=plan["review"])
    settings = call("inspect_project")["settings"]
    assert len(settings["inserts"]) == 2
    assert settings["document_list"]["files"] == ["Body.md"]
    (folder / "Extra.md").write_text("# Outside the fixed list")
    assert [item["path"] for item in call("inspect_project")["documents"]] == ["Body.md"]
    if sys.platform == "win32":
        history = home / "Ark/Linje Studio/History"
        assert list(history.glob("job-*/closed")), "No private history for set_inserts"
        print("Binder set_inserts and private history OK", flush=True)
    book_x, pages = check_calculation_grid(call)
    assert book_x == x, (book_x, x)
    check = call("validate_project")
    call("publish", draft=True, package="Review", snapshot=check["snapshot"], pdf_a=True)
    verify_archive(folder / "Review/Draft.pdf")
    pdf = call("inspect_pdf", path="Review/Draft.pdf", page=pages)
    assert pdf["pages"] == pages and "Basis" in pdf["text"], pdf
    assert b"/S/Table" in (folder / "Review/Draft.pdf").read_bytes()
    process.stdin.close()
    assert process.wait(timeout=10) == 0
    if sys.platform == "darwin":
        subprocess.run(["swift", root / "Shared/tests/inspect-pdf-columns.swift", str(x),
                        folder / "Linje Solve.pdf", folder / "Review/Draft.pdf"], check=True)
    print("Linje Solve and Binder calculation columns OK")

# Run after the first Binder history check so a membership save cannot
# supply the receipt expected from set_inserts on Windows.
check_studio_membership()
if failures:
    raise SystemExit("MCP shutdown checks failed")
if smoke:
    sys.exit(0)


with tempfile.TemporaryDirectory(prefix="ark mcp ø Å ") as tmp, ExitStack() as servers:
    folder = Path(tmp)
    for app, path, source in [
        ("Linje Writer", "Blå plan.md",
         "# Første\n\nOne line. ÆØÅ æøå – fin flyt.\n\n$$ x = 12 $$\n\n"
         'Month | Sales | Plan\n--- | --- | ---\nJan | 3 | 4\nFeb | -2 | 4\nMar | 5 | =C1\n\n'
         '```mermaid\nxychart\n    %% linje:table A B,C *\n    title "Monthly sales"\n'
         '    x-axis "Month" [OldJan, OldFeb, OldMar]\n'
         '    bar "Sales" [3, -2, 5]\n    line "Plan" [4, 4, 4]\n```\n\n#### A\n\n#### B'),
        ("Linje Layout", "Blå forside.layout", "## Første\n\n- Første punkt\n- Andre punkt\n\n##### A\n\n##### B"),
        ("Linje Solve", "Blå tall.solve", "Summa = 2 + 3\n\n## Første\n## Andre\n# Tittel\n## Del"),
    ]:
        process, call = server(servers, app, folder)
        if app == "Linje Writer":
            (folder / "Logo.png").write_bytes((root / "Shared/assets/Writer.png").read_bytes())
            incomplete = source.replace("[4, 4, 4]", "[4, 4]")
            issues = call("validate", path=path, source=incomplete)["issues"]
            assert any("Mermaid" in issue for issue in issues), issues
            detached = source.replace("```mermaid", "Separate section.\n\n```mermaid")
            issues = call("validate", path=path, source=detached)["issues"]
            assert any("Mermaid" in issue for issue in issues), issues
            # The stored values fit the axis, but the linked table has two
            # larger values. A single correction should cover both.
            limited = (source.replace("Jan | 3 | 4", "Jan | 12 | 4")
                       .replace("Mar | 5 |", "Mar | 61 |")
                       .replace('    bar "Sales"', '    y-axis -5 --> 5\n    bar "Sales"'))
            issues = call("validate", path=path, source=limited)["issues"]
            assert any("Mermaid" in issue and "B3" in issue and "61" in issue for issue in issues), issues
            corrected = limited.replace("y-axis -5 --> 5", "y-axis -5 --> 61")
            assert call("validate", path=path, source=corrected)["valid"]
            logo = call("validate", path=path, source="![Logo](Logo.png)")
            assert logo["valid"], (folder, logo["path"], logo["issues"])
            (folder / ".private.png").write_bytes((folder / "Logo.png").read_bytes())
            assert not call("validate", path=path, source="![Private](.private.png)")["valid"]
        saved = call("save_document", path=path, source=source)
        call("read_open_document", path=path, fail=True)
        call("propose_open_edit", path="../" + path, live_revision="x", find="A", replace="B", fail=True)
        call("save_document", fail=True, path=path, source="replacement")
        call("read_document", fail=True, path="../" + path)
        assert call("read_document", path=path)["source"] == source
        info = call("inspect_document", path=path)
        if app == "Linje Solve":
            assert "5" in info["details"]["results"][0]["result"]
        if app != "Linje Layout":
            change = dict(path=path, revision=saved["revision"], find=source, replace=source + "\n")
            call("patch_document", dry_run=True, **change)
            assert (folder / path).read_text() == source
            call("patch_document", **change)
            call("patch_document", fail=True, **change)
        layout = call("inspect_layout", path=path)["layout"]
        assert layout["units"] == "mm" and layout["page"] == 1 and layout["elements"]
        if app != "Linje Layout":
            lines = [e for e in layout["elements"] if e["kind"] == "text"]
            assert any(e["text"] and e["base_font"] and e["base_size_pt"] > 0 for e in lines)
        call("inspect_layout", path=path, page=9999, fail=True)
        call("preview", path=path, width=256)
        call("export_pdf", path=path, pdf_path=app + ".pdf")
        call("export_pdf", fail=True, path=path, pdf_path=app + ".pdf")
        assert (folder / (app + ".pdf")).read_bytes().startswith(b"%PDF-")
        proof = call("inspect_pdf", path=app + ".pdf")
        check_pdf_details(proof, folder / (app + ".pdf"), app)
        assert proof["pdf_details"]["print"] is None, proof
        counts = [3, 1] if app == "Linje Solve" else [1, 2]
        assert proof["pdf_details"]["headings"]["by_level"] == counts + [0] * 4, proof
        if app == "Linje Writer":
            assert "ÆØÅ æøå – fin flyt." in proof["text"], proof["text"]
            assert "Monthly sales" in proof["text"] and not any(
                stale in proof["text"] for stale in ("xychart", "OldJan", "OldFeb", "OldMar")
            ), proof["text"]
        assert b"<pdfaid:part>" not in (folder / (app + ".pdf")).read_bytes()
        check_archive(call, folder, app, path=path)
        if app == "Linje Layout":
            assert (folder / "Linje Layout.pdf").read_bytes().count(b"/S/LBody") == 2
        call("preview_pdf", path=app + ".pdf", pdf_revision=proof["pdf_revision"], width=256)
        check_background_server(process)
        call("guide")
        process.stdin.close()
        assert process.wait(timeout=10) == 0
        print(app, "OK")
    process, call = server(servers, "Linje Binder", folder)
    assert call("create_folder",folder="Empty ø")["created"]
    for bad in ("Empty ø", ".hidden", "../outside"):
        call("create_folder",folder=bad,fail=True)
    assert call("inspect_project")["documents"][0]["path"] == "Blå plan.md"
    call("inspect_open_project", folder=".", fail=True)
    call("inspect_project", fail=True, folder="..")
    assert "Blå" in call("register")["markdown"]
    assert call("inspect_layout")["layout"]["elements"]
    call("preview")
    call("export_pdf", pdf_path="Book.pdf")
    proof = call("inspect_pdf", path="Book.pdf")
    check_pdf_details(proof, folder / "Book.pdf", "Linje Binder")
    assert "Monthly sales" in proof["text"] and not any(
        stale in proof["text"] for stale in ("xychart", "OldJan", "OldFeb", "OldMar")
    ), proof["text"]
    assert proof["pdf_details"]["headings"]["by_level"][1:] == [2, 0, 0, 0, 0], proof
    check_archive(call, folder, "Linje Binder")
    assert proof["sha256"] == hashlib.sha256((folder/"Book.pdf").read_bytes()).hexdigest()
    assert proof["pages"] >= 1 and proof["size_pt"][0]>0
    call("preview_pdf", path="Book.pdf", pdf_revision=proof["pdf_revision"], width=400)
    call("inspect_pdf", path="Book.pdf", page=proof["pages"]+1, fail=True)
    call("inspect_pdf", path="Book.pdf", pdf_revision="stale", fail=True)
    check_background_server(process)
    assert call("inspect_project")["documents"][0]["path"] == "Blå plan.md"
    assert (folder / "Book.pdf").read_bytes().startswith(b"%PDF-")
    process.stdin.close()
    assert process.wait(timeout=10) == 0
    print("Linje Binder OK")

    # Materialise the same project values in independent editable files.
    work = folder / "Fields ø"
    work.mkdir()
    (work / "Chapter.md").write_text("# Chapter")
    process, call = server(servers, "Linje Binder", work)
    proposal = dict(name="Nord", variables={"revision": "2.1"}, order=["Chapter.md"])
    review = call("create_project", **proposal)
    assert not (work / ".linje-binder.md").exists()
    assert review["state"]=="proposal" and review["proposal"]["values"]["name"]=="Nord"
    saved=call("create_project", **proposal, apply=True, review=review["review"], snapshot=review["snapshot"])
    assert saved["state"]=="saved" and saved["values"]["name"]=="Nord"
    assert saved["snapshot"]==call("inspect_project")["snapshot"]
    validated = call("validate_project")
    assert validated["valid"] and not validated["ready_to_publish"], validated
    call("publish", fail=True, package="Blocked", snapshot=validated["snapshot"])
    first = dict(draft=True, package="Release 1", snapshot=validated["snapshot"])
    call("publish", **first)
    call("publish", fail=True, **first)
    assert (work / "Release 1/Draft.pdf").read_bytes().startswith(b"%PDF")
    (work / "Chapter.md").write_text("# Chapter\n\nNy tekst.")
    call("publish", draft=True, package="Stale", snapshot=validated["snapshot"], fail=True)
    assert not (work / "Stale").exists()
    diff = call("compare_revisions", previous="Release 1")
    assert diff["changes"]["chapters"][0]["change"] == "edited"
    call("publish", draft=True, package="Release 2", previous="Release 1", snapshot=diff["snapshot"])
    assert (work / "Release 2/Changes.json").exists()
    (work / "Release 1/Chapter-0001.txt").write_text("unverified")
    call("compare_revisions", previous="Release 1", fail=True)
    call("export_fields", path="Chapter.md", fields_path="Values.json")
    process.stdin.close()
    assert process.wait(timeout=10) == 0
    for app, suffix in [("Linje Writer","md"),("Linje Layout","layout"),("Linje Solve","solve")]:
        process, call = server(servers, app, work)
        (work / "Draft.txt").write_text("# {{project.title}} · {{project.revision}}")
        if suffix in ("solve", "layout"):
            legacy = "Old file ø." + {"solve": "tall", "layout": "folio"}[suffix]
            (work / legacy).write_text("# Example")
            assert call("read_document", path=legacy)["source"] == "# Example"
        request = dict(path="Draft.txt", sources=["Values.json"], output_path="Note."+suffix)
        plan = call("fill_template", **request)
        assert "Nord · 2.1" in plan["source"] and not plan["saved"]
        call("fill_template", apply=True, review=plan["review"], **request)
        call("fill_template", fail=True, apply=True, review=plan["review"], **request)
        process.stdin.close()
        assert process.wait(timeout=10) == 0
    process, call = server(servers, "Linje Solve", work)
    book = work / "År.solve"
    book.write_text("Øst = 120 kr\nVest = -35 kr\nNetto = Øst + Vest\n// @chart Øst, Vest, Netto")
    args = dict(path=book.name, labels=["Øst","Vest","Netto"])
    call("chart", **args, pdf_path="Bars.pdf")
    assert (work / "Bars.pdf").read_bytes().startswith(b"%PDF")
    graphic = call("chart", **args, png_path="Bars.png")
    assert graphic["pixels"][0] > graphic["pixels"][1]
    call("chart", **args, png_path="Bars.png",fail=True)
    result = call("export_results", **args, fields_path="Numbers.json")
    # Refresh a pre-rename link with the original server identifier.
    sidecar = work / "Numbers.json.ark.json"
    provenance = json.loads(sidecar.read_text())
    assert provenance["app"] == "linje-solve"
    provenance["app"] = "tall"
    sidecar.write_text(json.dumps(provenance))
    original = book.read_text()
    book.write_text(original.replace("120", "121"))
    assert {"Numbers.json", "Bars.png", "Bars.pdf"} <= set(call("inspect_links")["stale"])
    refreshed = call("refresh_link", path="Numbers.json")
    assert "86" in refreshed["fields"]["tall.Netto"] and not refreshed["applied"]
    book.write_text(original)
    call("refresh_link", path="Numbers.json", apply=True, review=refreshed["review"], fail=True)
    refreshed = call("refresh_link", path="Numbers.json")
    assert call("refresh_link", path="Numbers.json", apply=True, review=refreshed["review"])["applied"]
    (work / "Bars.png").write_bytes((work / "Bars.png").read_bytes()+b" ")
    call("refresh_link", path="Bars.png", fail=True)
    assert "85" in result["fields"]["tall.Netto"]
    process.stdin.close()
    assert process.wait(timeout=10) == 0
    process, call = server(servers, "Linje Writer", work)
    bars = call("validate", source="![Bars](Bars.png)", path="Inline.md")
    assert bars["valid"], (work, bars["path"], bars["issues"])
    (work / "Report.txt").write_text("# {{project.title}} · {{tall.Netto}}")
    req = dict(path="Report.txt", sources=["Values.json","Numbers.json"], output_path="Result.md")
    report = call("fill_template", **req)
    assert "Nord · 85" in report["source"]
    book.write_text("Netto = 70 kr")
    call("fill_template", fail=True, apply=True, review=report["review"], **req)
    assert not (work / "Result.md").exists()
    process.stdin.close()
    assert process.wait(timeout=10) == 0
    process, call = server(servers, "Linje Layout", work)
    assert call("validate", source="Box\n  fill: #146A72\n  size: 100, 24")["valid"]
    component = ("Style Peak\n  gradient: navy teal\n  path: mint M 0 90 L 45 15 L 100 90 Z; gold M 0 90 C 30 80 60 20 100 90 L 100 100 L 0 100 Z"
                 "\n\nBox Peak\n  repeat: 3, 1\n  size: 150, 40\n\nBox\n  image: Bars.png\n  image alt: Årlig utvikling")
    call("save_document",path="Chart.layout",source=component)
    assert call("validate",path="Chart.layout")["valid"]
    photo = call("inspect_document",path="Chart.layout")["elements"][-1]
    assert photo["image_alt"] == "Årlig utvikling" and not photo["image_decorative"]
    call("export_pdf",path="Chart.layout",pdf_path="Report.pdf")
    process.stdin.close()
    assert process.wait(timeout=10) == 0
    from zipfile import ZipFile
    process, call = server(servers, "Linje Binder", work)
    # Only a stale dependency used in this book should hold publication.
    chapter = work / "Chapter.md"
    prior = chapter.read_bytes()
    chapter.write_text("# Original\n\n![Forecast](Bars.png)")
    status = call("validate_project")
    assert status["dependencies"]["affected"] == ["Chapter.md"], status
    assert not status["ready_to_publish"]
    chapter.write_bytes(prior)
    assert not call("validate_project")["dependencies"]["affected"]
    options = dict(zip_path="Editable.zip", include=["Chart.layout", "Note.md", "År.solve"])
    (work / "Private.txt").write_text("excluded")
    review = call("archive_project", **options)
    assert not (work / "Editable.zip").exists()
    assert {"Bars.png", "År.solve", "Chapter.md", "Draft.txt", "Values.json", ".linje-binder.md"} <= set(review["files"])
    assert "Private.txt" not in review["files"]
    approval = dict(apply=True, snapshot=review["snapshot"], review=review["review"])
    original = book.read_bytes()
    book.write_text("Change = 3")
    call("archive_project", **options, **approval, fail=True)
    book.write_bytes(original)
    assert call("archive_project", **options, **approval)["applied"]
    call("archive_project", **options, **approval, fail=True)
    process.stdin.close()
    assert process.wait(timeout=10)==0
    with tempfile.TemporaryDirectory(prefix="Restored ø ") as restored, ExitStack() as restored_servers:
        with ZipFile(work/"Editable.zip") as package:
            assert package.testzip() is None
            package.extractall(restored)
            for name, digest in review["files"].items():
                assert hashlib.sha256((Path(restored)/name).read_bytes()).hexdigest() == digest
        process, call = server(restored_servers, "Linje Binder", Path(restored))
        assert call("validate_project")["valid"]
        call("export_pdf",pdf_path="Restored.pdf")
        process.stdin.close()
        assert process.wait(timeout=10)==0
        process, call = server(restored_servers, "Linje Layout", Path(restored))
        assert call("validate",path="Chart.layout")["valid"]
        photo = call("inspect_document",path="Chart.layout")["elements"][-1]
        assert photo["image_alt"] == "Årlig utvikling" and not photo["image_decorative"]
        process.stdin.close()
        assert process.wait(timeout=10)==0
    if len(sys.argv) == 1:
        # Exercise the installed companion and the PDF worker. Use a disposable
        # project fixture to avoid writing to Binder's application history.
        with tempfile.TemporaryDirectory(prefix="Mixed ø ") as mixed, ExitStack() as mixed_servers:
            src = Path(mixed)
            (src/"Body.md").write_text("# Body\n\n### Detail")
            (src/"Rates.solve").write_text("Annual = 10 kWp × 950 kWh/kWp")
            process, call = server(mixed_servers, "Linje Binder",src)
            # This book picks up More.md after the first export.
            opts=dict(name="Portfolio",style="Corporate",contents=True,follow_folder=True)
            plan=call("create_project",**opts)
            call("create_project",**opts,apply=True,snapshot=plan["snapshot"],review=plan["review"])
            items=[dict(path="Insert.layout",before="Body.md",title="Opening"),
                   dict(path="Rates.solve",title="Totals"),dict(path="Insert.layout",show_margins=True)]
            project_file=src/".linje-binder.md"
            header=project_file.read_text().split("```json")[0]

            def render_inserts(title, output):
                (src/"Insert.layout").write_text("# " + title)
                plan = call("set_inserts", items=items)
                settings = json.dumps(plan["proposal"]["settings"])
                project_file.write_text(header+"```json\n"+settings+"\n```\n")
                result = call("export_pdf", pdf_path=output)
                assert result["pages"] == 5, result
                return [call("preview_pdf", path=output, page=i, width=400) for i in (2, 3, 5)]

            # Windows reads page-level ActualText, which can omit imported PDF
            # forms. Changing just the Layout heading must change both rendered
            # inserts while leaving the intervening Markdown page untouched.
            before = render_inserts("Previous heading", "Before.pdf")
            after = render_inserts("Divider", "Book.pdf")
            changed = [a != b for a, b in zip(before, after)]
            assert changed == [True, False, True], changed
            for page in (2, 5):
                layout = call("inspect_layout", page=page)["layout"]
                sheet, = [e["bounds"] for e in layout["elements"] if e["kind"] == "pdf_page"]
                if page == 2:
                    assert sheet["width"] == layout["width"] and sheet["x"] == 0, sheet
                else:
                    assert 0 < sheet["width"] < layout["width"] and sheet["x"] > 0, sheet
            pages=[call("inspect_pdf",path="Book.pdf",page=i)["text"] for i in range(1,6)]
            assert "Opening" in pages[0] and "Detail" not in pages[0]
            assert "Portfolio" not in pages[1] and "Portfolio" in pages[4], pages
            if sys.platform == "darwin":
                assert "Divider" in pages[1] and "Divider" in pages[4], pages
            assert "Body" in pages[2] and "Annual" in pages[3]
            # Include an earlier fixed page, the contents and a link to a nested heading.
            (src/"More.md").write_text("# More\n\n[See details](Body.md#detail)")
            call("export_pdf", pdf_path="Linked.pdf")
            linked = call("inspect_pdf", path="Linked.pdf")
            assert linked["pages"] == 6
            check_archive(call, src, "Linje Binder")
            data = (src / "Linked.pdf").read_bytes()
            assert data.count(b"/Type/OBJR") == linked["pdf_details"]["links"] > 0
            (src/"More.md").write_text("# More\n\n[See details](Body.md#unknown)")
            warnings = call("validate_project")
            assert not warnings["valid"] and "Body.md#unknown" in str(warnings["issues"])
            call("export_pdf", pdf_path="Broken.pdf", fail=True)
            assert not (src/"Broken.pdf").exists()
            (src/"More.md").write_text("# More")
            call("export_pdf", pdf_path="Plain.pdf")
            plain = call("inspect_pdf", path="Plain.pdf")
            assert linked["pdf_details"]["links"] == plain["pdf_details"]["links"] + 1
            # A project copied from the older apps keeps all its original paths.
            old = project_file.read_text().replace("Linje Binder project", "Linje Studio project")
            for current, legacy in [("Rates.solve", "Rates.tall"), ("Insert.layout", "Insert.folio")]:
                (src / current).rename(src / legacy)
                old = old.replace(current, legacy)
            project_file.unlink()
            (src / ".linje-studio.md").write_text(old)
            call("export_pdf", pdf_path="Legacy.pdf")
            assert call("inspect_pdf", path="Legacy.pdf")["pages"] == plain["pages"]
            assert not project_file.exists()
            (src/"Rates.tall").write_text("Annual = 11 kWp × 950 kWh/kWp")
            assert not call("validate_project")["valid"]
            call("export_pdf",pdf_path="Changed.pdf",fail=True)
            process.stdin.close()
            assert process.wait(timeout=10)==0
        print("Mixed Binder book OK")
    print("Self-contained archive OK")
    import shutil
    shutil.rmtree(work)

    # A design exported by the packaged Linje Layout must remain usable as a linked
    # Linje Writer title page and must stop exporting if the linked PDF changes.
    cover = folder / "Linje Layout.pdf"
    settings = {"title_page": {"enabled": True, "pdf": {
        "path": cover.name, "sha256": hashlib.sha256(cover.read_bytes()).hexdigest()
    }}}
    source = "<!-- linje:document\n" + json.dumps(settings) + "\n-->\n\n# Body"
    process, call = server(servers, "Linje Writer", folder)
    document = "Bok med forside.md"
    call("save_document", path=document, source=source)
    assert call("preview", path=document)["pages"] == 2
    call("export_pdf", path=document, pdf_path="Bok.pdf")
    assert (folder / "Bok.pdf").read_bytes().startswith(b"%PDF-")
    studio, publish = server(servers, "Linje Binder", folder)
    assert publish("preview")["pages"] == 2  # a chapter cover stays with its chapter
    project = """# Linje Binder project

| Field | Value |
| --- | --- |
| Project name | Årets bok |
| Company | |
| Author | |
| Client | |
| Website | |
| Show on pages | No |

## Publishing settings

```json
"""
    publication = dict(cover=settings["title_page"], contents=False, contents_title="",
                       own_page=True, add_missing_titles=False)
    project += json.dumps({"publication": publication}) + "\n```\n"
    (folder / ".linje-binder.md").write_text(project, encoding="utf-8")
    assert publish("preview")["pages"] == 3
    publish("export_pdf", pdf_path="Combined.pdf")
    assert (folder / "Combined.pdf").read_bytes().startswith(b"%PDF-")
    moved = "<!-- linje:document\n" + json.dumps({"title_pages": {"1": settings["title_page"]}}) + "\n-->\n\n# Body\n\n<!-- linje:title 1 -->\n\nText\n\n<!-- linje:title 1 -->"
    placed = "Plassert forside.md"
    call("save_document", path=placed, source=moved)
    for page in [2, 4]:
        layout = call("inspect_layout", path=placed, page=page)["layout"]
        assert [e["kind"] for e in layout["elements"]] == ["pdf_cover"], layout
    call("export_pdf", path=placed, pdf_path="Plassert.pdf")
    assert call("inspect_pdf", path="Plassert.pdf")["pages"] == 4
    numbered = "To titler ø.md"
    pages = {"title_pages": {"1": {"title": "Først"}, "2": settings["title_page"]}}
    call("save_document", path=numbered, source="<!-- linje:document\n" + json.dumps(pages) +
         "\n-->\n\n<!-- linje:title 1 -->\n\n<!-- linje:title 2 -->\n\n# Text")
    assert call("preview", path=numbered)["pages"] == 3
    layout = call("inspect_layout", path=numbered, page=2)["layout"]
    assert [e["kind"] for e in layout["elements"]] == ["pdf_cover"], layout
    call("export_pdf", path=numbered, pdf_path="Nummerert.pdf")
    cover.write_bytes((folder / "Linje Solve.pdf").read_bytes())
    call("export_pdf", fail=True, path=numbered, pdf_path="Changed second cover.pdf")
    call("export_pdf", fail=True, path=placed, pdf_path="Changed cover.pdf")
    publish("export_pdf", fail=True, pdf_path="Stale.pdf")
    assert not (folder / "Stale.pdf").exists()
    studio.stdin.close()
    assert studio.wait(timeout=10) == 0
    call("export_pdf", fail=True, path=document, pdf_path="Rejected.pdf")
    assert not (folder / "Rejected.pdf").exists()
    process.stdin.close()
    assert process.wait(timeout=10) == 0
    print("Linje Layout → Linje Writer and Binder covers OK")
