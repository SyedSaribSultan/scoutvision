#!/bin/bash
# Checks ScoutVision on Linux: the engine alone, then the real app on a pretend screen, with a film made here.
# The sound is off, and nothing of it shows up on a screen someone uses.
#
#   checks/linux.sh                      after linux/build.sh
#   checks/linux.sh /usr/bin/scoutvision the installed app
#   KEEP=1 checks/linux.sh               keeps the temporary folder, with the pictures of the screen and the app's log
#
# Needs: xvfb, dbus, openbox, xdotool, imagemagick, jq, ffmpeg
set -euo pipefail
cd "$(dirname "$0")/.."
APP=$(realpath "${1:-app/target/release/scoutvision}")
T=$(mktemp -d)
PIDS=
cleanup() {
  kill $PIDS 2>/dev/null || true
  if [ -n "${KEEP:-}" ]; then echo "Kept: $T"; else rm -rf "$T"; fi
}
trap cleanup EXIT

# Half red, half blue, so that a picture that is upside down, mirrored or missing shows at once.
# Ten minutes long, with a line every two seconds, because the engine's check jumps around in it.
FILM="$T/films/Salt Country (2021).mkv"
mkdir -p "$T/films" "$T/pictures"
clock() { printf '%02d:%02d:%02d,000' $(($1 / 3600)) $(($1 / 60 % 60)) $(($1 % 60)); }
for i in $(seq 1 299); do printf '%d\n%s --> %s\nLine %d from the hill.\n\n' "$i" "$(clock $((i * 2)))" "$(clock $((i * 2 + 1)))" "$i"; done >"$T/words.srt"
ffmpeg -hide_banner -loglevel error -f lavfi -i "color=red:s=1280x360:r=24:d=60[top];color=blue:s=1280x360:r=24:d=60[low];[top][low]vstack" \
  -f lavfi -i "sine=frequency=440:duration=60" -c:v mpeg4 -q:v 3 -g 48 -c:a aac "$T/minute.mkv"
ffmpeg -hide_banner -loglevel error -stream_loop 9 -i "$T/minute.mkv" -i "$T/words.srt" -map 0 -map 1 -c copy \
  -metadata:s:a:0 language=eng -metadata:s:s:0 language=eng "$FILM"

if [ -z "${1:-}" ]; then
  echo "The engine alone"
  # Only a package carries the library with it, so the app below needs this too.
  export SV_MPV=$PWD/app/target/linux-tools/mpv/libmpv.so.2
  CHECK=$(cd app && cargo test -p scoutvision-engine-mpv --test play --no-run --message-format=json 2>/dev/null | jq -r 'select(.target.name? == "play") | .executable // empty' | tail -1)
  ODD= SV_MUTE=1 "$CHECK" "$T/pictures" "$FILM"
fi

echo "The app"
# A screen, a window manager and a desktop bus of its own.
exec 3< <(Xvfb -displayfd 1 -screen 0 1600x1000x24 +extension GLX 2>/dev/null)
PIDS=$!
read -r number <&3
export DISPLAY=:$number
unset WAYLAND_DISPLAY
eval "$(dbus-launch --sh-syntax)"
PIDS="$PIDS $DBUS_SESSION_BUS_PID"
openbox >/dev/null 2>&1 &
PIDS="$PIDS $!"
mkfifo "$T/in"; exec 4<>"$T/in"
LOG=$T/app.log
env SV_LOG=1 SV_MUTE=1 SV_DATA="$T/data" SV_LIBRARY="$T/Movies & TV" "$APP" "$FILM" <&4 >"$LOG" 2>"$T/errors.log" &
PID=$!
PIDS="$PIDS $PID"

