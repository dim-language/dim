#!/bin/sh
# Rakit dim.app dari binary yang sudah di-build: make.sh <debug|release>
set -eu
profile="${1:-release}"
root="$(cd "$(dirname "$0")/../../.." && pwd)"
app="$root/target/$profile/dim.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS"
cp "$root/apps/mac/bundle/Info.plist" "$app/Contents/Info.plist"
cp "$root/target/$profile/dim-mac" "$app/Contents/MacOS/dim-mac"
echo "$app"
