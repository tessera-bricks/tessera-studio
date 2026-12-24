#!/bin/sh
# Builds the npm package `@tessera/studio` into web/npm-out (and its tarball next to it): the wasm of the studio,
# the starter (web/npm/index.js) and the worker of the ground. No LDraw library needed.
#   web/pack-npm.sh [--dry-run]
# Needs: rustup target add wasm32-unknown-unknown, wasm-bindgen-cli at the version of the crate (Cargo.lock).
set -e
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
out=web/npm-out
rm -rf "$out"
mkdir -p "$out"
cargo build -p tessera-studio --lib --target wasm32-unknown-unknown --release
wasm-bindgen --target web --out-dir "$out/pkg" target/wasm32-unknown-unknown/release/tessera_studio.wasm
wasm=$out/pkg/tessera_studio_bg.wasm
if command -v wasm-opt >/dev/null 2>&1; then
  wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals -o "$wasm.opt" "$wasm" && mv "$wasm.opt" "$wasm"
fi
cp web/npm/package.json web/npm/index.js web/npm/index.d.ts "$out/"
# the worker sits next to pkg/ in the package (in the pages it sits in js/, beside ../studio/pkg)
sed "s#'../studio/pkg/tessera_studio.js'#'./pkg/tessera_studio.js'#" web/src/js/ground-worker.js > "$out/ground-worker.js"
cp LICENSE NOTICE "$out/" 2>/dev/null || true
(cd "$out" && npm pack ${1:+"$1"} --pack-destination .. 2>&1 | tail -20)
echo "package: $out ($(wc -c < "$wasm") bytes of wasm, $(gzip -9 -c "$wasm" | wc -c) gzipped)"
