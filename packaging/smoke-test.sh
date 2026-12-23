#!/usr/bin/env bash
# Usage: smoke-test.sh <application> <screenshot.png>
# Starts the application with two matching images and fails if it does not keep running.
# On Linux it also fails if the images are not visible.
set -euo pipefail
work=$(mktemp -d)
mkdir -p "$work/originals" "$work/edits" "$work/config/image-compare"

bmp() { # 100 x 100 pixels in one color, given as escaped blue, green and red bytes
    printf 'BM\x66\x75\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x64\0\0\0\x64\0\0\0\x01\0\x18\0'
    printf '\0\0\0\0\x30\x75\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0'
    for _ in $(seq 10000); do printf "$1"; done
}
bmp '\x20\x40\xe0' > "$work/originals/photo_001.bmp"
bmp '\xe0\x80\x20' > "$work/edits/photo_001_edited.bmp"

native() { if command -v cygpath > /dev/null; then cygpath -w "$1"; else echo "$1"; fi; }
printf 'originals=%s\nedits=%s\n' "$(native "$work/originals")" "$(native "$work/edits")" \
    > "$work/config/image-compare/settings"
export XDG_CONFIG_HOME="$work/config" APPDATA
APPDATA=$(native "$work/config")

"$1" > "$work/log" 2>&1 &
app=$!
sleep 10
case "$(uname)" in
    Darwin) screencapture -x "$2" || true ;;
    Linux) xwd -root -silent | convert xwd:- "$2" ;;
    *) powershell -NoProfile -Command "Add-Type -A System.Windows.Forms,System.Drawing; \
        \$s = [Windows.Forms.Screen]::PrimaryScreen.Bounds; \
        \$b = New-Object Drawing.Bitmap \$s.Width, \$s.Height; \
        [Drawing.Graphics]::FromImage(\$b).CopyFromScreen(0, 0, 0, 0, \$b.Size); \
        \$b.Save('$(native "$2")')" || true ;;
esac
cat "$work/log"
kill "$app" || { echo "The application did not keep running"; exit 1; }
if [ "$(uname)" = Linux ]; then
    colors=$(convert "$2" -depth 8 -format '%[pixel:p{320,380}] %[pixel:p{960,380}]' info:)
    echo "Colors on screen: $colors"
    [ "$colors" = "srgb(224,64,32) srgb(32,128,224)" ] || { echo "Images not visible"; exit 1; }
fi
echo "The application is running and was captured"
