#!/bin/zsh
# The real app with a film from a link: a small web site inside this Mac gives a real film, slower than a disk.
# Reading the link, watching while it arrives, a jump, the length found out by itself, the film in the library with
# its place kept, a cancelled link that leaves nothing behind. Muted, and behind the other windows.
#
#   checks/links.sh FILM              KEEP=1 keeps the temporary folder, with the log
#   LINK=magnet:... checks/links.sh   a real link instead: reads it, watches its start and removes it
set -e
cd "${0:A:h}/.."
[ -n "$LINK" ] || [ -f "$1" ] || { echo "Which film? checks/links.sh FILM"; exit 1; }
FILM=${1:A}; NAME=${FILM:t}
T=${$(mktemp -d):A}; APP=$T/ScoutVision.app; LOG=$T/log; LIBRARY=$T/films
typeset -a PIDS
cleanup() {
  for p in $PIDS; do kill $p 2>/dev/null || true; done; sleep 1
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -u $APP 2>/dev/null || true
  [ -n "$KEEP" ] && echo "Kept: $T" || rm -rf $T
}
trap cleanup EXIT
./install.sh --to $T >$T/build.log 2>&1 || { tail -30 $T/build.log; exit 1; }
mkdir -p $LIBRARY; mkfifo $T/in; : >$LOG; exec 3<>$T/in
zmodload zsh/datetime

if [ -z "$LINK" ]; then
  cat >$T/site.py <<'P'
import http.server, os, sys, time
film, port_file = sys.argv[1:]
size = os.path.getsize(film)
class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        start, end = 0, size - 1
        if 'Range' in self.headers:
            a, b = self.headers['Range'].removeprefix('bytes=').split('-')
            start, end = int(a), int(b or end)
            self.send_response(206); self.send_header('Content-Range', f'bytes {start}-{end}/{size}')
        else:
            self.send_response(200)
        self.send_header('Content-Type', 'video/x-matroska'); self.send_header('Content-Length', str(end - start + 1)); self.end_headers()
        with open(film, 'rb') as f:
            f.seek(start); left = end - start + 1
            while left > 0:
                part = f.read(min(1 << 18, left)); left -= len(part)
                try: self.wfile.write(part)
                except OSError: return
                time.sleep(len(part) / 8e6)
    def log_message(self, *_): pass
server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Site)
open(port_file, 'w').write(str(server.server_port)); server.serve_forever()
P
  python3 $T/site.py "$FILM" $T/port & PIDS+=(${!})
  for i in {1..50}; do [ -s $T/port ] && break; sleep 0.1; done
  LINK="http://127.0.0.1:$(<$T/port)/$(jq -rn --arg n "$NAME" '$n | @uri')"
fi
SV_LOG=1 SV_BACKGROUND=1 SV_MUTE=1 SV_DATA=$T/data SV_LIBRARY=$LIBRARY $APP/Contents/MacOS/scoutvision <$T/in >$LOG 2>$T/errors & PIDS+=(${!})

MARK=0
send() { MARK=$(wc -l <$LOG); print -r -- "$1" >&3; }
expect() { # what, jq test on a line, seconds
  local began=$EPOCHREALTIME
  while ((EPOCHREALTIME - began < ${3:-10})); do
    if tail -n +$((MARK + 1)) $LOG | jq -c -R 'fromjson?' | jq -e -s "any(.[]; try ($2) catch false)" >/dev/null 2>&1; then printf "ok      %s (%.1f s)\n" $1 $((EPOCHREALTIME - began)); return; fi
    sleep 0.1
  done
  echo "FAILED  $1"; echo "        no line with: $2"; tail -n 6 $LOG | cut -c1-900; tail -8 $T/errors; exit 1
}
last() { jq -c -R 'fromjson?' $LOG | jq -s -r "map(select($1)) | last | $2"; }
look() { send "$(jq -nc --arg l "$LINK" '{command: "link_look", args: {link: $l}}')"; }

expect "is there" '.command == "snapshot"' 20
look
expect "reads the link" '.event == "share" and .with.link.stage == "found"' 180
ID=$(last '.event == "share"' .with.link.id)
echo "        $(last '.event == "share"' '"\(.with.link.title), \(.with.link.films | length) film, \(.with.link.films[0].size / 1e6 | floor) MB"')"
if [[ $LINK == http* ]]; then
  expect "knows how long it is and what it looks like" '.event == "share" and .with.link.duration > 60 and .with.linkPicture.width > 0' 30
  send '{"command": "link_drop"}'
  expect "lets go of it" '.event == "share" and .with.link == null'
  sleep 1; [ -z "$(ls $LIBRARY/.arriving 2>/dev/null)" ] && echo "ok      nothing stays behind" || { echo "FAILED  something stays behind"; exit 1; }
  look
  expect "reads it again" '.event == "share" and .with.link.stage == "found"' 30
fi
# The largest video, for a torrent with several.
FIRST=$(last '.event == "share" and .with.link.stage == "found"' '.with.link.films | max_by(.size) | .index')
send '{"command": "link_take", "args": {"chosen": ['$FIRST'], "keep": false}}'
expect "is on its way" '.event == "share" and (.with.arriving | length) == 1' 20
expect "can start" '.event == "share" and .with.arriving[0].canStart' 180
send '{"command": "arriving_open", "args": {"id": "'$ID'"}}'
expect "has a picture" '.with.type == "firstFrame"' 30
expect "plays" '.with.type == "position" and .with.position > 1' 20
echo "        with $(last '.event == "share" and (.with.arriving | length) > 0' '.with.arriving[0].have * 100 | floor') % of it here"
LENGTH=$(last '.event == "share" and (.with.arriving | length) > 0' '.with.arriving[0].duration | floor')
send '{"command": "player", "args": {"command": {"type": "seek", "position": '$((LENGTH * 7 / 10))', "exact": true}}}'
expect "goes on after a jump" '.with.type == "position" and .with.position > '$((LENGTH * 7 / 10 + 1)) 30
if [ -f "$FILM" ] && [[ $LINK == http://127* ]]; then
  MARK=0; expect "is whole" '.event == "share" and .with.arriving[0].state == "whole"' 60
  send '{"command": "arriving_keep", "args": {"id": "'$ID'"}}'
  expect "is in the library" '.event == "share" and .with.arriving[0].state == "inLibrary"' 20
  cmp "$FILM" "$LIBRARY/$NAME" && echo "ok      the same film, byte for byte"
  send '{"command": "open_film", "args": {"path": "'"$LIBRARY/$NAME"'"}}'
  expect "goes on where it was left" '.engine == "open" and .with.startPosition > '$((LENGTH / 2)) 20
else
  send '{"command": "arriving_remove", "args": {"id": "'$ID'"}}'
  expect "is cleared away" '.event == "share" and (.with.arriving | length) == 0' 20
  sleep 2; [ -z "$(ls $LIBRARY/.arriving 2>/dev/null)" ] && echo "ok      nothing stays behind" || { echo "FAILED  something stays behind"; exit 1; }
fi
