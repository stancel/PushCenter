#!/usr/bin/env bash
# Render the app icon SVG to the PNG sizes desktops and installers use.
# Usage: render-icons.sh OUTDIR   (creates OUTDIR/hicolor/NxN/apps/<id>.png)
# Needs rsvg-convert (Debian/Ubuntu: librsvg2-bin; Fedora: librsvg2-tools;
# MSYS2: mingw-w64-ucrt-x86_64-librsvg).
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
svg="$here/../../crates/pushcenter/data/io.github.stancel.PushCenter.svg"
out="${1:?usage: render-icons.sh OUTDIR}"
for n in 16 24 32 48 64 128 256 512; do
  mkdir -p "$out/hicolor/${n}x${n}/apps"
  rsvg-convert -w "$n" -h "$n" "$svg" \
    -o "$out/hicolor/${n}x${n}/apps/io.github.stancel.PushCenter.png"
done
echo "rendered icons into $out"
