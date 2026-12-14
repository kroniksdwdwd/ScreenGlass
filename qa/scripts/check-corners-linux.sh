#!/usr/bin/env bash
# Screenshot the ScreenGlass panel and print the colour of its four corners.
#
# X11:     sudo apt install xdotool imagemagick   (or dnf/pacman equivalents)
# Wayland: grim + imagemagick; the panel rectangle is then entered by hand.
#
# A transparent corner shows the wallpaper colour. A black corner (0,0,0) means
# the compositor is not honouring the RGBA window, or no compositor is running.
set -euo pipefail

OUT="${TMPDIR:-/tmp}/screenglass-corners"
mkdir -p "$OUT"

MAGICK="$(command -v magick || command -v convert || true)"
if [ -z "$MAGICK" ]; then
  echo "ImageMagick is required: sudo apt install imagemagick" >&2
  exit 1
fi

sample() {
  # $1 = image, $2 = label, $3 = x, $4 = y
  "$MAGICK" "$1" -format "$2=%[pixel:p{$3,$4}]\n" info:
}

if [ "${XDG_SESSION_TYPE:-x11}" = "x11" ] && command -v xdotool >/dev/null 2>&1; then
  WID="$(xdotool search --name '^ScreenGlass$' 2>/dev/null | head -n1 || true)"
  if [ -z "$WID" ]; then
    echo "ScreenGlass panel window not found. Open the panel from the tray first." >&2
    exit 1
  fi
  eval "$(xdotool getwindowgeometry --shell "$WID")"
  xdotool windowactivate "$WID" >/dev/null 2>&1 || true
  sleep 0.5
  "$MAGICK" -window root "$OUT/full.png"
else
  if ! command -v grim >/dev/null 2>&1; then
    echo "Wayland needs grim, X11 needs xdotool + imagemagick." >&2
    exit 1
  fi
  grim "$OUT/full.png"
  echo "Wayland: saved $OUT/full.png"
  echo "Enter the panel rectangle from a screenshot tool, e.g. 525x775+540+250, then:"
  echo "  $MAGICK $OUT/full.png -crop 525x775+540+250 +repage $OUT/panel.png"
  echo "  $MAGICK $OUT/panel.png -format 'TL=%[pixel:p{2,2}] TR=%[pixel:p{W-3,2}] BL=%[pixel:p{2,H-3}] BR=%[pixel:p{W-3,H-3}] MID=%[pixel:p{W/2,40}]\\n' info:"
  exit 0
fi

# X11: xdotool exported X, Y, WIDTH and HEIGHT.
"$MAGICK" "$OUT/full.png" -crop "${WIDTH}x${HEIGHT}+${X}+${Y}" +repage "$OUT/panel.png"

echo "panel: ${WIDTH}x${HEIGHT}+${X}+${Y}"
sample "$OUT/full.png" "desktop" "$((X - 6))" "$((Y - 6))"
sample "$OUT/panel.png" "TL" 2 2
sample "$OUT/panel.png" "TR" "$((WIDTH - 3))" 2
sample "$OUT/panel.png" "BL" 2 "$((HEIGHT - 3))"
sample "$OUT/panel.png" "BR" "$((WIDTH - 3))" "$((HEIGHT - 3))"
sample "$OUT/panel.png" "MID" "$((WIDTH / 2))" 40

# Zoom the corners so the shape is obvious in an image viewer.
"$MAGICK" "$OUT/panel.png" -crop 46x46+0+0 +repage -scale 600% "$OUT/corner-tl.png"
"$MAGICK" "$OUT/panel.png" -crop 46x46+"$((WIDTH - 46))"+"$((HEIGHT - 46))" +repage -scale 600% "$OUT/corner-br.png"
echo "saved to $OUT"
