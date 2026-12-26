#!/bin/zsh
# Two copies of the real app on this Mac, a host and a friend, with a real film: inviting, letting in, watching
# while it arrives, staying in step, pausing, chat, and the film in the friend's library at the end.
# They find each other through iroh's public service, as two homes would. Muted, and behind the other windows.
#
#   checks/together.sh FILM              KEEP=1 keeps the temporary folder, with both logs
#   WEAK=150000 checks/together.sh FILM  the host sends at most this many bytes a second, far less than the film needs
set -e
cd "${0:A:h}/.."
[ -f "$1" ] || { echo "Which film? checks/together.sh FILM"; exit 1; }
FILM=${1:A}; NAME=${FILM:t}
T=${$(mktemp -d):A}; APP=$T/ScoutVision.app
typeset -A PIDS MARKS
cleanup() {
  for p in $PIDS; do kill $p 2>/dev/null || true; done; sleep 1
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -u $APP 2>/dev/null || true
  [ -n "$KEEP" ] && echo "Kept: $T" || rm -rf $T
}
trap cleanup EXIT
./install.sh --to $T >$T/build.log 2>&1 || { tail -30 $T/build.log; exit 1; }

for who in host friend; do mkdir -p "$T/$who/films"; mkfifo $T/$who/in; : >$T/$who/log; done
# A copy that shares its blocks with the original, so it costs no room and the original is not touched.
cp -c "$FILM" "$T/host/films/$NAME"
exec 3<>$T/host/in 4<>$T/friend/in

start() { # host|friend
  # exec, so that the process id below is the app's own.
  SV_UPLOAD=$WEAK SV_LOG=1 SV_BACKGROUND=1 SV_MUTE=1 SV_DATA=$T/$1/data SV_LIBRARY=$T/$1/films exec $APP/Contents/MacOS/scoutvision <$T/$1/in >$T/$1/log 2>$T/$1/errors &
  # With the braces: zsh would put the two characters of a bare one into the list.
  PIDS[$1]=${!}; MARKS[$1]=0
}
send() { MARKS[$1]=$(wc -l <$T/$1/log); [ $1 = host ] && print -r -- "$2" >&3 || print -r -- "$2" >&4; }
player() { send $1 "{\"command\": \"player\", \"args\": {\"command\": $2}}"; }
news() { tail -n +$((MARKS[$1] + 1)) $T/$1/log | jq -c -R 'fromjson?'; }
expect() { # who, what, jq test on a line, seconds
  local began=$EPOCHREALTIME
  while ((EPOCHREALTIME - began < ${4:-10})); do
    if news $1 | jq -e -s "any(.[]; try ($3) catch false)" >/dev/null 2>&1; then printf "ok      %-6s %s (%.1f s)\n" $1 $2 $((EPOCHREALTIME - began)); return; fi
    sleep 0.1
  done
  echo "FAILED  $1: $2"; echo "        no line with: $3"
  for who in host friend; do echo "--- $who"; tail -n 6 $T/$who/log | cut -c1-900; tail -5 $T/$who/errors; done; exit 1
}
last() { jq -c -R 'fromjson?' $T/$1/log | jq -s -r "map(select($2)) | last | $3"; }
zmodload zsh/datetime