MARK=0
send() { MARK=$(wc -l <"$LOG"); echo "$1" >&4; }
player() { send "{\"command\": \"player\", \"args\": {\"command\": $1}}"; }
failed() { echo "FAILED  $1"; tail -n 12 "$LOG" | cut -c1-240; grep -v '^\[' "$T/errors.log" | tail -n 20; KEEP=1; exit 1; }
# expect <what> <jq test on one log line> [seconds]
expect() {
  for _ in $(seq $((${3:-8} * 10))); do
    if tail -n +$((MARK + 1)) "$LOG" | jq -R 'fromjson?' | jq -e -s "any(.[]; try ($2) catch false)" >/dev/null; then echo "ok      $1"; return; fi
    sleep 0.1
  done
  failed "$1"
}
# The colour of one point of the window, as "red green blue", each 0 to 255.
WINDOW=
look() { import -window root "$T/pictures/$1.png"; }
colour() { convert "$T/pictures/$1.png" -format "%[fx:int(255*p{$2,$3}.r)] %[fx:int(255*p{$2,$3}.g)] %[fx:int(255*p{$2,$3}.b)]" info:; }
# is <what> <picture> <x> <y> <red|blue|black>
is() {
  read -r r g b <<<"$(colour "$2" "$3" "$4")"
  case $5 in
    red) [ "$r" -gt 180 ] && [ "$b" -lt 60 ] ;;
    blue) [ "$b" -gt 180 ] && [ "$r" -lt 60 ] ;;
    black) [ $((r + g + b)) -lt 40 ] ;;
  esac && echo "ok      $1" || failed "$1: $r $g $b"
}
place() { eval "$(xdotool getwindowgeometry --shell "$WINDOW")"; }
panel() { gdbus call --session --dest "org.mpris.MediaPlayer2.scoutvision.instance$PID" --object-path /org/mpris/MediaPlayer2 --method "$@"; }

expect "a film on the command line opens" '.with.type == "opened"' 20
expect "it plays" '.with.state == "playing"'
expect "the clock reaches the interface" '.with.type == "position" and .with.position > 1'
WINDOW=$(xdotool search --onlyvisible --name '^ScoutVision$' | tail -1)
player '{"type": "pause"}'
expect "it pauses" '.with.state == "paused"'
xdotool mousemove 5 5; sleep 4
place; look film
is "the film shows through the page, the right way up" film $((X + WIDTH / 4)) $((Y + HEIGHT / 4)) red
is "all of it" film $((X + WIDTH / 4)) $((Y + HEIGHT * 5 / 8)) blue

echo "The desktop's media panel"
panel org.freedesktop.DBus.Properties.Get org.mpris.MediaPlayer2.Player Metadata | grep -q "Salt Country" && echo "ok      it names the film" || failed "it names the film"
MARK=$(wc -l <"$LOG"); panel org.mpris.MediaPlayer2.Player.PlayPause >/dev/null
expect "its play button works" '.with.state == "playing"'

echo "The window"
xdotool windowsize --sync "$WINDOW" 1000 700; sleep 1; place; look larger
is "the film grows with it" larger $((X + WIDTH / 2)) $((Y + HEIGHT / 3)) red
send '{"command": "small_window", "args": {"on": true, "shape": 1.7778}}'
expect "the small window" '.answer == "small_window" and (.with | has("Ok"))'
# X11 changes a window a moment after it is asked to, so the window itself is measured.
sleep 1; place; look small
[ "$WIDTH $HEIGHT" = "400 225" ] && echo "ok      in the shape of the film" || failed "in the shape of the film: $WIDTH $HEIGHT"
is "it shows the film" small $((X + WIDTH / 2)) $((Y + HEIGHT / 4)) red
[ $((X + WIDTH)) -gt 1500 ] && [ $((Y + HEIGHT)) -gt 900 ] && echo "ok      in the lower right corner" || failed "in the lower right corner: $X $Y $WIDTH $HEIGHT"
send '{"command": "small_window", "args": {"on": false, "shape": 1.7778}}'
expect "and back" '.answer == "small_window"'
sleep 1; place; [ "$WIDTH" = 1000 ] && echo "ok      as large as it was" || failed "as large as it was: $WIDTH"

echo "Leaving"
player '{"type": "stop"}'
expect "the film closes" '.with.state == "idle"'
sleep 1; place; look home
is "home is black, not see-through" home $((X + 4)) $((Y + HEIGHT - 4)) black
send '{"command": "close"}'
for _ in $(seq 30); do kill -0 $PID 2>/dev/null || { echo "ok      the app closes"; echo "All passed"; exit 0; }; sleep 0.1; done
failed "the app closes"
