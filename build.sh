#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
case "${1:-}" in
    "") ./build.sh "Linje Writer"; ./build.sh "Linje Solve"; ./build.sh "Linje Binder"; ./build.sh "Linje Layout"; exit ;;
    "Linje Writer") package=linje-writer ;;
    "Linje Binder") package=linje-binder ;;
    "Linje Layout") package=linje-layout ;;
    "Linje Solve") package=linje-solve ;;
    *) echo "Usage: ./build.sh [Linje Writer|Linje Binder|Linje Solve|Linje Layout]" >&2; exit 2 ;;
esac
name="$1"
icon="$name/assets/$name.png"
if [[ "$name" == "Linje Writer" ]]; then icon="Shared/assets/Writer.png"; fi
export MACOSX_DEPLOYMENT_TARGET=13.0
export CARGO_BUILD_BUILD_DIR="$PWD/target"
export CARGO_TARGET_DIR="$PWD/target"
dist="$PWD/dist/macos"
mkdir -p "$dist" target
# A synced project directory can add FinderInfo between xattr and codesign.
# Sign and verify the extracted archive outside the sync service.
scratch="${TMPDIR:-/tmp}"
# Atomic installation needs staging on the same volume as the destination.
if [[ "$(stat -f %d "$scratch")" != "$(stat -f %d "$dist")" ]]; then scratch="$PWD/target"; fi
staging="$(mktemp -d "$scratch/ark-package.XXXXXX")"
trap 'rm -rf "$staging"' EXIT
verify="$staging/verify"
mkdir "$verify"
sysroot="$(rustc --print sysroot)"
docs="$sysroot/share/doc/rust"

rustc --edition=2024 packaging/notices.rs -o "$staging/notices"
rustc --edition=2024 -O packaging/release.rs -o "$staging/release"
host="$(rustc -vV | sed -n 's/^host: //p')"

"$staging/release" build "$sysroot" "$host" -p "$package"
app="$staging/$name.app" iconset="$staging/$name.iconset"
resources="$app/Contents/Resources" plist="$app/Contents/Info.plist"
archive="$staging/$name.zip"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$name/Cargo.toml")"
mkdir -p "$app/Contents/MacOS" "$resources" "$iconset"
install -m 644 "$name/macOS/Info.plist" "$plist"
if [[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleVersion' "$plist")" != "${version}" ||
      "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' "$plist")" != "${version%%[-+]*}" ||
      "$(/usr/libexec/PlistBuddy -c 'Print :LSMinimumSystemVersion' "$plist")" != "$MACOSX_DEPLOYMENT_TARGET" ]]; then
    echo "$name version or deployment target mismatch" >&2
    exit 1
fi
/usr/libexec/PlistBuddy -c "Add :${name// /}PublicVersion string $version" "$plist"
install -m 755 "target/release/$package" "$app/Contents/MacOS/$package"
plutil -lint "$plist"
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        pixels=$((size * scale))
        suffix=""
        if [[ "$scale" == 2 ]]; then suffix="@2x"; fi
        output="$iconset/icon_${size}x${size}${suffix}.png"
        case "$pixels" in
            16) cp "${icon%.png}-16.png" "$output" ;;
            1024) cp "$icon" "$output" ;;
            *) sips -z "$pixels" "$pixels" "$icon" --out "$output" >/dev/null ;;
        esac
    done
done
python3 packaging/make-icns.py "$iconset" "$resources/$name.icns"
sips -g pixelWidth -g pixelHeight "$resources/$name.icns" >/dev/null
install -m 644 LICENSE "$resources/"
"$staging/notices" "$name" "$host" "$resources/THIRD-PARTY.txt"
install -m 644 "$docs/COPYRIGHT-library.html" "$resources/Rust-Copyright.html"
cp -RX "$docs/licenses" "$resources/Rust-Licenses"
xattr -cr "$app"
swift -module-cache-path "$PWD/target/swift-cache" packaging/CheckIcon.swift "$app" "$icon"
if [[ "$name" == "Linje Layout" ]]; then
    for document in "Linje Layout/examples/Tour.layout" "Linje Layout/templates"/*.layout; do
        "$app/Contents/MacOS/linje-layout" --pdf "$document" "$staging/$(basename "$document").pdf"
    done
fi
if [[ -n "${ARK_DEVELOPER_ID:-}" ]]; then
    codesign --force --options runtime --timestamp --sign "$ARK_DEVELOPER_ID" "$app"
else
    codesign --force --sign - "$app"
fi
codesign --verify --strict "$app"
ditto -c -k --norsrc --noextattr --keepParent "$app" "$archive"
ditto -x -k "$archive" "$verify"
codesign --verify --strict "$verify/$name.app"
"$staging/release" check "$sysroot" "$verify/$name.app/Contents/MacOS/$package"
python3 packaging/macos_install.py "$staging" "$dist" "$name" "$package"
echo "Built $name $version in $dist"
