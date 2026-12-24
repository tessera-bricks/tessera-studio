#!/bin/bash
# Builds target/Tessera.app (macOS): an invisible launcher that receives documents from the Finder (and declares .tsra, .mpd and .ldr),
# and inside it the studio as an application of its own, with its tools and the icons. Then `open -a target/Tessera.app file.tsra`, or double-click a file.
#   scripts/bundle-macos.sh [--install]    --install copies the application to /Applications and registers it
#   SIGN_IDENTITY="Developer ID Application: …" scripts/bundle-macos.sh    signs for distribution (see scripts/package-macos.sh)
set -euo pipefail
cd "$(dirname "$0")/.."
APP=target/Tessera.app
VERSION=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)"/\1/')

cargo build --release -p tessera-studio
rm -rf "$APP"
STUDIO="$APP/Contents/Resources/Studio/Tessera.app"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources" "$STUDIO/Contents/MacOS" "$STUDIO/Contents/Resources"

# the launcher (the bundle's main executable): invisible, it receives the documents from the Finder
clang -fobjc-arc -O2 -framework Cocoa -o "$APP/Contents/MacOS/Tessera" scripts/macos/launcher.m
sed "s/@VERSION@/$VERSION/" scripts/macos/Info.plist.in > "$APP/Contents/Info.plist"

# the studio, an application of its own inside (Dock icon, menu bar), with its tools beside it
cp target/release/tessera-studio "$STUDIO/Contents/MacOS/tessera-studio"
[ -f target/release/tessera-tools ] && cp target/release/tessera-tools "$STUDIO/Contents/MacOS/tessera-tools"
sed "s/@VERSION@/$VERSION/" scripts/macos/Studio-Info.plist.in > "$STUDIO/Contents/Info.plist"

# the icon: an iconset made from the 256 px picture, in both bundles
ICONSET=$(mktemp -d)/Tessera.iconset
mkdir -p "$ICONSET"
SRC=crates/tessera-studio-ui/assets/tessera-icon-256.png
for size in 16 32 64 128 256; do
  sips -z $size $size "$SRC" --out "$ICONSET/icon_${size}x${size}.png" >/dev/null
done
cp "$ICONSET/icon_32x32.png" "$ICONSET/icon_16x16@2x.png"
cp "$ICONSET/icon_64x64.png" "$ICONSET/icon_32x32@2x.png"
cp "$ICONSET/icon_256x256.png" "$ICONSET/icon_128x128@2x.png"
rm "$ICONSET/icon_64x64.png"
iconutil -c icns "$ICONSET" -o "$APP/Contents/Resources/Tessera.icns"
cp "$APP/Contents/Resources/Tessera.icns" "$STUDIO/Contents/Resources/Tessera.icns"

# the Finder's preview (space bar) of .tsra and .mpd: a Quick Look extension, built with clang alone
PLUGIN="$APP/Contents/PlugIns/TesseraPreview.appex"
mkdir -p "$PLUGIN/Contents/MacOS"
clang -fobjc-arc -O2 -fapplication-extension -e _NSExtensionMain -framework Cocoa -framework QuickLookUI -framework UniformTypeIdentifiers -lz \
  -o "$PLUGIN/Contents/MacOS/TesseraPreview" scripts/macos/preview/PreviewProvider.m scripts/macos/preview/preview_html.m
sed "s/@VERSION@/$VERSION/" scripts/macos/preview/Info.plist.in > "$PLUGIN/Contents/Info.plist"

# the icons of the documents (made by scripts/macos/make_doc_icons.py)
cp scripts/macos/TesseraArchive.icns scripts/macos/TesseraModel.icns "$APP/Contents/Resources/"

# Signed: with SIGN_IDENTITY (a "Developer ID Application: …" certificate of the keychain) for a build to hand out, else ad hoc (this machine only;
# without any signature Gatekeeper may refuse the launcher). Nested code first, the extension with its sandbox. A real identity also gets the hardened runtime
# (what the notarisation asks for) and a timestamp.
IDENTITY="${SIGN_IDENTITY:--}"
SIGN=(--force -s "$IDENTITY")
[ "$IDENTITY" != "-" ] && SIGN+=(--options runtime --timestamp)
codesign "${SIGN[@]}" --entitlements scripts/macos/preview/preview.entitlements "$PLUGIN" >/dev/null 2>&1 || echo "codesign (preview): skipped"
codesign "${SIGN[@]}" --deep "$STUDIO" >/dev/null 2>&1 || echo "codesign (studio): skipped"
codesign "${SIGN[@]}" "$APP" >/dev/null 2>&1 || echo "codesign: skipped"

if [ "${1:-}" = "--install" ]; then
  rm -rf /Applications/Tessera.app
  cp -R "$APP" /Applications/Tessera.app
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f /Applications/Tessera.app
  pluginkit -a /Applications/Tessera.app/Contents/PlugIns/TesseraPreview.appex 2>/dev/null || true
  pluginkit -e use -i app.tessera.studio.preview 2>/dev/null || true
  echo "installed: /Applications/Tessera.app"
else
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -f "$APP"
  echo "built: $APP"
fi
