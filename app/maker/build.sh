#!/bin/zsh
# Builds the small ffmpeg that makes the lighter copies of a film for friends on a weak line, for the Mac, Windows and Linux.
# It reads almost everything and writes only what app/share needs. LGPL, nothing is installed.
#
#   app/maker/build.sh mac         app/target/maker/mac/ffmpeg
#   app/maker/build.sh windows     app/target/maker/windows/ffmpeg.exe     needs windows/get-tools.sh first
#   app/maker/build.sh linux       app/target/maker/linux/ffmpeg           on Linux itself, after linux/get-tools.sh --packages
set -e
APP=${0:A:h:h}; FOR=$1; OUT=$APP/target/maker/$FOR; DL=$APP/target/maker/dl
[[ "$FOR" == (mac|windows|linux) ]] || { echo "For which system? mac, windows or linux"; exit 1; }
STAMP=$(shasum -a 256 $0 | cut -c1-16)
[ "$(cat $OUT/stamp 2>/dev/null)" = $STAMP ] && exit 0
mkdir -p $OUT $DL

get() { # <checksum> <address>
  local file=$DL/${2:t} tries=0   # ffmpeg.org sometimes cuts a transfer short. Then it goes on from there.
  [ -f $file ] || { echo "Fetching ${2:t}"; until curl -fsSL -C - -o $file.part "$2"; do sleep 1; ((++tries < 20)) || exit 1; done; mv $file.part $file; }
  echo "$1  $file" | shasum -a 256 -c - >/dev/null || { echo "$file is not the expected file."; exit 1; }
}
get 1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433 https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
tar xJf $DL/ffmpeg-9.1.tar.xz -C $WORK --strip-components 1

common=(--disable-autodetect --disable-doc --disable-debug --disable-ffplay --disable-ffprobe --disable-devices --enable-indev=lavfi --enable-small
  --disable-encoders --disable-muxers --disable-filters --disable-protocols --enable-protocol=file,pipe,tcp
  --enable-encoder=aac,subrip,ass,movtext,wrapped_avframe,pcm_s16le --enable-muxer=mp4,srt,ass,null
  --enable-filter=scale,split,format,hwdownload,aresample,aformat,anull,null,testsrc2,sine)
if [ $FOR = mac ]; then
  own=(--enable-videotoolbox --enable-encoder=hevc_videotoolbox,h264_videotoolbox --enable-filter=scale_vt
    --extra-cflags=-mmacosx-version-min=14.4 --extra-ldflags=-mmacosx-version-min=14.4)
  PROGRAM=ffmpeg
elif [ $FOR = linux ]; then
  # Intel and AMD chips are reached through libva, NVIDIA's through its own driver.
  get eab9d02d461035a4baded23d4f2e2834e5b17934820b79cea45baaf0c85383eb https://github.com/FFmpeg/nv-codec-headers/releases/download/n13.0.19.1/nv-codec-headers-13.0.19.1.tar.gz
  mkdir -p $WORK/nv; tar xzf $DL/nv-codec-headers-*.tar.gz -C $WORK/nv --strip-components 1
  make -s -C $WORK/nv PREFIX=$WORK/own install; export PKG_CONFIG_PATH=$WORK/own/lib/pkgconfig
  own=(--enable-vaapi --enable-libdrm --enable-ffnvcodec --enable-nvenc --enable-nvdec --enable-cuvid
    --enable-encoder=hevc_vaapi,h264_vaapi,hevc_nvenc,h264_nvenc --enable-filter=scale_vaapi,hwupload)
  PROGRAM=ffmpeg
else
  TOOLS=$APP/target/windows-tools; export PATH=$TOOLS/llvm/bin:$PATH
  [ -x $TOOLS/llvm/bin/x86_64-w64-mingw32-clang ] || { echo "Run windows/get-tools.sh first."; exit 1; }
  # Only descriptions of what the graphics drivers bring.
  get eab9d02d461035a4baded23d4f2e2834e5b17934820b79cea45baaf0c85383eb https://github.com/FFmpeg/nv-codec-headers/releases/download/n13.0.19.1/nv-codec-headers-13.0.19.1.tar.gz
  get 0f521ad98041f8001147cded4a660127f18b1c27a801a5cd691bda1fa48381be https://github.com/GPUOpen-LibrariesAndSDKs/AMF/releases/download/v1.5.3/AMF-headers-v1.5.3.tar.gz
  # The assembler. Without it scaling a 4K picture on the processor is several times slower.
  get 87336eba53b4acfe917424ab5d500d2b0054d9f5148d35c2273ccf2cfb712f0d https://www.nasm.us/pub/nasm/releasebuilds/3.02/nasm-3.02.tar.xz
  mkdir -p $WORK/nv $WORK/nasm $WORK/own/include
  tar xJf $DL/nasm-*.tar.xz -C $WORK/nasm --strip-components 1
  (cd $WORK/nasm && ./configure >/dev/null 2>&1 && make -s -j8 nasm >/dev/null 2>&1)
  export PATH=$WORK/nasm:$PATH
  tar xzf $DL/nv-codec-headers-*.tar.gz -C $WORK/nv --strip-components 1
  make -s -C $WORK/nv PREFIX=$WORK/own install
  # configure asks pkg-config for them. This Mac has none, and this is all it would say.
  print -r -- '#!/bin/sh
case "$*" in *--version*) echo 1.0; exit 0;; *--exists*ffnvcodec*|*--cflags*ffnvcodec*|*--libs*ffnvcodec*) exit 0;; esac; exit 1' >$WORK/pkg-config; chmod +x $WORK/pkg-config
  tar xzf $DL/AMF-headers-*.tar.gz -C $WORK/own/include --strip-components 1
  own=(--enable-cross-compile --arch=x86_64 --target-os=mingw32 --cross-prefix=x86_64-w64-mingw32- --cc=x86_64-w64-mingw32-clang --cxx=x86_64-w64-mingw32-clang++
    --pkg-config=$WORK/pkg-config --extra-cflags="-I$WORK/own/include" --extra-ldflags=-static
    --enable-d3d11va --enable-dxva2 --enable-mediafoundation --enable-ffnvcodec --enable-nvenc --enable-amf
    --enable-encoder=hevc_nvenc,h264_nvenc,hevc_amf,h264_amf,hevc_mf,h264_mf)
  PROGRAM=ffmpeg.exe
fi
cd $WORK
./configure $common $own >$OUT/build.log 2>&1 || { tail -5 $OUT/build.log; cat ffbuild/config.log | tail -20; exit 1; }
make -j$(getconf _NPROCESSORS_ONLN) $PROGRAM >>$OUT/build.log 2>&1 || { grep -m5 -B2 -A5 error: $OUT/build.log; exit 1; }
cp $PROGRAM $OUT/; cp COPYING.LGPLv2.1 $OUT/ffmpeg-licence.txt
echo $STAMP >$OUT/stamp
ls -la $OUT/$PROGRAM
