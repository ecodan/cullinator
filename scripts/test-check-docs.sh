#!/usr/bin/env bash
# Tests scripts/check-docs.sh in throwaway git repositories. No network, no real history.
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
CHECK="$HERE/check-docs.sh"
FAILED=0

# new_repo <dir>: a repository with one base commit that has every watched path and a manual.
new_repo() {
  local d="$1"
  mkdir -p "$d" && cd "$d" || exit 1
  git init -q . && git config user.email t@t && git config user.name t && git config commit.gpgsign false
  mkdir -p docs/manual app/ui/modules/cull crates/cli/src crates/core/src app/ui/locales app/ui/core
  echo one > docs/manual/01-a.md
  echo one > app/ui/modules/cull/index.js
  echo one > crates/cli/src/main.rs
  echo one > crates/core/src/settings.rs
  echo one > README.txt
  git add -A && git commit -q -m base && git tag base
}

# expect <name> <want-exit> <must-contain-or-empty> <cmd...>
expect() {
  local name="$1" want="$2" needle="$3"; shift 3
  local out rc
  out="$("$@" 2>&1)"; rc=$?
  if [ "$rc" != "$want" ] || { [ -n "$needle" ] && ! grep -qF -- "$needle" <<<"$out"; }; then
    echo "FAIL  $name (exit $rc, wanted $want; needle '$needle')"; echo "$out" | sed 's/^/      /'; FAILED=1
  else
    echo "PASS  $name"
  fi
}

T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT

new_repo "$T/a"; echo two > app/ui/modules/cull/index.js; git commit -qam "ui change"
expect "user-facing change only fails and names the file" 1 "app/ui/modules/cull/index.js" bash "$CHECK" base

new_repo "$T/b"; echo two > app/ui/modules/cull/index.js; echo two > docs/manual/01-a.md; git commit -qam "ui change and docs"
expect "with a docs/manual change passes" 0 "" bash "$CHECK" base

new_repo "$T/c"; echo two > crates/cli/src/main.rs; git commit -qam "cli flag

Docs: none (internal refactor, no behaviour change)"
expect "a Docs: none (reason) commit passes and prints the reason" 0 "internal refactor" bash "$CHECK" base

new_repo "$T/d"; echo two > crates/cli/src/main.rs; git commit -qam "cli flag

Docs: none"
expect "Docs: none without a reason fails" 1 "reason" bash "$CHECK" base

new_repo "$T/e"; echo two > docs/manual/01-a.md; echo two > README.txt; git commit -qam "docs and readme"
expect "a docs-only change passes" 0 "" bash "$CHECK" base
cd "$T/e" && echo three > README.txt && git commit -qam "readme"
expect "a non-user-facing change passes" 0 "" bash "$CHECK" base

# The base ref moved on after the branch point: main gained a docs change the branch lacks.
new_repo "$T/f"; git branch -q main 2>/dev/null || git branch -M main
git checkout -q -b feature; echo two > app/ui/modules/cull/index.js; git commit -qam "ui change"
git checkout -q main; echo two > docs/manual/01-a.md; git commit -qam "docs on main"; git checkout -q feature
expect "docs added to main after the branch point do not excuse the branch" 1 "app/ui/modules/cull/index.js" bash "$CHECK" main

exit $FAILED
