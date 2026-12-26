#!/bin/sh
# Package a signed candidate locally. Never upload or access an account.
set -eu
cd "$(dirname "$0")/.."
app="../dist/macos/Linje Layout.app"
codesign --verify --strict "$app"
signature=$(codesign -dv --verbose=4 "$app" 2>&1)
if ! printf '%s\n' "$signature" | grep -q '^Authority=Developer ID Application:' ||
   ! printf '%s\n' "$signature" | grep -q '^Timestamp=' ||
   ! printf '%s\n' "$signature" | grep -q 'flags=.*runtime'; then
    echo 'A timestamped Developer ID Application signature with hardened runtime is required.' >&2
    exit 1
fi
mkdir -p ../target
folder=$(mktemp -d "$PWD/../target/notarization.XXXXXX")
ditto -c -k --keepParent "$app" "$folder/Linje Layout.zip"
echo "Local archive ready for review at $folder/Linje Layout.zip"
