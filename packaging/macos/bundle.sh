#!/usr/bin/env bash
# Build dist/PushCenter.app and dist/PushCenter-<version>-macos-<arch>.dmg
# (EXPERIMENTAL). Run on macOS after `cargo build --release -p pushcenter`,
# with Homebrew: gtk4 libadwaita adwaita-icon-theme librsvg dylibbundler.
#
# The app is ad-hoc signed only (no Apple Developer ID), so the first launch
# needs right-click > Open, or: xattr -dr com.apple.quarantine PushCenter.app
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
arch="$(uname -m)"
brew_prefix="$(brew --prefix)"
target_dir="${CARGO_TARGET_DIR:-target}"
app=dist/PushCenter.app
contents="$app/Contents"
res="$contents/Resources"
fw="$contents/Frameworks"
rm -rf "$app" dist/dmg
mkdir -p "$contents/MacOS" "$res/share/glib-2.0/schemas" "$res/share/icons" "$res/lib" "$fw"

cp "$target_dir/release/pushcenter" "$contents/MacOS/pushcenter"

# dylibbundler asks on stdin when it cannot resolve a library; answer
# "quit" so CI fails at once instead of hanging, and tell it where
# Homebrew keeps everything (loaders copied out of their Cellar lose their
# @loader_path-relative references).
bundle_libs() {
  dylibbundler -of -b -cd -x "$1" -d "$fw" -p @executable_path/../Frameworks/ \
    -s "$brew_prefix/lib" < <(yes quit)
}
bundle_libs "$contents/MacOS/pushcenter"

# Image loaders (SVG icons) plus a loader list with a path placeholder that
# the app fills in at startup.
# -L: Homebrew links the SVG loader in from librsvg; copy the real file.
cp -RL "$brew_prefix/lib/gdk-pixbuf-2.0" "$res/lib/"
loaders="$res/lib/gdk-pixbuf-2.0/2.10.0"
for l in "$loaders"/loaders/*.so; do
  bundle_libs "$l"
done
rm -f "$loaders/loaders.cache"
abs_res="$(cd "$res" && pwd -P)"
GDK_PIXBUF_MODULEDIR="$loaders/loaders" gdk-pixbuf-query-loaders \
  | sed "s|$abs_res|@RESOURCES@|g" > "$loaders/loaders.cache.in"

# GSettings schemas and icon themes.
cp "$brew_prefix/share/glib-2.0/schemas/"*.xml "$res/share/glib-2.0/schemas/" 2>/dev/null || true
glib-compile-schemas "$res/share/glib-2.0/schemas"
cp -R "$brew_prefix/share/icons/Adwaita" "$brew_prefix/share/icons/hicolor" "$res/share/icons/"
rm -rf "$res/share/icons/Adwaita/cursors"   # not used outside Linux
mkdir -p "$res/share/icons/hicolor/scalable/apps"
cp crates/pushcenter/data/io.github.stancel.PushCenter.svg "$res/share/icons/hicolor/scalable/apps/"

# App icon (.icns) from the 1024 px master.
iconset=dist/PushCenter.iconset
rm -rf "$iconset"; mkdir -p "$iconset"
for n in 16 32 128 256 512; do
  sips -z $n $n images/PushCenter-icon-1024.png --out "$iconset/icon_${n}x${n}.png" >/dev/null
  sips -z $((n*2)) $((n*2)) images/PushCenter-icon-1024.png --out "$iconset/icon_${n}x${n}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$res/PushCenter.icns"
rm -rf "$iconset"

cat > "$contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>PushCenter</string>
  <key>CFBundleDisplayName</key><string>PushCenter</string>
  <key>CFBundleIdentifier</key><string>io.github.stancel.PushCenter</string>
  <key>CFBundleVersion</key><string>$version</string>
  <key>CFBundleShortVersionString</key><string>$version</string>
  <key>CFBundleExecutable</key><string>pushcenter</string>
  <key>CFBundleIconFile</key><string>PushCenter</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>LSMinimumSystemVersion</key><string>13.0</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.utilities</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSHumanReadableCopyright</key><string>© 2026 Brad Stancel. GPL-3.0-or-later. Unofficial Pushover Open Client, not released or supported by Pushover.</string>
</dict>
</plist>
PLIST
cp LICENSE "$res/"

# Ad-hoc signature: required for arm64 binaries after dylibbundler edits.
codesign --force --deep --sign - "$app"

mkdir -p dist/dmg
cp -R "$app" dist/dmg/
ln -s /Applications dist/dmg/Applications
dmg="dist/PushCenter-$version-macos-$arch.dmg"
rm -f "$dmg"
hdiutil create -volname "PushCenter" -srcfolder dist/dmg -ov -format UDZO "$dmg"
rm -rf dist/dmg
echo "built $dmg"
