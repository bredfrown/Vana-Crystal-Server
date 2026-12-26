#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
root="$PWD"
rev=ab8de010c8f0f95a57ec4c6fc1f2f133661909a7
[[ "$(uname -sm)" == 'Darwin arm64' ]] || { echo "Use a native Apple Silicon terminal." >&2; exit 1; }
for tool in git cargo swiftc codesign python3; do
  command -v "$tool" >/dev/null || { echo "Missing $tool" >&2; exit 1; }
done
mkdir -p .build dist
src="$root/.build/vana-client"
if [[ ! -d "$src/.git" ]]; then
  git init -q "$src"
fi
if ! git -C "$src" cat-file -e "$rev^{commit}" 2>/dev/null; then
  git -C "$src" fetch --depth=1 https://github.com/lenonk/vana-client.git "$rev"
fi
cd "$src"
if [[ "$(git rev-parse --verify HEAD 2>/dev/null || true)" != "$rev" ]]; then
  git checkout --detach "$rev"
fi
if git apply --check "$root/client.patch" 2>/dev/null; then
  git apply "$root/client.patch"
elif ! git apply --reverse --check "$root/client.patch"; then
  echo "Move .build aside and retry with a fresh source tree." >&2
  exit 1
fi
mkdir -p release/crystal
cp "$root/crystal.rs" crates/vana-client/src/
cp "$root/Crystal.swift" release/crystal/
cp "$root/package.sh" release/crystal/build.sh
export CARGO_TARGET_DIR="$src/target"
cargo build --release --locked
bash release/crystal/build.sh "$root/dist/Vana Crystal World.app"
echo "Built dist/Vana Crystal World.app"
