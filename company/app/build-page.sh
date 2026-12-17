#!/bin/sh
# Builds the page. Usage: ./build-page.sh [--release] [--dist <your own folder>]
# Give your own --dist folder when others are building too, and start editor-dev with --web <that folder>.
app="$(cd "$(dirname "$0")" && pwd)"
export PATH="$app/.tools/bin:$PATH"
cd "$app/ui/shell" && exec trunk build --offline "$@"
