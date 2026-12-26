#!/bin/zsh
# Builds ScoutVision and installs it as /Applications/ScoutVision.app.
# The app carries its engine and its interface inside, so it does not need this folder to run.
#
#   ./install.sh                  install in /Applications
#   ./install.sh --to <folder>    install somewhere else
#   ./install.sh --stub-engine    pack the pretend engine and an empty page instead, for checks/shell.sh
set -e
cd "${0:A:h}"
[ -f ~/.cargo/env ] && . ~/.cargo/env

TO=/Applications STUB=
while [ $# -gt 0 ]; do
  case $1 in
    --to) [ -n "$2" ] || { echo "--to needs a folder."; exit 1; }; mkdir -p "$2"; TO="${2:A}"; shift 2 ;;
    --stub-engine) STUB=1; shift ;;
    *) echo "Not an option: $1"; exit 1 ;;
  esac
done
if [ -n "$STUB" ] && [ "$TO" = /Applications ]; then echo "--stub-engine is for checks. Add --to <folder>."; exit 1; fi
DEST="$TO/ScoutVision.app"
if pgrep -f "$DEST/Contents/MacOS/" >/dev/null; then echo "Close ScoutVision first, then run this again."; exit 1; fi

ENGINE=app/engine-apple/.build/release
if [ -n "$STUB" ]; then
  export TAURI_CONFIG='{"build":{"frontendDist":"stub-ui"}}'
  FEATURES=custom-protocol,stub-engine
else
  (cd app/ui && npm install --no-audit --no-fund && npm run build)
  (cd app/engine-apple && swift build -c release)
  app/maker/build.sh mac
  FEATURES=custom-protocol
fi
(cd app && cargo build --release -p scoutvision --features $FEATURES)

WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
APP="$WORK/ScoutVision.app"; C="$APP/Contents"; BIN="$C/MacOS/scoutvision"
mkdir -p "$C/MacOS" "$C/Frameworks" "$C/Resources"
cp app/shell/packaging/Info.plist "$C/Info.plist"
cp app/target/release/scoutvision "$BIN"
if [ -z "$STUB" ]; then
  cp -L $ENGINE/libPlayerBridge.dylib "$C/Frameworks/"
  for f in $ENGINE/*.framework; do ditto "$f" "$C/Frameworks/${f:t}"; done
  ditto $ENGINE/AetherEngine_AetherEngine.bundle "$C/Resources/AetherEngine_AetherEngine.bundle"
  cp app/target/maker/mac/ffmpeg "$C/MacOS/"
  cp app/target/maker/mac/ffmpeg-licence.txt "$C/Resources/"
  codesign --force --sign - "$C/MacOS/ffmpeg"
fi

# Icon, in every size macOS asks for.
SET="$WORK/icon.iconset"; mkdir "$SET"
sips -s format png app/shell/packaging/icon.svg --out "$WORK/icon.png" >/dev/null
for s in 16 32 128 256 512; do
  sips -z $s $s "$WORK/icon.png" --out "$SET/icon_${s}x${s}.png" >/dev/null
  sips -z $((s * 2)) $((s * 2)) "$WORK/icon.png" --out "$SET/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$SET" -o "$C/Resources/icon.icns"

# Look for the engine inside the app, never in the build folder.
otool -l "$BIN" | awk '/LC_RPATH/{f=1} f&&/ path /{print $2; f=0}' | while read -r p; do install_name_tool -delete_rpath "$p" "$BIN" 2>/dev/null; done
install_name_tool -add_rpath @executable_path/../Frameworks "$BIN" 2>/dev/null

# Signed for this computer only. The engine's files arrive read-only, and signing rewrites them.
chmod -R u+w "$APP"
for f in "$C"/Frameworks/*(N); do codesign --force --sign - "$f"; done
codesign --force --sign - "$APP"
codesign --verify --deep --strict "$APP"

rm -rf "$DEST"
ditto "$APP" "$DEST"
echo "Installed: $DEST"
