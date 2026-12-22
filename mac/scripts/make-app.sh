#!/usr/bin/env bash
# Assemble build/Bergamote.app à partir du build SwiftPM : sandbox active, aucun droit réseau, sauf
# pour le composant séparé qui vérifie les mises à jour.
#
#   scripts/make-app.sh                      # signature ad hoc (usage local)
#   SIGN_IDENTITY="Developer ID Application: …" scripts/make-app.sh   # pour notariser ensuite
#   ARCHS="arm64 x86_64" scripts/make-app.sh   # binaire universel
set -euo pipefail
cd "$(dirname "$0")/.."

# Le cœur Rust partagé : recompilé s'il manque ou si ses sources ont changé.
FRAMEWORK="Frameworks/BergamoteCoreFFI.xcframework"
if [[ ! -d "$FRAMEWORK" || -n "$(find ../core/src ../core/include ../core/Cargo.toml -newer "$FRAMEWORK" -print -quit)" ]]; then
  scripts/build-core.sh
fi

CONFIG="${CONFIG:-release}"
# ARCHS="arm64 x86_64" : binaire universel. Chaque architecture est compilée séparément puis
# assemblée par lipo (la compilation multi-architecture de SwiftPM ne lie pas toujours le cœur).
ARCHS="${ARCHS:-$(uname -m)}"
BINARIES=()
SERVICES=()
# Chaque binaire est mis de côté aussitôt compilé : selon la version de Swift, les architectures
# partagent le même dossier de sortie et la suivante écraserait la précédente.
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
for ARCH in $ARCHS; do
  swift build -c "$CONFIG" --product Bergamote --arch "$ARCH"
  swift build -c "$CONFIG" --product BergamoteUpdateService --arch "$ARCH"
  FOLDER="$(swift build -c "$CONFIG" --show-bin-path --arch "$ARCH")"
  mkdir "$STAGE/$ARCH"
  cp "$FOLDER/Bergamote" "$FOLDER/BergamoteUpdateService" "$STAGE/$ARCH/"
  BINARIES+=("$STAGE/$ARCH/Bergamote")
  SERVICES+=("$STAGE/$ARCH/BergamoteUpdateService")
done

APP="build/Bergamote.app"
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
lipo -create "${BINARIES[@]}" -output "$APP/Contents/MacOS/Bergamote"
cp Packaging/Info.plist "$APP/Contents/"
cp Packaging/AppIcon.icns "$APP/Contents/Resources/"   # généré par brand/make-icons.swift

# Le composant réseau (vérification des mises à jour), avec sa propre sandbox. Son identifiant
# prolonge celui de l'app : c'est ainsi qu'elle le retrouve.
plist() { /usr/libexec/PlistBuddy -c "$1" "$2"; }
IDENTIFIER="$(plist "Print :CFBundleIdentifier" Packaging/Info.plist).UpdateCheck"
SERVICE="$APP/Contents/XPCServices/$IDENTIFIER.xpc"
mkdir -p "$SERVICE/Contents/MacOS"
lipo -create "${SERVICES[@]}" -output "$SERVICE/Contents/MacOS/BergamoteUpdateService"
cp Packaging/UpdateService-Info.plist "$SERVICE/Contents/Info.plist"
plist "Set :CFBundleIdentifier $IDENTIFIER" "$SERVICE/Contents/Info.plist"
for KEY in CFBundleShortVersionString CFBundleVersion; do
  plist "Set :$KEY $(plist "Print :$KEY" Packaging/Info.plist)" "$SERVICE/Contents/Info.plist"
done

# De l'intérieur vers l'extérieur : la signature de l'app couvre celle du composant.
codesign --force --sign "${SIGN_IDENTITY:--}" --options runtime \
  --entitlements Packaging/UpdateService.entitlements "$SERVICE"
codesign --force --sign "${SIGN_IDENTITY:--}" --options runtime \
  --entitlements Packaging/Bergamote.entitlements "$APP"
echo "OK : $APP"
