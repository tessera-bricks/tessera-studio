#!/bin/sh
# Builds the web pages into web/dist, the folder to serve: src/ as it is, the studio compiled to wasm, the
# library file lists, and links to the LDraw library and to the demo models.
#   web/build.sh [--no-ldraw] [--ldraw-url URL]
# Needs: rustup target add wasm32-unknown-unknown, and wasm-bindgen-cli at the same version as the
# wasm-bindgen crate (see Cargo.lock). The library: LDRAWDIR, else the one Tessera downloaded.
# --no-ldraw: no library link and no file lists (a build for a server that holds the library elsewhere; ?ldraw= says where).
# --ldraw-url URL: implies --no-ldraw, and makes URL the default library (web/dist/js/config.js); the file lists of the
#   library (ldraw-parts.txt, ldraw-index.txt) are then read from URL too (tessera-ldraw publishes them).
# The viewer (`<tessera-viewer>`) is not part of these pages: it has its own demo in tessera-engine/web/demo.
set -e
ldraw_wanted=1
ldraw_url=
while [ $# -gt 0 ]; do
  case $1 in
    --no-ldraw) ldraw_wanted=0 ;;
    --ldraw-url) ldraw_wanted=0; ldraw_url=${2:?--ldraw-url needs an address}; shift ;;
    *) echo "usage: web/build.sh [--no-ldraw] [--ldraw-url URL]" >&2; exit 2 ;;
  esac
  shift
done
cd "$(dirname "$0")/.."
export PATH="$HOME/.cargo/bin:$PATH"
dist=web/dist
# a clean folder: no page of an earlier build stays (the library and model links are made again below)
rm -rf "$dist"
mkdir -p "$dist"
cp -R web/src/. "$dist/"
# The demo models stay a link to the sources: a file dropped in web/src/assets/models/ is served without a rebuild.
rm -rf "$dist/assets/models"
ln -sfn ../../src/assets/models "$dist/assets/models"

if [ "$ldraw_wanted" = 1 ]; then
  ldraw=${LDRAWDIR:-$HOME/Library/Application Support/Tessera/ldraw}
  [ -f "$ldraw/LDConfig.ldr" ] || { echo "no LDraw library at $ldraw (set LDRAWDIR, or use --no-ldraw)" >&2; exit 1; }
  ln -sfn "$ldraw" "$dist/ldraw"
  # The manifest of the library (one path per line: parts/3001.dat, p/stud.dat...): the browser asks
  # only for files that exist, instead of trying parts/, p/ and models/ one after the other (404s).
  (cd "$dist/ldraw" && find -L parts p models -type f \( -iname '*.dat' -o -iname '*.ldr' -o -iname '*.mpd' \) 2>/dev/null | sort) > "$dist/ldraw-files.txt"
fi

if [ -n "$ldraw_url" ]; then
  printf "export default { ldraw: '%s', lists: '%s' };\n" "$ldraw_url" "$ldraw_url" > "$dist/js/config.js"
fi

cargo build -p tessera-studio --lib --target wasm32-unknown-unknown --release
mkdir -p "$dist/studio"
wasm-bindgen --target web --out-dir "$dist/studio/pkg" target/wasm32-unknown-unknown/release/tessera_studio.wasm
if [ "$ldraw_wanted" = 1 ]; then
  cargo build -p tessera-studio --release
  ./target/release/tessera-studio index > "$dist/ldraw-index.txt"
  ./target/release/tessera-studio index --parts > "$dist/ldraw-parts.txt"
fi
echo "$dist ready"
