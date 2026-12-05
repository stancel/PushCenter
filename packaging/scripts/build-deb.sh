#!/usr/bin/env bash
# Build dist/pushcenter_<version>-1_<arch>.deb.
# Run on Ubuntu 24.04 (or newer) with: build-essential pkg-config
# libgtk-4-dev libadwaita-1-dev librsvg2-bin dpkg-dev, Rust, cargo-deb.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
packaging/scripts/render-icons.sh crates/pushcenter/data/generated
cargo build --release --locked -p pushcenter
mkdir -p dist
cargo deb -p pushcenter --no-build --output dist/
ls -l dist/*.deb
