#!/usr/bin/env bash
# Builds ScoutVision for Linux, on Linux: a .deb for Ubuntu, Mint and Debian, and an .rpm for Fedora.
# Both are for the kind of processor this runs on. Needs Rust and Node 22 or newer.
#
#   linux/get-tools.sh --packages     once: Ubuntu's own compilers and headers
#   linux/build.sh                    linux/package/ScoutVision-<version>-linux-x64.deb and .rpm (arm64 on an ARM computer)
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TOOLS=$ROOT/app/target/linux-tools OUT=$ROOT/linux/package
[ -f ~/.cargo/env ] && . ~/.cargo/env
case $(uname -m) in x86_64) CHIP=x64 ;; aarch64) CHIP=arm64 ;; *) echo "Not for this processor: $(uname -m)"; exit 1 ;; esac

"$ROOT/linux/get-tools.sh"
"$ROOT/app/maker/build.sh" linux
(cd "$ROOT/app/ui" && npm install --no-audit --no-fund --silent && npm run build --silent)

# What the packages say about the works of others. Tauri takes the folder from there.
SAYS=$TOOLS/licences
rm -rf "$SAYS"; mkdir -p "$SAYS"
cp "$ROOT"/linux/licences/* "$ROOT/LICENSE" "$SAYS/"
cp "$ROOT/app/target/maker/linux/ffmpeg-licence.txt" "$SAYS/LGPL-2.1.txt"
(cd "$ROOT/app" && cargo tree -p scoutvision -e normal --prefix none --format '{p}  {l}') | grep -v "$ROOT" | sed 's/ (\*)$//' | sort -u >"$SAYS/rust-crates.txt"

rm -rf "$ROOT/app/target/release/bundle"
# The packages keep who may change a file, and that is only the system.
chmod -R go-w "$SAYS" "$TOOLS/mpv/libmpv.so.2" "$ROOT/app/target/maker/linux/ffmpeg" "$ROOT/linux/scoutvision.desktop"
# It also builds the app itself, with the interface packed into it.
(cd "$ROOT/app/shell" && npx --yes @tauri-apps/cli@2.13.1 build)

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/app/shell/Cargo.toml" | head -1)
rm -rf "$OUT"; mkdir -p "$OUT"
for kind in deb rpm; do
  mv "$ROOT"/app/target/release/bundle/$kind/*.$kind "$OUT/ScoutVision-$VERSION-linux-$CHIP.$kind"
done
rm -rf "$ROOT/app/target/release/bundle"

# Everything in the package has to find its libraries on a plain system, and nothing may stand where commands are, except the app.
T=$(mktemp -d); trap 'rm -rf "$T"' EXIT
dpkg-deb -x "$OUT/ScoutVision-$VERSION-linux-$CHIP.deb" "$T"
[ "$(ls "$T/usr/bin")" = scoutvision ] || { echo "Too much in /usr/bin: $(ls "$T/usr/bin")"; exit 1; }
for file in "$T/usr/bin/scoutvision" $(find "$T/usr/lib/scoutvision" -type f); do
  [ -x "$file" ] || [[ $file == *.so* ]] || { echo "${file##*/} cannot be started."; exit 1; }
  ! ldd "$file" | grep "not found" || { echo "${file##*/} misses a library."; exit 1; }
done
ls -la "$OUT"
