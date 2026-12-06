#!/usr/bin/env bash
# Line coverage of the Rust tests, per file. Needs only rustup's llvm-tools component.
#   scripts/coverage.sh            summary per file
#   scripts/coverage.sh missed F   uncovered lines of source file F (e.g. core/src/cache.rs)
# The build goes to target/coverage so it does not disturb normal builds. Child processes the
# tests start (the `cull` binary) are counted too, for any
# process that exits normally (a killed process records nothing).
set -euo pipefail
cd "$(dirname "$0")/.."
rustup component add llvm-tools >/dev/null 2>&1 || true
bin="$(rustc --print sysroot)/lib/rustlib/$(rustc -vV | sed -n 's/host: //p')/bin"
out="target/coverage"
export CARGO_TARGET_DIR="$out/build"
export RUSTFLAGS="-C instrument-coverage"
packages=(-p cullinator-core -p cullinator-cli)
objects() {
  cargo test "${packages[@]}" --no-run --message-format=json 2>/dev/null | python3 -c '
import sys, json
for line in sys.stdin:
    try: m = json.loads(line)
    except ValueError: continue
    if m.get("reason") == "compiler-artifact" and m.get("executable"): print(m["executable"])'
}
if [[ "${1:-}" != "missed" ]]; then
  rm -rf "$out/prof"; mkdir -p "$out/prof"
  status=0
  LLVM_PROFILE_FILE="$PWD/$out/prof/%p-%m.profraw" cargo test "${packages[@]}" -q > "$out/test.log" 2>&1 || status=$?
  if [[ $status -ne 0 ]]; then
    grep -E "FAILED|panicked" "$out/test.log" >&2 || true
    echo "coverage: tests failed (full log: $out/test.log); the numbers below miss what the failing tests did not reach" >&2
  fi
  "$bin/llvm-profdata" merge -sparse "$out"/prof/*.profraw -o "$out/all.profdata"
fi
args=()
while read -r f; do args+=(-object "$f"); done < <(objects)
ignore='(\.cargo|/rustc/|/tests/|registry|rustlib)'
if [[ "${1:-}" == "missed" ]]; then
  "$bin/llvm-cov" show "${args[@]}" -instr-profile="$out/all.profdata" --ignore-filename-regex="$ignore" -sources "$PWD/crates/${2:?source file, e.g. core/src/cache.rs}" 2>/dev/null \
    | awk -F'|' '$2 ~ /^ *0$/ { sub(/^ */, "", $1); print $1 ":" $3 }'
  exit
fi
"$bin/llvm-cov" report "${args[@]}" -instr-profile="$out/all.profdata" --ignore-filename-regex="$ignore" 2>/dev/null | python3 -c '
import sys
for line in sys.stdin:
    p = line.split()
    if len(p) < 13 or p[0] == "Filename" or p[0].startswith("-"): continue
    print(f"{p[0]:<34} {int(p[7]):>5} lines  {p[9]:>7}  missed {int(p[8]):>4}")'
exit "${status:-0}"
