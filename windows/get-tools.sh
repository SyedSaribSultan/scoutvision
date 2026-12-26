#!/bin/zsh
# Fetches what windows/build.sh and checks/engine-mpv.sh need, into app/target/windows-tools. Nothing is installed.
# Every file is pinned by its checksum. About 330 MB.
set -e
TOOLS=${0:A:h:h}/app/target/windows-tools
mkdir -p $TOOLS/dl; cd $TOOLS

get() { # <checksum> <address>
  local file=dl/${2:t}
  [ -f $file ] || { echo "Fetching ${2:t}"; curl -fL --progress-bar -o $file.part "$2"; mv $file.part $file; }
  echo "$1  $file" | shasum -a 256 -c - >/dev/null || { echo "$file is not the expected file."; exit 1; }
}
# The compiler for Windows.
get b4351e7d29b9b0a706802a29e9006b0c617e06608d8d781d521d463c783bf46c https://github.com/mstorsjo/llvm-mingw/releases/download/20261215/llvm-mingw-20261215-ucrt-macos-universal.tar.xz
# libmpv for Windows, built without its GPL parts.
get 3d9ce512900fa2978c2f928c2fc457ffc6f65ca40ac0fc57b377847386d75771 https://github.com/zhongfly/mpv-winbuild/releases/download/2026-12-22-af4a2cd749/mpv-dev-lgpl-x86_64-20261222-git-af4a2cd749.7z
# libmpv needs this file. Most graphics drivers bring it, but not all.
get c6da9e9a9cd77302e93fa4d1c5e1bbe7587abad80108d5dbebebe0d9ee9dd82f https://sdk.lunarg.com/sdk/download/1.4.370.0/windows/vulkan-runtime-components.zip
# libmpv for the Mac, for checks/engine-mpv.sh only. Taken out of IINA and never shipped.
get 59f72c0ce3d70f929ced4e4343124705db55fb2aa1acf46d7c8dd1e5b7134b17 https://github.com/iina/iina/releases/download/v1.5.2/IINA.v1.5.2.dmg

[ -d llvm ] || { mkdir llvm.part; tar xJf dl/llvm-mingw-*.tar.xz -C llvm.part --strip-components 1; mv llvm.part llvm; }
[ -d mpv-lgpl ] || { mkdir mpv-lgpl.part; bsdtar -xf dl/mpv-dev-lgpl-*.7z -C mpv-lgpl.part; mv mpv-lgpl.part mpv-lgpl; }
[ -d vulkan ] || { mkdir vulkan.part; bsdtar -xf dl/vulkan-runtime-components.zip -C vulkan.part --strip-components 1; mv vulkan.part vulkan; }
if [ ! -d iina ]; then
  AT=$(mktemp -d); hdiutil attach -quiet -nobrowse -readonly -mountpoint $AT dl/IINA.*.dmg
  mkdir iina.part; ditto $AT/IINA.app/Contents/Frameworks iina.part/Frameworks; hdiutil detach -quiet $AT; mv iina.part iina
fi
[ -f ~/.cargo/env ] && . ~/.cargo/env
rustup target add x86_64-pc-windows-gnullvm
echo "Ready: $TOOLS"
