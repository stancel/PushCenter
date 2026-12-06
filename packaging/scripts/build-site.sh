#!/usr/bin/env bash
# Assemble the website (GitHub Pages) into OUTDIR, default _site/.
# The page sources live in site/; the icon and screenshots are copied in
# from images/ and docs/images/ so each image exists once in the repo.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
out="${1:-_site}"
rm -rf "$out"
cp -r site "$out"
mkdir -p "$out/assets"
cp images/PushCenter-icon.svg images/PushCenter-icon-1024.png "$out/assets/"
cp docs/images/pushcenter-main.png docs/images/pushcenter-message.png "$out/assets/"
touch "$out/.nojekyll"

# Sitemap <lastmod>: date of the last commit that changed the site's
# content (today if git history is unavailable).
lastmod="$(git log -1 --format=%cs -- site images docs/images 2>/dev/null || true)"
lastmod="${lastmod:-$(date -u +%F)}"
sed -i.bak "s|<lastmod>[^<]*</lastmod>|<lastmod>$lastmod</lastmod>|" "$out/sitemap.xml"
rm -f "$out/sitemap.xml.bak"
echo "site assembled in $out"
