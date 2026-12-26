#!/bin/zsh
# Checks app/engine-mpv, the engine of the Windows version, on a Mac: real films, silent and without a picture.
# Films run side by side, three at a time, a minute each. What it cannot check is the picture itself. That needs a Windows computer.
#
#   checks/engine-mpv.sh FILM.mkv ...
#   KEEP=1 checks/engine-mpv.sh ...     keeps the temporary folder, with the pictures made
#
# libmpv comes from windows/get-tools.sh, or from SV_MPV.
set -e
HERE=${0:A:h}; ROOT=${HERE:h}
[ $# -gt 0 ] || { echo "Which film? checks/engine-mpv.sh FILM.mkv"; exit 1; }
T=${$(mktemp -d):A}
trap '[ -n "$KEEP" ] && echo "Kept: $T" || rm -rf $T' EXIT
export SV_MPV=${SV_MPV:-$ROOT/app/target/windows-tools/iina/Frameworks/libmpv.2.dylib} SV_MUTE=1
[ -f "$SV_MPV" ] || { echo "libmpv is not at $SV_MPV"; exit 1; }
cd $ROOT/app
[ -f ~/.cargo/env ] && . ~/.cargo/env
cargo test -q -p scoutvision-engine-mpv --lib
CHECK=$(cargo test -p scoutvision-engine-mpv --test play --no-run --message-format=json 2>/dev/null | jq -r 'select(.target.name? == "play") | .executable // empty' | tail -1)
export DYLD_LIBRARY_PATH=${SV_MPV:h}
failed=0
while [ $# -gt 0 ]; do
  jobs=()
  for film in "${@[1,3]}"; do
    n=$((n + 1)); mkdir $T/$n
    if [ $n = 1 ]; then ODD=1 $CHECK $T/$n "$film" >$T/$n.txt 2>&1 & else $CHECK $T/$n "$film" >$T/$n.txt 2>&1 & fi
    jobs+=($!)
  done
  for job in $jobs; do wait $job || failed=1; done
  shift $(($# < 3 ? $# : 3))
done
cat $T/*.txt
exit $failed
