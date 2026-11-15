#!/bin/sh
# Rakit dim.app dari binary yang sudah di-build: make.sh <debug|release>
set -eu
profile="${1:-release}"
root="$(cd "$(dirname "$0")/../../.." && pwd)"
bundle="$root/apps/mac/bundle"
app="$root/target/$profile/dim.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bundle/Info.plist" "$app/Contents/Info.plist"
cp "$root/target/$profile/dim-mac" "$app/Contents/MacOS/dim-mac"

# Ikon: icon.svg digambar ke semua ukuran yang diminta macOS, lalu dijadikan dim.icns.
# sips dan iconutil bawaan macOS, jadi tidak perlu alat tambahan.
iconset="$(mktemp -d)/dim.iconset"
mkdir -p "$iconset"
for size in 16 32 128 256 512; do
	double=$((size * 2))
	sips -s format png -z "$size" "$size" "$bundle/icon.svg" --out "$iconset/icon_${size}x${size}.png" >/dev/null
	sips -s format png -z "$double" "$double" "$bundle/icon.svg" --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$iconset" -o "$app/Contents/Resources/dim.icns"
rm -rf "$(dirname "$iconset")"

echo "$app"
