#!/bin/bash
# Builds target/Tessera-<version>-macos-<arch>.dmg: the application (scripts/bundle-macos.sh), a link to /Applications and a short note,
# with the SHA-256 of the disk image beside it. Nothing to pay for a beta among people who know what they open:
#   scripts/package-macos.sh
# The application is then signed ad hoc, which Gatekeeper does not trust for a downloaded file: the note in the image says how to open it
# (right click > Open, or `xattr -dr com.apple.quarantine /Applications/Tessera.app`).
#
# With an Apple Developer ID (the paid programme), the same script signs and notarises, and the application opens with a double click:
#   SIGN_IDENTITY="Developer ID Application: Name (TEAMID)" NOTARY_PROFILE=tessera scripts/package-macos.sh
# where the profile was stored once with: xcrun notarytool store-credentials tessera --apple-id … --team-id … --password <app-specific password>
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION=$(grep -m1 '^version' Cargo.toml | sed 's/.*"\(.*\)"/\1/')
ARCH=$(uname -m)
APP=target/Tessera.app
DMG="target/Tessera-$VERSION-macos-$ARCH.dmg"

scripts/bundle-macos.sh

# dmgbuild writes the window (background, icon places) itself, without Finder: installed once in target/.dmgbuild
VENV=target/.dmgbuild
# (a venv restored from a build cache can point to a Python that is gone: it is made again when it does not run)
if [ ! -x "$VENV/bin/dmgbuild" ] || ! "$VENV/bin/python3" -c pass 2>/dev/null; then
  rm -rf "$VENV"
  python3 -m venv "$VENV"
  "$VENV/bin/pip" install -q dmgbuild
fi

STAGE=$(mktemp -d)
# the link to the official site: a double click opens the browser
cat > "$STAGE/WEBSITE.webloc" <<WEBLOC
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict><key>URL</key><string>https://tessera-bricks.github.io</string></dict></plist>
WEBLOC
cat > "$STAGE/README.txt" <<NOTE
Tessera $VERSION (beta)

1. Drag Tessera into the Applications folder.
2. If macOS refuses to open it (not signed by Apple):
   right-click Tessera > Open > Open,
   or in Terminal:  xattr -dr com.apple.quarantine /Applications/Tessera.app
3. On first start, Tessera offers to download the LDraw parts library.

Apache 2.0. LEGO(R) is a trademark of the LEGO Group, which does not sponsor Tessera.

--------------------------------------------------------------------------------

Tessera $VERSION (bêta)

1. Glissez Tessera dans le dossier Applications.
2. Si macOS refuse de l'ouvrir (application non signée par Apple) :
   clic droit sur Tessera > Ouvrir > Ouvrir,
   ou, dans le Terminal :  xattr -dr com.apple.quarantine /Applications/Tessera.app
   (Réglages Système > Confidentialité et sécurité > « Ouvrir quand même » fonctionne aussi.)
3. Au premier démarrage, Tessera propose de télécharger la bibliothèque de pièces LDraw.

Apache 2.0. LEGO® est une marque de LEGO Group, qui ne parraine pas Tessera.
NOTE

rm -f "$DMG"
"$VENV/bin/dmgbuild" -s scripts/macos/dmg-settings.py -D app="$APP" -D stage="$STAGE" -D background="$PWD/scripts/macos/dmg-background.tiff" "Tessera $VERSION" "$DMG" >/dev/null
rm -rf "$STAGE"

if [ -n "${SIGN_IDENTITY:-}" ]; then
  codesign --force -s "$SIGN_IDENTITY" --timestamp "$DMG"
  if [ -n "${NOTARY_PROFILE:-}" ]; then
    xcrun notarytool submit "$DMG" --keychain-profile "$NOTARY_PROFILE" --wait
    xcrun stapler staple "$DMG"
  else
    echo "signed, not notarised (NOTARY_PROFILE is not set): Gatekeeper will still warn"
  fi
fi

SUM=$(shasum -a 256 "$DMG" | cut -d' ' -f1)
echo "$SUM  $(basename "$DMG")" > "$DMG.sha256"
echo "built: $DMG ($(du -h "$DMG" | cut -f1))"
echo "sha256: $SUM"
