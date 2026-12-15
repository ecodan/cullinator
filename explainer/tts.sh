#!/usr/bin/env bash
# Narration: one wav per scene (Kokoro, local) and out/durations.json with each wav's length.
# Run from anywhere; writes under explainer/out/.
set -euo pipefail
cd "$(dirname "$0")/.."
OUT=explainer/out
VOICE=af_heart
SPEED=0.95

for tool in npx ffprobe python3; do
  command -v "$tool" >/dev/null || { echo "tts.sh: '$tool' is not installed (needed for narration)" >&2; exit 1; }
done

mkdir -p "$OUT/audio" "$OUT/text"

# Kokoro lives in a private venv under out/ (git-ignored), never in the user's own Python.
VENV="$OUT/.venv-tts"
if [ ! -x "$VENV/bin/python" ]; then
  echo "tts: creating $VENV (kokoro-onnx, soundfile)"
  python3 -m venv "$VENV"
  "$VENV/bin/pip" install --quiet kokoro-onnx soundfile
fi
export HYPERFRAMES_PYTHON="$PWD/$VENV/bin/python"
python3 -m explainer.scenes --split "$OUT/text"

for txt in "$OUT"/text/*.txt; do
  id=$(basename "$txt" .txt)
  wav="$OUT/audio/$id.wav"
  echo "tts: $id"
  npx --yes hyperframes tts "$txt" --voice "$VOICE" --speed "$SPEED" --output "$wav" >/dev/null
  [ -s "$wav" ] || { echo "tts.sh: no audio was written for '$id' (is the Kokoro model downloaded? is espeak-ng installed?)" >&2; exit 1; }
done

python3 - "$OUT" <<'PY'
import json, subprocess, sys
from pathlib import Path
out = Path(sys.argv[1])
from explainer.scenes import SCENES
durations = {}
for s in SCENES:
    r = subprocess.run(["ffprobe", "-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", str(out / "audio" / f"{s}.wav")],
                       capture_output=True, text=True, check=True)
    durations[s] = round(float(r.stdout.strip()), 3)
(out / "durations.json").write_text(json.dumps(durations, indent=1))
print("total narration: %.1f s" % sum(durations.values()))
PY