KEEPS=true; [ -n "$WEAK" ] && KEEPS=false
start host; start friend
expect host "is there" '.command == "snapshot"' 20
expect friend "is there" '.command == "snapshot"' 20
send host "$(jq -nc --arg p "$T/host/films/$NAME" '{command: "open_film", args: {path: $p}}')"
expect host "plays the film" '.with.type == "firstFrame"' 20
send host "$(jq -nc --arg p "$T/host/films/$NAME" '{command: "party_open", args: {path: $p, name: "Sarib"}}')"
expect host "has an invite" '.event == "share" and .with.party.invite' 90
expect host "has read the film" '.event == "share" and .with.party.stage == "in"' 60
INVITE=$(last host '.event == "share"' .with.party.invite)
send friend "$(jq -nc --arg i "$INVITE" '{command: "party_join", args: {invite: $i, name: "Ali"}}')"
expect friend "found the host through the internet" '.event == "share" and .with.party.stage == "choosing"' 30
send friend '{"command": "party_choose", "args": {"wants": "watch", "keep": '$KEEPS'}}'
expect host "is asked" '.event == "share" and (.with.party.people | any(.name == "Ali" and .state == "asking" and .wants == "watch"))'
send host "$(jq -nc --arg id "$(last host '.event == "share"' '.with.party.people[] | select(.name == "Ali") | .id')" '{command: "party_admit", args: {id: $id, yes: true}}')"
expect friend "is let in" '.event == "share" and .with.party.stage == "in"'
expect friend "opens the film while it arrives" '.with.type == "opened" and (.with.film.path | startswith("http://127.0.0.1:"))' 60
echo "        with $(last friend '.event == "share" and (.with.arriving | length) > 0' '(.with.arriving[0].have // 0) * 100 | floor') % of it here"
expect friend "has a picture" '.with.type == "firstFrame"' 30
expect host "sees that Ali is ready" '.event == "share" and (.with.party.people | all(.state == "ready"))'
sleep 1
send host '{"command": "party_start"}'
expect friend "counts down" '.event == "share" and .with.party.startsIn > 0'
sleep 8
# How far apart the two pictures are: each app's newest position, carried on to the same moment by the log's clock.
apart() {
  local h f; h=$(last host '.with.type? == "position"' '.with.position - .at') f=$(last friend '.with.type? == "position"' '.with.position - .at')
  printf "%.3f" $((h > f ? h - f : f - h))
}
in_step() { local d=$(apart); if ((d < 0.15)); then echo "ok      both    $1: $d s apart"; else echo "FAILED  both    $1: $d s apart"; exit 1; fi; }
in_step "play in step"
player friend '{"type": "pause"}'
expect host "pauses with Ali" '.event == "player" and .with.state == "paused"'
expect friend "pauses" '.event == "player" and .with.state == "paused"'
player host '{"type": "seek", "position": 600, "exact": true}'
player host '{"type": "play"}'
expect friend "goes on with the host" '.with.type == "position" and .with.position > 600' 20
# On a weak line the friend first has to fetch that place, and then catches up.
sleep ${${WEAK:+14}:-6}; in_step "still in step after a jump"
send friend '{"command": "party_say", "args": {"text": "That sky is unreal"}}'
expect host "reads what Ali wrote" '.event == "share" and (.with.party.said | any(.name == "Ali" and .text == "That sky is unreal"))'

# Another quality is another address: the player opens it and goes on where the room is.
FILM_ID=$(last friend '.event == "share" and .with.quality' .with.quality.id)
choose() { send friend "{\"command\": \"arriving_quality\", \"args\": {\"id\": \"$FILM_ID\", \"quality\": \"$1\"}}"; }
if [ -n "$WEAK" ]; then
  expect friend "sees a lighter copy" '.event == "share" and .with.quality.lines > 0 and (.with.quality.isFull | not)'
else
  choose full
  expect friend "goes back to the film itself" '.with.type == "opened" and (.with.film.path | endswith("m3u8") | not)'
  expect friend "shows the full picture" '.with.type == "firstFrame"' 20
  sleep 6; in_step "in step with the film itself"
  choose saveData
  expect friend "goes over to a lighter copy" '.with.type == "opened" and (.with.film.path | endswith("m3u8"))'
  expect friend "shows its picture" '.with.type == "firstFrame"' 20
  sleep 6; in_step "in step with a lighter copy"
  expect friend "says which one" '.event == "share" and .with.quality.chosen == "saveData" and (.with.quality.isFull | not) and .with.quality.lines > 0'
fi
[ -n "$WEAK" ] || expect friend "has the whole film" '.event == "share" and .with.arriving[0].state == "inLibrary"' 150
[ -n "$WEAK" ] || { cmp "$FILM" "$T/friend/films/$NAME" && echo "ok      friend has the very same file"; }
expect friend "still plays" '.with.type == "position"'
send friend '{"command": "party_leave"}'
expect host "sees Ali leave" '.event == "share" and (.with.party.people | length) == 1'
for who in host friend; do send $who '{"command": "close"}'; done
for who in host friend; do
  for i in {1..60}; do kill -0 $PIDS[$who] 2>/dev/null || break; sleep 0.1; done
  if kill -0 $PIDS[$who] 2>/dev/null; then echo "FAILED  $who closes"; exit 1; else echo "ok      $who   closes"; unset "PIDS[$who]"; fi
done
