#!/bin/sh
# Run against the packaged executable. Each pass uses fresh output names.
set -eu
cd "$(dirname "$0")/.."
app="../dist/macos/Linje Layout.app"
# Verify the clean archive strictly and compare it to the installed bundle.
# The file provider may have added Finder metadata to the outer directory.
PYTHONPATH=../packaging python3 -B - "$app" <<'PYTHON'
from pathlib import Path
from subprocess import run
from sys import argv
from tempfile import TemporaryDirectory
from macos_install import verify

app = Path(argv[1])
with TemporaryDirectory() as temp:
    extracted = Path(temp) / app.name
    run(["ditto", "-x", "-k", app.with_suffix(".zip"), temp], check=True)
    run(["codesign", "--verify", "--strict", extracted], check=True)
    verify(app, extracted)
PYTHON
plutil -lint "$app/Contents/Info.plist"
mkdir -p ../target/review
out=$(mktemp -d "$PWD/../target/review/export.XXXXXX")
for doc in examples/Tour.layout templates/*.layout tests/fixtures/*; do
    "$app/Contents/MacOS/linje-layout" --pdf "$doc" "$out/$(basename "$doc").pdf"
done
for doc in templates/covers/*.layout; do
    "$app/Contents/MacOS/linje-layout" --pdf "$doc" "$out/Cover-$(basename "$doc").pdf"
done
sips -s format jpeg "assets/Linje Layout.png" --out "$out/Local logo.jpg" >/dev/null
printf 'Box\n  image: Local logo.jpg\n  image decorative: yes\n  image height: 25\n  align: center\n\nLocal logo\n' >"$out/logo.layout"
"$app/Contents/MacOS/linje-layout" --pdf "$out/logo.layout" "$out/logo.pdf"
awk 'BEGIN {
    printf "Defaults\n  mode: flow\n\nBox\n  fill: mint\n\n"
    for (i=0; i<100; i++) {
        printf "## Chapter %d\n\n", i
        for (j=0; j<40; j++) printf "A walk on the pier before the boats return. "
        printf "\n\n"
    }
}' >"$out/long.layout"
"$app/Contents/MacOS/linje-layout" --pdf "$out/long.layout" "$out/long.pdf"
# Drive the installed stdio server from a different working directory.
binary="$PWD/$app/Contents/MacOS/linje-layout"
(
    cd "$out"
    "$binary" --mcp >mcp.jsonl <<'RPC'
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"linje-layout-check","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"guide","arguments":{}}}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"save_document","arguments":{"path":"Workshop.layout","source":"Layers\n  Box\n    image: Local logo.jpg\n    image alt: Linje Layout logo\n    image height: 45\n\n  Box\n    anchor: bottom right\n    width: 45%\n    opacity: 80%\n    fill: navy\n    pad: 4\n\n    # Workshop\n    Open studio\nEnd Layers"}}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"inspect_document","arguments":{"path":"Workshop.layout"}}}
RPC
    test "$(wc -l <mcp.jsonl)" -eq 4
    grep -q '"layers_example"' mcp.jsonl
    test -s Workshop.layout
    revision=$(tail -1 mcp.jsonl | plutil -extract result.structuredContent.revision raw -)
    box=$(tail -1 mcp.jsonl | plutil -extract result.structuredContent.elements.2.id raw -)
    test "$box" = box-7
    test "$(tail -1 mcp.jsonl | plutil -extract result.structuredContent.elements.1.image_alt raw -)" = "Linje Layout logo"
    # Reconnect to the same workspace and use the IDs from the saved revision.
    "$binary" --mcp >edit.jsonl <<RPC
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"linje-layout-check","version":"1"}}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_layout","arguments":{"path":"Workshop.layout","revision":"$revision","element":"$box"}}}
{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"measure_text","arguments":{"path":"Workshop.layout","element":"$box","text":"# Workshop\\nOpen studio on Friday"}}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"patch_document","arguments":{"path":"Workshop.layout","revision":"$revision","changes":[{"element":"$box","find":"Open studio","replace":"Open studio on Friday"}]}}}
{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"read_document","arguments":{"path":"Workshop.layout"}}}
{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"validate","arguments":{"path":"Workshop.layout"}}}
{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"preview","arguments":{"path":"Workshop.layout","element":"$box","width":240}}}
{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"export_pdf","arguments":{"path":"Workshop.layout"}}}
RPC
    test "$(wc -l <edit.jsonl)" -eq 8
    test "$(grep -c '"structuredContent"' edit.jsonl)" -eq 7
    if grep -q '"isError":true' edit.jsonl; then exit 1; fi
    grep -q '"group_bounds"' edit.jsonl
    grep -q '"fits":true' edit.jsonl
    grep -q '"saved":true' edit.jsonl
    grep -q '"mimeType":"image/png"' edit.jsonl
    grep -q 'Open studio on Friday' Workshop.layout
    test -s Workshop.pdf
)
swift -module-cache-path "$PWD/../target/swift-cache" tests/PDFCheck.swift "$out"/*.pdf
echo "Review PDFs in $out"
