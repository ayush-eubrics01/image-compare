#!/bin/sh
# Usage: package.sh <universal binary> <version> <output folder>. Creates a .dmg.
set -eu
here=$(dirname "$0")
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
mkdir -p "$3"

app="$root/AI Image Compare.app/Contents"
mkdir -p "$app/MacOS" "$app/Resources"
install -m755 "$1" "$app/MacOS/image-compare"
cp "$here/../../assets/icon.icns" "$app/Resources/icon.icns"
sed "s/VERSION/$2/" "$here/Info.plist" > "$app/Info.plist"
# Apple silicon only runs signed code. This signature does not identify a developer.
codesign --force --sign - "$root/AI Image Compare.app"
ln -s /Applications "$root/Applications"
hdiutil create -volname "AI Image Compare" -srcfolder "$root" -ov -format UDZO \
    "$3/image-compare-$2-macos-universal.dmg"
