#!/usr/bin/env bash
# Construit OptiMole.app (universel : Apple Silicon + Intel) et l'outil en ligne de commande,
# puis les archive dans dist/. À lancer sur un Mac (ou le runner macOS de GitHub Actions).
#
#   tools/macos-bundle.sh            → dist/OptiMole-macOS.zip, dist/optimole-cli-macOS.zip
#
# Signature « ad hoc » seulement (pas de certificat Apple payant) : au premier lancement, macOS
# demande de confirmer l'ouverture (clic droit › Ouvrir, ou Réglages › Confidentialité et sécurité).
set -euo pipefail
cd "$(dirname "$0")/.."

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
TARGETS=(aarch64-apple-darwin x86_64-apple-darwin)
export MACOSX_DEPLOYMENT_TARGET=11.0

for t in "${TARGETS[@]}"; do
  rustup target add "$t" >/dev/null
  cargo build --release --locked --target "$t"
done

rm -rf dist && mkdir -p dist/universal
for bin in OptiMole optimole-cli; do
  lipo -create -output "dist/universal/$bin" \
    "target/aarch64-apple-darwin/release/$bin" "target/x86_64-apple-darwin/release/$bin"
done

# ── icône (.icns) à partir de l'icône 1024 px de la marque
ICONSET=dist/OptiMole.iconset
mkdir -p "$ICONSET"
SRC=brand/png/app-icon-1024.png
for s in 16 32 128 256 512; do
  sips -z $s $s "$SRC" --out "$ICONSET/icon_${s}x${s}.png" >/dev/null
  d=$((s * 2))
  sips -z $d $d "$SRC" --out "$ICONSET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$ICONSET" -o dist/OptiMole.icns

# ── paquet .app
APP=dist/OptiMole.app
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp dist/universal/OptiMole "$APP/Contents/MacOS/OptiMole"
cp dist/OptiMole.icns "$APP/Contents/Resources/OptiMole.icns"
sed "s/__VERSION__/$VERSION/g" tools/macos-Info.plist > "$APP/Contents/Info.plist"
codesign --force --deep --sign - "$APP"

# ── archives (ditto garde les attributs du paquet)
ditto -c -k --keepParent "$APP" dist/OptiMole-macOS.zip
( cd dist/universal && zip -q ../optimole-cli-macOS.zip optimole-cli )
# image disque : on l'ouvre et on glisse OptiMole sur le raccourci Applications
rm -rf dist/dmg && mkdir -p dist/dmg && cp -R "$APP" dist/dmg/ && ln -s /Applications dist/dmg/Applications
hdiutil create -volname "OptiMole" -srcfolder dist/dmg -ov -format UDZO dist/OptiMole-macOS.dmg
( cd dist && shasum -a 256 OptiMole-macOS.dmg OptiMole-macOS.zip optimole-cli-macOS.zip > SHA256SUMS-macOS.txt )
echo "OptiMole $VERSION pour macOS : $(ls dist/*.zip | tr '\n' ' ')"
