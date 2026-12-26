#!/bin/zsh
# Builds ScoutVision for Windows (64-bit) on a Mac, as a folder that runs from anywhere, and as a zip of it.
#
#   windows/get-tools.sh          once: the compiler for Windows and libmpv, about 330 MB
#   windows/build.sh              builds windows/package/ScoutVision and windows/package/ScoutVision-<version>-windows.zip
set -e
HERE=${0:A:h}; ROOT=${HERE:h}
TOOLS=$ROOT/app/target/windows-tools
TARGET=x86_64-pc-windows-gnullvm
[ -f ~/.cargo/env ] && . ~/.cargo/env
[ -x $TOOLS/llvm/bin/x86_64-w64-mingw32-clang ] && [ -f $TOOLS/mpv-lgpl/libmpv-2.dll ] || { echo "Run windows/get-tools.sh first."; exit 1; }

export PATH=$TOOLS/llvm/bin:$PATH
export CC_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-clang AR_x86_64_pc_windows_gnullvm=llvm-ar
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUSTFLAGS="-C target-feature=+crt-static"

$ROOT/app/maker/build.sh windows
(cd $ROOT/app/ui && npm install --no-audit --no-fund --silent && npm run build --silent)
(cd $ROOT/app && cargo build --release --target $TARGET -p scoutvision --features custom-protocol)

OUT=$HERE/package/ScoutVision
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' $ROOT/app/shell/Cargo.toml | head -1)
rm -rf $OUT; mkdir -p $OUT/licences
cp $ROOT/app/target/$TARGET/release/scoutvision.exe $OUT/ScoutVision.exe
cp $TOOLS/mpv-lgpl/libmpv-2.dll $TOOLS/vulkan/x64/vulkan-1.dll $OUT/
cp $ROOT/app/target/$TARGET/release/WebView2Loader.dll $OUT/
cp $ROOT/app/target/maker/windows/ffmpeg.exe $OUT/
cp $HERE/licences/* $OUT/licences/
cp $ROOT/app/target/maker/windows/ffmpeg-licence.txt $OUT/licences/
cp $HERE/READ-ME-FIRST.txt $OUT/
(cd $ROOT/app && cargo tree --target $TARGET -p scoutvision -e normal --prefix none --format '{p}  {l}') | grep -v "$ROOT" | sed 's/ (\*)$//' | sort -u >$OUT/licences/rust-crates.txt

# Everything the program needs must be Windows' own or lie in the folder.
own=(${(L)$(ls $OUT)})
for file in $OUT/*.exe $OUT/*.dll; do
  llvm-readobj --coff-imports $file | sed -n 's/^ *Name: \(.*\.[dD][lL][lL]\)$/\1/p' | sort -u | while read -r name; do
    case ${(L)name} in
      libunwind.dll|libc++.dll|libwinpthread*|libgcc*|libstdc++*|vcruntime*|msvcp*|webview2loader.dll|vulkan-1.dll)
        [[ ${own[(Ie)${(L)name}]} -gt 0 ]] || { echo "${file:t} needs $name, and it is not in the folder."; exit 1; } ;;
    esac
  done
done

cd $HERE/package && rm -f ScoutVision-*-windows.zip(N) && zip -qr ScoutVision-$VERSION-windows.zip ScoutVision
ls -la $OUT; ls -la $HERE/package/*.zip
