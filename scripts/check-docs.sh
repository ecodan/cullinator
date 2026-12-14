#!/usr/bin/env bash
# The docs-changed alarm. Fails when user-facing code changed since BASE and nothing under
# docs/manual/ did, unless a commit in BASE..HEAD has a line `Docs: none (<reason>)`.
#
# It proves the docs were touched, not that they are right: before each release, run an
# independent audit of the manual against the code.
#
# Usage: scripts/check-docs.sh [BASE_REF]
#   BASE_REF defaults to the previous tag when GITHUB_REF_TYPE=tag, otherwise to the merge-base
#   with origin/main (or main).
set -euo pipefail

WATCHED=(
  app/ui/modules/
  app/ui/locales/en.json
  app/ui/core/shell.js
  crates/cli/src/main.rs
  crates/core/src/settings.rs
  crates/core/src/formats.rs
  crates/core/src/api.rs
)

base="${1:-}"
if [ -z "$base" ]; then
  if [ "${GITHUB_REF_TYPE:-}" = "tag" ]; then
    base="$(git describe --tags --abbrev=0 HEAD^ 2>/dev/null || true)"
    [ -n "$base" ] || { echo "check-docs: no earlier tag, nothing to compare with"; exit 0; }
  else
    ref=origin/main; git rev-parse -q --verify "$ref" >/dev/null || ref=main
    base="$(git merge-base "$ref" HEAD)"
  fi
fi

# Always diff from the merge base, so what the base branch gained since the branch point
# counts neither for nor against this branch.
base="$(git merge-base "$base" HEAD)"
changed="$(git diff --name-only "$base" HEAD)"
code=()
docs=0
while IFS= read -r f; do
  [ -n "$f" ] || continue
  case "$f" in docs/manual/*) docs=1 ;; esac
  for w in "${WATCHED[@]}"; do
    case "$w" in
      */) [[ "$f" == "$w"* ]] && code+=("$f") ;;
      *)  [[ "$f" == "$w" ]] && code+=("$f") ;;
    esac
  done
done <<<"$changed"

if [ "${#code[@]}" -eq 0 ] || [ "$docs" -eq 1 ]; then
  echo "check-docs: ok (${#code[@]} user-facing file(s) changed, docs changed: $docs)"
  exit 0
fi

waiver="$(git log "$base"..HEAD --format=%B | grep -E '^Docs: none' || true)"
if [ -n "$waiver" ]; then
  if grep -qE '^Docs: none \([^)]+\)' <<<"$waiver"; then
    echo "check-docs: waived. $(grep -E '^Docs: none \([^)]+\)' <<<"$waiver" | head -1)"
    exit 0
  fi
  echo "check-docs: a 'Docs: none' line needs a reason in brackets, for example: Docs: none (internal refactor)" >&2
  exit 1
fi

echo "check-docs: user-facing code changed since ${base:0:12} but nothing under docs/manual/ did:" >&2
printf '  %s\n' "${code[@]}" >&2
echo "Update the manual, or add a line to a commit message: Docs: none (<reason>)" >&2
exit 1
