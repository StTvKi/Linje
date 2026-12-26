#!/bin/sh
# Requires a macOS desktop session.
set -eu
cd "$(dirname "$0")/.."
mkdir -p ../target/review/windows
xcrun clang -fobjc-arc -Wall -Werror -framework Cocoa tests/Panels.m -o ../target/review/windows/Check
cd ../target/review/windows
./Check
