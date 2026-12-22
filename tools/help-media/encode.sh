#!/usr/bin/env bash
# Encode one tooltip media file (SPEC-U05 contracts/content-workflow.md §3). Needs ffmpeg and libwebp.
# Usage: tools/help-media/encode.sh <src.mp4|src.png> <tool.key>
set -euo pipefail

[ $# -eq 2 ] || { echo "usage: encode.sh <src.mp4|src.png> <tool.key>" >&2; exit 2; }
src=$1 key=$2
[[ $key =~ ^[a-z][a-z0-9_]*(\.[a-z0-9_]+)+$ ]] || { echo "invalid key: $key" >&2; exit 2; }

out="$(cd "$(dirname "$0")/../.." && pwd)/ui/public/assets/help"
mkdir -p "$out"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
# Fill 240x150 and crop the overflow, never distort.
fit="scale=240:150:force_original_aspect_ratio=increase,crop=240:150"

case "${src,,}" in
  *.mp4)
    ffmpeg -v error -i "$src" -t 3 -vf "fps=15,$fit" "$tmp/%04d.png"
    img2webp -loop 2 -d 67 -lossy -q 70 -m 6 "$tmp"/*.png -o "$out/$key.webp"
    cwebp -quiet -q 70 -m 6 "$tmp/0001.png" -o "$out/$key.poster.webp"
    ;;
  *.png)
    ffmpeg -v error -i "$src" -vf "$fit" -frames:v 1 "$tmp/still.png"
    cwebp -quiet -q 70 -m 6 "$tmp/still.png" -o "$out/$key.webp"
    ;;
  *)
    echo "source must be .mp4 or .png: $src" >&2
    exit 2
    ;;
esac

echo "Wrote $out/$key*.webp. Add each file to tools/help-media/sources.json, then run: pnpm help:media"
