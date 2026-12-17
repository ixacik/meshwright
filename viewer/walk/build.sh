#!/bin/sh
# Build the local, checkout-linked macOS walkthrough for the Setup scene.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
app="$root/out/Setup/Meshwright Walk.app"
exe="$app/Contents/MacOS/MeshwrightWalk"
case "${1:-}" in
    ""|--build-only|--probe) ;;
    *) echo "Usage: ./mw walk [--build-only | --probe OUTPUT [WIDTH] [REVISIONS]]" >&2; exit 2 ;;
esac
[ "$(uname -s)" = Darwin ] || { echo "Meshwright Walk requires macOS and Metal." >&2; exit 1; }
command -v node >/dev/null
mkdir -p "$root/out/Setup"
stage=$(mktemp -d "$root/target/walk.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
bundle="$stage/Meshwright Walk.app"
mkdir -p "$bundle/Contents/MacOS"
xcrun swiftc -O -swift-version 5 -target "$(uname -m)-apple-macosx14.0" "$root"/viewer/walk/*.swift -o "$bundle/Contents/MacOS/MeshwrightWalk"
plist="$bundle/Contents/Info.plist"
plutil -create xml1 "$plist"
put() { plutil -insert "$1" -string "$2" "$plist"; }
put CFBundleExecutable MeshwrightWalk
put CFBundleIdentifier local.meshwright.walk
put CFBundleName 'Meshwright Walk'
put CFBundlePackageType APPL
put CFBundleShortVersionString 1.0
put CFBundleVersion 1
put LSMinimumSystemVersion 14.0
put NSPrincipalClass NSApplication
put MWRoot "$root"
put MWSource "$root/examples/LivingRoom.mesh"
put MWNode "$(command -v node)"
plutil -insert NSHighResolutionCapable -bool YES "$plist"
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
if [ -d "$app" ]; then mv "$app" "$stage/previous.app"; fi
mv "$bundle" "$app"
echo "$app"
case "${1:-}" in
    --build-only) ;;
    --probe) "$exe" "$@" ;;
    *) open "$app" ;;
esac
