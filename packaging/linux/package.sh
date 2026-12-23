#!/bin/sh
# Usage: package.sh <binary> <version> <output folder>. Creates a .deb and a .tar.gz.
set -eu
here=$(dirname "$0")
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
mkdir -p "$3"

usr="$root/deb/usr"
install -Dm755 "$1" "$usr/bin/image-compare"
install -Dm644 "$here/image-compare.desktop" "$usr/share/applications/image-compare.desktop"
install -Dm644 "$here/../../assets/icon.svg" \
    "$usr/share/icons/hicolor/scalable/apps/image-compare.svg"
tar -C "$usr" --owner=0 --group=0 -czf "$3/image-compare-$2-linux-x86_64.tar.gz" .

mkdir "$root/deb/DEBIAN"
cat > "$root/deb/DEBIAN/control" <<CONTROL
Package: image-compare
Version: $2
Architecture: amd64
Maintainer: ayush-eubrics01 <ayush-eubrics01@users.noreply.github.com>
Section: graphics
Priority: optional
Depends: libc6 (>= 2.35), libgcc-s1, libxcb1, libxkbcommon0, libxkbcommon-x11-0, libvulkan1 | libegl1
Recommends: xdg-desktop-portal, mesa-vulkan-drivers
Description: Compare original images with their AI-edited versions
 Shows an original image next to one or two edited versions, found by filename.
CONTROL
dpkg-deb --build --root-owner-group "$root/deb" "$3/image-compare-$2-linux-x86_64.deb"
