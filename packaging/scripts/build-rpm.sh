#!/usr/bin/env bash
# Build dist/pushcenter-<version>-1.<arch>.rpm.
# Run on Fedora 42 (or newer) with: gcc pkgconf-pkg-config gtk4-devel
# libadwaita-devel librsvg2-tools rpm-build, Rust, cargo-generate-rpm.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
packaging/scripts/render-icons.sh crates/pushcenter/data/generated
cargo build --release --locked -p pushcenter
mkdir -p dist
cargo generate-rpm -p crates/pushcenter --output dist/
ls -l dist/*.rpm
