#!/usr/bin/env bash
# Assemble a self-contained Windows build in dist/PushCenter (EXPERIMENTAL).
# Run in an MSYS2 UCRT64 shell after `cargo build --release -p pushcenter`,
# with gtk4, libadwaita, librsvg, adwaita-icon-theme and python installed.
#
# Layout (GTK finds share\ and lib\ relative to bin\):
#   PushCenter\bin\pushcenter.exe + DLLs
#   PushCenter\lib\gdk-pixbuf-2.0\...   image loaders (SVG icons)
#   PushCenter\share\glib-2.0\schemas   GSettings schemas
#   PushCenter\share\icons\{Adwaita,hicolor}
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
prefix="${MINGW_PREFIX:-/ucrt64}"
target_dir="${CARGO_TARGET_DIR:-target}"
out=dist/PushCenter
rm -rf "$out"
mkdir -p "$out/bin" "$out/lib" "$out/share/glib-2.0/schemas" "$out/share/icons"

cp "$target_dir/release/pushcenter.exe" "$out/bin/"

# Copy every DLL from the MSYS2 prefix that a binary needs (recursively,
# as ldd lists the whole tree).
copy_deps() {
  ldd "$1" | awk -v p="$prefix" 'index($3, p) == 1 { print $3 }' | while read -r dll; do
    [ -e "$out/bin/$(basename "$dll")" ] || cp "$dll" "$out/bin/"
  done
}
copy_deps "$out/bin/pushcenter.exe"

# Image loaders, and a loader list with the install path left as a
# placeholder (filled in by the app at startup).
cp -r "$prefix/lib/gdk-pixbuf-2.0" "$out/lib/"
loaders="$out/lib/gdk-pixbuf-2.0/2.10.0"
for l in "$loaders"/loaders/*.dll; do copy_deps "$l"; done
rm -f "$loaders/loaders.cache"
win_out="$(cygpath -m "$(realpath "$out")")"
GDK_PIXBUF_MODULEDIR="$loaders/loaders" gdk-pixbuf-query-loaders \
  | sed "s|$win_out|@RESOURCES@|g; s|$(realpath "$out")|@RESOURCES@|g" \
  > "$loaders/loaders.cache.in"

cp "$prefix/share/glib-2.0/schemas/gschemas.compiled" "$out/share/glib-2.0/schemas/"
cp -r "$prefix/share/icons/Adwaita" "$prefix/share/icons/hicolor" "$out/share/icons/"
rm -rf "$out/share/icons/Adwaita/cursors"   # not used outside Linux
mkdir -p "$out/share/icons/hicolor/scalable/apps"
cp crates/pushcenter/data/io.github.stancel.PushCenter.svg "$out/share/icons/hicolor/scalable/apps/"
gtk4-update-icon-cache -q -t -f "$out/share/icons/hicolor" || true
gtk4-update-icon-cache -q -t -f "$out/share/icons/Adwaita" || true

# App icon for the installer and shortcuts.
packaging/scripts/render-icons.sh dist/icons
python packaging/scripts/make-ico.py dist/icons/hicolor dist/pushcenter.ico
cp dist/pushcenter.ico "$out/"

cp LICENSE README.rst "$out/"
echo "bundled $(du -sh "$out" | cut -f1) into $out"
