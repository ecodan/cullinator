#!/usr/bin/env bash
# Serve a synthetic 60-photo shoot in the browser UI, isolated from real settings.
# Usage: scripts/ui-preview.sh [shoot-dir]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BASE="${TMPDIR:-/tmp}/cullinator-preview"
BASE="${BASE//\/\//\/}"
SHOOT="${1:-$BASE/shoot}"
# One home is shared by every shoot directory on purpose: it keeps real settings out, nothing more.
export CULLINATOR_HOME="$BASE/home"
export CULLINATOR_NO_ANALYSIS=1
mkdir -p "$CULLINATOR_HOME"

CULL="$ROOT/target/release/cull"
if [ ! -x "$CULL" ]; then
  (cd "$ROOT" && cargo build --release -p cullinator-cli)
fi

FFMPEG="${FFMPEG:-$(command -v ffmpeg || true)}"

if [ ! -d "$SHOOT" ] || [ -z "$(ls -A "$SHOOT" 2>/dev/null)" ]; then
  if [ -z "$FFMPEG" ] || [ ! -x "$FFMPEG" ]; then
    echo "ui-preview.sh: ffmpeg not found; install it or set FFMPEG=/path/to/ffmpeg" >&2
    exit 1
  fi
  tmp="$SHOOT.partial"
  rm -rf "$tmp"
  n=0
  for dir in 100CANON 101CANON 102NIKON; do
    mkdir -p "$tmp/$dir"
    for i in $(seq 1 20); do
      n=$((n + 1))
      prefix="IMG"; [ "$dir" = 102NIKON ] && prefix="DSC"
      file="$tmp/$dir/${prefix}_$(printf '%04d' "$n").JPG"
      # Alternate testsrc2 and gradients, with a different seed/hue per photo.
      if [ $((n % 2)) -eq 0 ]; then
        src="testsrc2=size=3000x2000:rate=1"
      else
        src="gradients=size=3000x2000:rate=1:seed=$n:speed=0.02"
      fi
      "$FFMPEG" -v error -y -f lavfi -i "$src" -frames:v 1 \
        -vf "hue=h=$((n * 37 % 360)):s=1.$((n % 5))" -q:v 4 "$file"
    done
  done
  mkdir -p "$(dirname "$SHOOT")"
  # Safe: this branch runs only when $SHOOT is missing or empty.
  rmdir "$SHOOT" 2>/dev/null || true
  mv "$tmp" "$SHOOT"
fi

exec "$CULL" serve "$SHOOT"
