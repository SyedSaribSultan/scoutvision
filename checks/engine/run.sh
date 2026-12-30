#!/bin/zsh
# Checks app/engine-apple by playing real films, silent and off the screen, through the C functions only.
# Three films at a time, about two minutes for each three. Needs mediainfo, and app/ui installed for the contract check.
#
#   checks/engine/run.sh               the films named in checks/engine/films.local, then heights and the odd cases
#   checks/engine/run.sh FILM.mkv ...  other films
#   KEEP=1 checks/engine/run.sh        keeps the temporary folder: every event, the engine's log, the pictures
set -e
HERE=${0:A:h}; ROOT=${HERE:h:h}
T=${$(mktemp -d):A}
trap '[ -n "$KEEP" ] && echo "Kept: $T" || rm -rf $T' EXIT

films=("$@")
if [ $# -eq 0 ]; then
  # Between them: TrueHD Atmos, DTS-HD MA, Dolby Digital Plus Atmos, AAC, PGS, VobSub, SRT, and
  # Dolby Vision 7 and 8, HDR10 and SDR.
  # films.local holds one file name pattern a line, without ".mkv". It is not committed: each computer has its own films.
  # Looked for in every folder of Downloads, because films get moved. Heights uses the first, the odd cases the last.
  [ -f $HERE/films.local ] || { echo "Name the films: checks/engine/run.sh FILM.mkv ..., or list them in checks/engine/films.local"; exit 1; }
  for name in ${(f)"$(<$HERE/films.local)"}; do
    found=(~/Downloads/**/$~name.mkv(N))
    [ -n "$found" ] && films+=("$found[1]") || { echo "FAILED  no film named $name in ~/Downloads"; exit 1; }
  done
fi

(cd $ROOT/app/engine-apple && swift build -c release >$T/build.log 2>&1) || { tail -30 $T/build.log; exit 1; }
swiftc -O -swift-version 6 $HERE/main.swift -o $T/engine-check

export SV_MUTE=1 SV_LOG=1 SV_BRIDGE=$ROOT/app/engine-apple/.build/release/libPlayerBridge.dylib
failed=0
# round <number> <what to do> <film>: writes its findings to a file, so that films side by side do not mix.
round() {
  { print "\n$2, ${3:t}"; $T/engine-check $T/$1 "$3" $2 2>$T/$1.log || echo "FAILED  round $1 ended with $?"; } >$T/$1.txt
}
rounds=()
for film in $films; do rounds+=(play "$film"); done
[ $# -eq 0 ] && rounds+=(heights "$films[1]")
rounds+=(odd "$films[-1]")
typeset -A running
for ((n = 1; n <= $#rounds / 2; n++)); do
  while (( $#running >= 3 )); do
    sleep 0.2
    for p in ${(k)running}; do kill -0 $p 2>/dev/null || unset "running[$p]"; done
  done
  round $n "${rounds[2 * n - 1]}" "${rounds[2 * n]}" &
  running[${!}]=1
done
wait
cat $T/<->.txt
grep -q '^FAILED' $T/<->.txt && failed=1

print "\nContract"
{
  print "import type { PlayerEvent, Probe, Snapshot } from '$ROOT/app/ui/src/contract.ts'"
  print "const fits = <T,>(_: T) => {}"
  for kind in PlayerEvent Probe Snapshot; do
    cat $T/*.$kind.json 2>/dev/null | sed "s/^/fits<$kind>(/; s/,\$/)/" || true
  done
} >$T/messages.ts
if (cd $ROOT/app/ui && node_modules/.bin/tsc --strict --noEmit --skipLibCheck --allowImportingTsExtensions \
    --target ES2024 --module ESNext --moduleResolution bundler --ignoreConfig $T/messages.ts); then
  echo "ok      every message fits contract.ts"
else
  echo "FAILED  messages do not fit contract.ts"; failed=1
fi
exit $failed
