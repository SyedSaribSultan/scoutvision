#!/bin/zsh
# Renders the interface in every state at three window sizes, off screen, and checks each picture for page errors,
# horizontal overflow, clipped text and elements outside the window. Uses the pretend player: no film, no app, no sound.
#
#   checks/ui-render/run.sh <picture folder>          all states of states.mjs
#   checks/ui-render/run.sh <picture folder> menu     only the states with "menu" in their name
set -e
[ -n "$1" ] || { sed -n '2,6s/^# *//p' "$0"; exit 1; }
mkdir -p "$1"
OUT=${1:A} HERE=${0:A:h} UI=${0:A:h}/../../app/ui
WORK=$(mktemp -d); trap 'rm -rf "$WORK"' EXIT

# The app's own build leaves the pretend player out. This one keeps it.
(cd "$UI" && npx vite build --mode check --outDir "$WORK/page" --emptyOutDir --logLevel warn)

# Compiled again only when it changed.
TOOL=$HERE/.build/render
if [ ! -x "$TOOL" ] || [ "$HERE/render.swift" -nt "$TOOL" ]; then
  mkdir -p "$HERE/.build"
  swiftc -O -swift-version 5 "$HERE/render.swift" -o "$TOOL"
fi

node "$HERE/cases.mjs" "$2" >"$WORK/cases.json"
# Four side by side. Every picture stands for itself, and one after the other they take two minutes.
typeset -a parts
for part in {0..3}; do
  jq -c ".cases |= [to_entries[] | select(.key % 4 == $part) | .value]" "$WORK/cases.json" >"$WORK/$part.json"
  [ "$(jq '.cases | length' "$WORK/$part.json")" -gt 0 ] || continue
  "$TOOL" "$WORK/page" "$WORK/$part.json" "$OUT" & parts+=(${!})
done
failed=0
for part in $parts; do wait $part || failed=1; done
exit $failed
