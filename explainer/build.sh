#!/usr/bin/env bash
# One command from source to explainer/out/cullinator-overview.mp4.
#   bash explainer/build.sh [--quality draft|standard|high]
# Stages run in order and the first failure stops the build, naming the stage.
set -Eeuo pipefail
cd "$(dirname "$0")/.."

QUALITY=high
while [ $# -gt 0 ]; do
  case "$1" in
    --quality) QUALITY="${2:?--quality needs draft, standard or high}"; shift 2 ;;
    -h|--help) sed -n '2,4p' "$0"; exit 0 ;;
    *) echo "build.sh: unknown option $1" >&2; exit 2 ;;
  esac
done
case "$QUALITY" in draft|standard|high) ;; *) echo "build.sh: quality must be draft, standard or high" >&2; exit 2 ;; esac

STAGE=start
trap 'echo "build.sh: FAILED at stage: $STAGE" >&2' ERR
banner() { STAGE="$1"; echo; echo "=== $STAGE ==="; }

stage_binary()   { banner "1/5 build the release cull"; cargo build --release -p cullinator-cli; }
stage_narration(){ banner "2/5 narration (Kokoro text-to-speech)"; bash explainer/tts.sh; }
stage_record()   { banner "3/5 record the real UI (director)"; python3 -m explainer.director; }
stage_compose()  { banner "4/5 compositions (captions, key caps, window)"; python3 -m explainer.video.build_compositions; }
stage_render()   {
  banner "5/5 render ($QUALITY)"
  (cd explainer/video && npx --yes hyperframes lint && npx --yes hyperframes render --quality "$QUALITY" --output ../out/cullinator-overview.mp4)
}

stage_binary
stage_narration
stage_record
stage_compose
stage_render
echo; echo "done: explainer/out/cullinator-overview.mp4"
