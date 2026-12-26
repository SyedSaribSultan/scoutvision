#!/usr/bin/env bash
# Builds what linux/build.sh needs, into app/target/linux-tools: the player library libmpv, without its GPL parts.
# Runs on Ubuntu 22.04, because what is built there also runs on everything newer. Every source is pinned by its checksum.
#
#   linux/get-tools.sh --packages     once: Ubuntu's own compilers and headers, by apt
#   linux/get-tools.sh                libmpv, a few minutes
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
TOOLS=$ROOT/app/target/linux-tools

if [ "${1:-}" = --packages ]; then
  sudo apt-get update -q
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -yq --no-install-recommends \
    build-essential cmake curl file nasm ninja-build pkg-config python3 python3-jinja2 rsync xz-utils hwdata zsh \
    libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev libssl-dev librsvg2-dev \
    libva-dev libdrm-dev libegl-dev libgl-dev libasound2-dev libpulse-dev \
    libfontconfig-dev libfreetype-dev libharfbuzz-dev libfribidi-dev zlib1g-dev rpm
  exit
fi

mkdir -p "$TOOLS/dl" "$TOOLS/mpv"
STAMP=$(sha256sum "$0" | cut -c1-16)
[ "$(cat "$TOOLS/mpv/stamp" 2>/dev/null)" = "$STAMP" ] && { echo "Ready: $TOOLS/mpv/libmpv.so.2"; exit; }

WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT
OWN=$WORK/own
get() { # <checksum> <folder it is unpacked into> <address>
  local file=$TOOLS/dl/${2//\//-}-${3##*/}
  [ -f "$file" ] || { echo "Fetching $2"; curl -fsSL --retry 8 --retry-all-errors --speed-limit 1000 --speed-time 20 -o "$file.part" "$3"; mv "$file.part" "$file"; }
  echo "$1  $file" | sha256sum -c --quiet || { echo "$file is not the expected file."; exit 1; }
  mkdir -p "$WORK/$2"; tar xf "$file" -C "$WORK/$2" --strip-components 1
}
# mpv wants a newer build tool and newer screen libraries than Ubuntu 22.04 has.
get 5d9174368bcbd90902a8283311ac28f8d8a4aca7e0a01a8da4d547917add3cf2 meson https://github.com/mesonbuild/meson/releases/download/1.13.1/meson-1.13.1.tar.gz
get ac5e74d157830eb8bee44c6a6bf3ad49774ef0dd2a72bdad74a8f20308b52a95 drm https://dri.freedesktop.org/libdrm/libdrm-2.4.134.tar.xz
get 5a2f002a16f42dd3540c8846f80a90b8f4bdcd067a94b9d2087bc2feae974176 display-info https://gitlab.freedesktop.org/emersion/libdisplay-info/-/releases/0.2.0/downloads/libdisplay-info-0.2.0.tar.xz
get eab9d02d461035a4baded23d4f2e2834e5b17934820b79cea45baaf0c85383eb nvidia https://github.com/FFmpeg/nv-codec-headers/releases/download/n13.0.19.1/nv-codec-headers-13.0.19.1.tar.gz
get bf6e056c1260cd0de03bacc41a49c738809750c7c3544ec2629070dc512562b7 dav1d https://downloads.videolan.org/pub/videolan/dav1d/1.6.0/dav1d-1.6.0.tar.xz
get e97a60cfc00a1c147a674b097bb1422abd9fa78a2d9ce3f3fdcc2e78a34ac5f0 uchardet https://www.freedesktop.org/software/uchardet/releases/uchardet-0.0.8.tar.xz
get 2dca25c0e0c837ddf00b52011b3f82cac1e4ddd3ad018227806b0c2288864acc ass https://github.com/libass/libass/releases/download/0.17.5/libass-0.17.5.tar.xz
get f9e62d3774a9c4cfd198ec3abaa88294aaade2e31c04d5ab02bcf4abc98b1df5 placebo https://github.com/haasn/libplacebo/archive/refs/tags/v7.387.0.tar.gz
get 33dbeae44d8315ece57e14eba4b1b4a02ac5406d1c4f49cd20048c91522a6b9a placebo/3rdparty/glad https://github.com/Dav1dde/glad/archive/73db193f853e2ee079bf3ca8a64aa2eaf6459043.tar.gz
get 2b132274539286e41f37857cac22aa8441d21bd86d55de825a3342b149f66801 placebo/3rdparty/fast_float https://github.com/fastfloat/fast_float/archive/97b54ca9e75f5303507699d27c6b4f4efe4641a1.tar.gz
# Names only: Vulkan itself stays switched off.
get 75967a8288ff16044a86d1af462b96d2e75c435937efb75f2bb4102ab0382f29 placebo/3rdparty/Vulkan-Headers https://github.com/KhronosGroup/Vulkan-Headers/archive/74d8a6cb930c68ef617b202c3ff3c59d919e086b.tar.gz
get 1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433 ffmpeg https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz
get bcfebbfa2b65a6d88dc97ea18117831072373e38b5785a2afb874ed4df5070dd mpv https://github.com/mpv-player/mpv/archive/refs/tags/v0.42.0.tar.gz

# Everything below goes into the one library, so its own needs have to be named too. That is what --static asks for.
mkdir -p "$WORK/bin"; printf '#!/bin/sh\nexec /usr/bin/pkg-config --static "$@"\n' >"$WORK/bin/pkg-config"; chmod +x "$WORK/bin/pkg-config"
export PATH=$WORK/bin:$PATH PKG_CONFIG=$WORK/bin/pkg-config PKG_CONFIG_PATH=$OWN/lib/pkgconfig:$OWN/share/pkgconfig
export CFLAGS="-O2 -fPIC -fvisibility=hidden" CXXFLAGS="-O2 -fPIC -fvisibility=hidden"
say() { "$@" >>"$WORK/log" 2>&1 || { tail -40 "$WORK/log"; exit 1; }; }
meson() { # <folder> <options>
  local at=$WORK/$1; shift
  say python3 "$WORK/meson/meson.py" setup "$at/out" "$at" --prefix "$OWN" --libdir lib --buildtype release --wrap-mode nofallback "$@"
  say ninja -C "$at/out" install
}
echo "Building the parts"
meson drm -Ddefault_library=static -Dauto_features=disabled -Dtests=false
meson display-info -Ddefault_library=static
say make -C "$WORK/nvidia" PREFIX="$OWN" install
meson dav1d -Ddefault_library=static -Denable_tools=false -Denable_tests=false
say cmake -S "$WORK/uchardet" -B "$WORK/uchardet/out" -DCMAKE_INSTALL_PREFIX="$OWN" -DCMAKE_INSTALL_LIBDIR=lib -DCMAKE_BUILD_TYPE=Release \
  -DCMAKE_POLICY_VERSION_MINIMUM=3.5 -DBUILD_SHARED_LIBS=OFF -DBUILD_STATIC=ON -DBUILD_BINARY=OFF
say cmake --build "$WORK/uchardet/out" --target install -j"$(nproc)"
meson placebo -Ddefault_library=static -Dauto_features=disabled -Dopengl=enabled -Ddovi=enabled -Ddemos=false
(cd "$WORK/ass" && say ./configure --prefix="$OWN" --disable-shared --enable-static --with-pic && say make -j"$(nproc)" install)
echo "Building ffmpeg"
# It reads everything. Of writing only what mpv needs to hand sound over to a receiver.
(cd "$WORK/ffmpeg" && say ./configure --prefix="$OWN" --enable-pic --enable-static --disable-shared --disable-autodetect --disable-programs --disable-doc --disable-debug \
  --disable-devices --disable-encoders --enable-encoder=ac3 --pkg-config="$PKG_CONFIG" --pkg-config-flags=--static \
  --enable-zlib --enable-iconv --enable-libdav1d --enable-libdrm --enable-vaapi --enable-ffnvcodec --enable-nvdec --enable-cuvid \
  && say make -j"$(nproc)" install)
echo "Building mpv"
# Its X11 parts are GPL and stay out. The app gives it a place to draw, and it needs no window of its own.
LDFLAGS=-Wl,--exclude-libs,ALL meson mpv -Dauto_features=disabled -Dgpl=false -Dlibmpv=true -Dcplayer=false -Dbuild-date=false -Dlua=disabled \
  -Dgl=enabled -Dplain-gl=enabled -Degl=enabled -Ddrm=enabled -Dvaapi=enabled -Dvaapi-drm=enabled -Dcuda-hwaccel=enabled -Dcuda-interop=enabled \
  -Dalsa=enabled -Dpulse=enabled -Diconv=enabled -Dzlib=enabled -Duchardet=enabled -Dvector=enabled
LIBRARY=$TOOLS/mpv/libmpv.so.2
cp -L "$OWN/lib/libmpv.so.2" "$LIBRARY.part"; strip --strip-unneeded "$LIBRARY.part"

# What it needs from the system must be what the packages ask for: linux/build.sh lists the same.
needs=$(readelf -d "$LIBRARY.part" | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p')
for name in $needs; do
  case $name in
    libc.so.6|libm.so.6|ld-linux*|libstdc++.so.6|libgcc_s.so.1|libz.so.1) ;;
    libva.so.2|libva-drm.so.2|libEGL.so.1|libasound.so.2|libpulse.so.0|libfontconfig.so.1|libfreetype.so.6|libharfbuzz.so.0|libfribidi.so.0) ;;
    *) echo "libmpv needs $name, which no package asks for."; exit 1 ;;
  esac
done
others=$(nm -D --defined-only "$LIBRARY.part" | awk '{print $3}' | grep -v '^mpv_' || true)
[ -z "$others" ] || { echo "libmpv shows more than its own functions: $(echo "$others" | head -5)"; exit 1; }
nm -D --defined-only "$LIBRARY.part" | grep -q ' mpv_render_context_create$' || { echo "libmpv cannot draw for the app."; exit 1; }
if grep -qE '^#define (HAVE_GPL|CONFIG_GPL|CONFIG_NONFREE) 1' "$WORK/mpv/out/config.h" "$WORK/ffmpeg/config.h"; then echo "A part of libmpv is GPL."; exit 1; fi
mv "$LIBRARY.part" "$LIBRARY"
echo "$STAMP" >"$TOOLS/mpv/stamp"
echo "Ready: $LIBRARY"; echo "It needs:" $needs
