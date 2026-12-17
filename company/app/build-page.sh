#!/bin/sh
# Builds the page, and the simple window's page beside it (in <dist>/simple).
# Usage: ./build-page.sh [--release] [--dist <your own folder>]
# Give your own --dist folder when others are building too, and start editor-dev with --web <that folder>.
app="$(cd "$(dirname "$0")" && pwd)"
export PATH="$app/.tools/bin:$PATH"
dist="$app/ui/shell/dist"
release=""
while [ $# -gt 0 ]; do
  case "$1" in
    --dist) dist="$2"; shift 2 ;;
    --release) release="--release"; shift ;;
    *) echo "unknown option $1"; exit 2 ;;
  esac
done
# The big page first: Trunk empties its folder, and the simple page lives inside it.
(cd "$app/ui/shell" && trunk build --offline $release --dist "$dist") || exit 1
(cd "$app/ui/simple" && trunk build --offline $release --dist "$dist/simple")
