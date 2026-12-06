#!/usr/bin/env bash
# Print the Flathub copy of the manifest, pinned to a release tag.
# Usage: packaging/flatpak/flathub-manifest.sh v0.1.1 > io.github.stancel.PushCenter.yml
# The tag must exist on GitHub; its commit is looked up and pinned too.
set -euo pipefail
tag="${1:?usage: flathub-manifest.sh vX.Y.Z}"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
commit="$(git ls-remote https://github.com/stancel/PushCenter.git "refs/tags/$tag^{}" | cut -f1)"
[ -n "$commit" ] || commit="$(git ls-remote https://github.com/stancel/PushCenter.git "refs/tags/$tag" | cut -f1)"
[ -n "$commit" ] || { echo "tag $tag not found on GitHub" >&2; exit 1; }
awk -v tag="$tag" -v commit="$commit" '
  /# SOURCE-BEGIN/ {
    print "      - type: git"
    print "        url: https://github.com/stancel/PushCenter.git"
    print "        tag: " tag
    print "        commit: " commit
    skipping = 1; next
  }
  /# SOURCE-END/ { skipping = 0; next }
  !skipping
' "$here/io.github.stancel.PushCenter.yml" | sed '/^# This copy builds/,/^#     --repo=repo/d'
