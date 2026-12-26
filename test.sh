#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
export MACOSX_DEPLOYMENT_TARGET=13.0
export CARGO_BUILD_BUILD_DIR="$PWD/target"
export CARGO_TARGET_DIR="$PWD/target"
if [[ "$(uname -s)" == Darwin ]]; then python3 -B packaging/test_macos_install.py; fi
python3 -B packaging/test_documentation.py
cargo fmt --all --check
rustfmt --edition 2024 --check packaging/notices.rs packaging/release.rs
(
    scratch="$(mktemp -d "${TMPDIR:-/tmp}/linje-release.XXXXXXXX")"
    trap 'rm -rf "$scratch"' EXIT
    rustc --edition=2024 --test packaging/release.rs -o "$scratch/check"
    "$scratch/check"
)
cargo clippy --locked --workspace --all-features --all-targets -- -D warnings
if [[ -z "${ARK_DOCX_SAMPLES:-}" ]]; then
    samples="$(mktemp -d "${TMPDIR:-/tmp}/ark-docx.XXXXXXXX")"
    trap 'rm -rf "$samples"' EXIT
    export ARK_DOCX_SAMPLES="$samples"
fi
cargo test --locked --workspace --all-features
python3 -B packaging/test_docx.py "$ARK_DOCX_SAMPLES"
# Run separately because the UI language is shared with publishing workers.
cargo test --locked --all-features -p linje-binder language_and_date_formats -- --ignored
