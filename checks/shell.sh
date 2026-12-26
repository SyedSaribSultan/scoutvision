#!/bin/zsh
# Checks the shell with the pretend engine: opening, the steps before it, keeping the place, resuming
# after a restart, files from Finder, the next episode, errors, the library, and both ways of leaving.
# Runs the real app from a temporary folder, behind the other windows, with its own data.
#
#   checks/shell.sh           prints one line per check and stops at the first failure
#   KEEP=1 checks/shell.sh    keeps the temporary folder, with the app's log
set -e
cd "${0:A:h}/.."

T=$(mktemp -d)
T=${T:A}
APP=$T/ScoutVision.app LOG=$T/app.log DATA=$T/data FILMS=$T/films SHELF="$T/Movies & TV"
PID=
cleanup() {
  # After a failure the app is still there, and macOS lists a running app again.
  [ -n "$PID" ] && kill $PID 2>/dev/null && sleep 1
  # Otherwise Finder would go on offering this copy under "Open With".
  /System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister -u $APP 2>/dev/null
  if [ -n "$KEEP" ]; then echo "Kept: $T"; else rm -rf $T; fi
}
trap cleanup EXIT

./install.sh --stub-engine --to $T >$T/build.log 2>&1 || { tail -30 $T/build.log; exit 1; }

# Films are recognised by their content, so each file gets its own.
mkdir $FILMS
for name in "The Show S01E01" "The Show S01E02" "The Show S01E10" "slow film" "broken film"; do
  head -c 2000000 /dev/urandom >"$FILMS/$name.mkv"
done
E1="$FILMS/The Show S01E01.mkv" E2="$FILMS/The Show S01E02.mkv"
print "1\n00:00:01,000 --> 00:00:02,000\nHello" >"$FILMS/The Show S01E02.srt"
mkfifo $T/in; exec 3<>$T/in

# Starts the app through macOS, as Finder does. Extra arguments go to `open`.
start() {
  MARK=0; : >$LOG
  open -g -n -a $APP --stdin $T/in --stdout $LOG --stderr $T/errors.log \
    --env SV_LOG=1 --env SV_BACKGROUND=1 --env SV_MUTE=1 --env SV_DATA=$DATA --env SV_LIBRARY="$SHELF" "$@"
  for i in {1..50}; do PID=$(pgrep -f "$APP/Contents/MacOS/" || true); [ -n "$PID" ] && return; sleep 0.1; done
  echo "FAILED  the app did not start"; exit 1
}
send() { MARK=$(wc -l <$LOG); print -r -- "$1" >&3; }
player() { send "{\"command\": \"player\", \"args\": {\"command\": $1}}"; }

# The log from a line on. The last line may be half written, and is then left out.
logged() { tail -n +$1 $LOG | jq -c -R 'fromjson?'; }

# expect <what> <jq test on one log line> [seconds]: waits for a line written since the last thing sent.
expect() {
  for i in {1..$((${3:-5} * 10))}; do
    if logged $((MARK + 1)) | jq -e -s "any(.[]; try ($2) catch false)" >/dev/null 2>&1; then echo "ok      $1"; return; fi
    sleep 0.1
  done
  echo "FAILED  $1"; echo "        no line with: $2"; tail -n +$((MARK + 1)) $LOG | cut -c1-300 | tail -15; cat $T/errors.log; exit 1
}
never() {
  if logged 1 | jq -e -s "any(.[]; try ($2) catch false)" >/dev/null; then echo "FAILED  $1"; exit 1; fi
  echo "ok      $1"
}
# The request to quit that macOS itself sends, as for Quit in the Dock menu.
quit() {
  MARK=$(wc -l <$LOG)
  osascript -l JavaScript -e "ObjC.import('AppKit'); $.NSRunningApplication.runningApplicationWithProcessIdentifier($PID).terminate" >/dev/null
}
gone() {
  # Nobody should wait for an app that is leaving.
  for i in {1..20}; do kill -0 $PID 2>/dev/null || { PID=; echo "ok      $1"; return; }; sleep 0.1; done
  echo "FAILED  $1"; exit 1
}

echo "Opening"
start "$E1"
expect "a file from Finder opens at launch" '.with.type == "opened" and .with.film.path == "'$E1'"'
expect "a new film starts at the beginning, on the best track, with subtitles" '.engine == "open" and .with.startPosition == 0 and .with.audioId == 1 and .with.subtitleId == 3'
expect "it plays" '.with.state == "playing"'
expect "the clock reaches the interface" '.with.type == "position" and .with.position > 0'
send '{"command": "snapshot"}'
ID=$(logged 1 | jq -r 'select(.with.type? == "opened") | .with.film.id')
expect "the snapshot names the film" '.answer == "snapshot" and .with.film.path == "'$E1'" and (.with.audio | length) == 2'

echo "Keeping the place"
player '{"type": "seek", "position": 1000, "exact": true}'
expect "saved while playing, without being asked" '.saved and .with > 1000 and .with < 1010' 7
player '{"type": "pause"}'
expect "saved on pause" '.saved and .with > 1000'
player '{"type": "audioTrack", "id": 2}'
expect "a track is changed by hand" '.engine == "command" and .with.id == 2'
player '{"type": "subtitleTrack", "slot": "main", "id": null}'
expect "subtitles are turned off by hand" '.engine == "command" and .with.type == "subtitleTrack"'
player '{"type": "subtitleDelay", "seconds": 0.5}'
expect "the subtitles are shifted" '.with.type == "delays" and .with.subtitles == 0.5'
player '{"type": "seek", "position": 1500, "exact": true}'
quit
expect "saved on quitting" '.saved and .with == 1500'
gone "quitting ends the app"
[ "$(ls $DATA/stills)" = "$ID.jpg" ] && echo "ok      and leaves a still of where it was" || { echo "FAILED  a still after quitting"; exit 1; }

echo "After a restart"
start --args "$E1"
expect "a file on the command line opens where it was left" '.engine == "open" and .with.startPosition > 1400 and .with.startPosition <= 1500'
expect "with the track chosen by hand" '.engine == "open" and .with.audioId == 2'
expect "and the shifted subtitles" '.with.type == "subtitleDelay" and .with.seconds == 0.5'
expect "it plays" '.with.state == "playing"'
send '{"command": "neighbours"}'
expect "the next episode is found, and nothing before the first" '.answer == "neighbours" and .with.Ok.next.path == "'$E2'" and .with.Ok.next.isSeries and .with.Ok.previous == null'
expect "the media keys follow" '.engine == "command" and .with.type == "mediaKeys" and .with.next and (.with.previous | not)'
MARK=$(wc -l <$LOG); open -g -a $APP "$E2"
expect "the place is saved when another film opens" '.saved == "The Show" and .with > 1400'
expect "a file from Finder opens while running" '.with.type == "opened" and .with.film.path == "'$E2'"'
expect "it starts at the beginning, and without subtitles as before" '.engine == "open" and .with.startPosition == 0 and .with.subtitleId == null'
expect "the subtitle file beside it comes along" '.engine == "open" and (.with.externalSubtitles[0].path | endswith("S01E02.srt"))'
player '{"type": "subtitleTrack", "slot": "main", "id": 10000}'
expect "and can be chosen" '.with.type == "tracks" and .with.subtitleId == 10000'
send '{"command": "neighbours"}'
expect "episode 2 lies between 1 and 10" '.answer == "neighbours" and .with.Ok.previous.path == "'$E1'" and (.with.Ok.next.path | endswith("S01E10.mkv"))'

echo "Pictures, fonts and sound"
send '{"command": "preview", "args": {"seconds": 600}}'
expect "a picture for the timeline" '.answer == "preview" and .with.Ok > 1000'
send '{"command": "fonts"}'
expect "the fonts of this computer" '.answer == "fonts" and (.with.Ok | length > 20 and index("Helvetica") != null and all(startswith(".") | not))'
send '{"command": "set_settings", "args": {"patch": {"clearVoices": "more"}}}'
expect "clearer voices reach the film at once" '.engine == "command" and .with == {"type": "shapeSound", "clearVoices": "more", "nightSound": false}'
send '{"command": "set_settings", "args": {"patch": {"nightSound": true}}}'
expect "night sound too, and the voices stay" '.engine == "command" and .with == {"type": "shapeSound", "clearVoices": "more", "nightSound": true}'
send '{"command": "set_settings", "args": {"patch": {"playNext": true}}}'
expect "another setting is kept" '.answer == "set_settings" and .with.Ok.nightSound'
if logged $((MARK + 1)) | jq -e -s 'any(.[]; .with.type? == "shapeSound")' >/dev/null; then echo "FAILED  and leaves the sound alone"; exit 1; fi
echo "ok      and leaves the sound alone"
player '{"type": "fade", "level": 0.25}'
expect "the sleep timer turns the film down" '.engine == "command" and .with == {"type": "fade", "level": 0.25}'
player '{"type": "subtitleTrack", "slot": "main", "id": 3, "brief": true}'
expect "subtitles for a moment" '.with.type == "tracks" and .with.subtitleId == 3'

echo "Overtaken and failed openings"
send '{"command": "open_film", "args": {"path": "'$FILMS'/slow film.mkv"}}'
expect "the interface sees that a film is loading" '.with.state == "loading"'
sleep 0.5
send '{"command": "open_film", "args": {"path": "'$E1'"}}'
expect "a second film overtakes the first" '.with.type == "opened" and .with.film.path == "'$E1'"' 1
expect "the first ends without an error" '.answer == "open_film" and (.with | has("Ok"))'
sleep 2
never "the first never opens" '.with.type == "opened" and (.with.film.path | endswith("slow film.mkv"))'
send '{"command": "open_film", "args": {"path": "'$FILMS'/broken film.mkv"}}'
expect "a damaged file is an error of its kind" '.with.type == "error" and .with.error.kind == "cannotOpen"'
send '{"command": "open_film", "args": {"path": "'$FILMS'/none.mkv"}}'
expect "so is a missing file" '.with.type == "error" and .with.error.kind == "notFound"'
expect "and the command fails with a text" '.answer == "open_film" and (.with.Err | length) > 0'

echo "The end"
send '{"command": "open_film", "args": {"path": "'$E2'", "fromStart": true}}'
expect "a film opens after a failure" '.with.state == "playing"'
expect "the chosen subtitle file is remembered, not the one for a moment" '.engine == "open" and .with.subtitleId == 10000'
expect "it opens with the chosen sound" '.engine == "open" and .with.clearVoices == "more" and .with.nightSound'
player '{"type": "seek", "position": 3599, "exact": true}'
expect "it ends" '.with.state == "ended"'
expect "it is saved as finished" '.saved and .with == 3600'
send '{"command": "recent"}'
expect "the recent list leaves out the finished film" '.answer == "recent" and [.with.Ok[].path] == ["'$E1'"]'
expect "with a still of the film that was left" '.answer == "recent" and (.with.Ok[0].still | endswith("/stills/'$ID'.jpg"))'
send '{"command": "set_off_list", "args": {"id": "'$ID'", "off": true}}'
expect "a film is taken off the list" '.answer == "set_off_list"'
send '{"command": "recent"}'
expect "and gone from it" '.answer == "recent" and .with.Ok == []'
send '{"command": "set_off_list", "args": {"id": "'$ID'", "off": false}}'
expect "it is put back" '.answer == "set_off_list"'
send '{"command": "recent"}'
expect "with its place" '.answer == "recent" and [.with.Ok[].path] == ["'$E1'"] and .with.Ok[0].position > 1400'
send '{"command": "history"}'
expect "the history has the finished film" '.answer == "history" and any(.with.Ok[]; .film.path == "'$E2'" and .finished and .time == 1)'
send '{"command": "open_film", "args": {"path": "'$E2'"}}'
expect "a finished film starts over" '.engine == "open" and .with.startPosition == 0'

echo "The library"
send '{"command": "library"}'
expect "an empty library answers" '.answer == "library" and .with.Ok.problem == null and .with.Ok.folder.films == []'
[ -d "$SHELF" ] && echo "ok      and its folder was made" || { echo "FAILED  the library's folder was not made"; exit 1; }
# Moved in, as from Downloads. Only a film changed over 10 seconds ago gets its cover at once.
MARK=$(wc -l <$LOG)
mkdir -p "$SHELF/The Show/Season 1"
touch -A -0100 "$E1" "$E2"
mv "$E1" "$E2" "$SHELF/The Show/Season 1"
expect "the interface hears of new films" '.event == "library"'
send '{"command": "library"}'
expect "folders hold folders and films" '.answer == "library" and (.with.Ok.folder.folders[0] | .title == "The Show" and (.folders[0] | .title == "Season 1" and (.films | length) == 2))'
expect "no cover is made while a film is open" '.answer == "library" and .with.Ok.folder.folders[0].folders[0].films[0].cover == null'
player '{"type": "stop"}'
expect "covers are made once it is closed" '.cover and (.cover | endswith("S01E02.mkv"))' 10
expect "and the interface hears of them" '.event == "library"'
send '{"command": "library"}'
expect "films moved here keep their place" '.answer == "library" and (.with.Ok.folder.folders[0].folders[0].films[0] | .position > 1400 and .duration == 3600 and (.cover | contains("/covers/")))'
send '{"command": "show_folder", "args": {"path": "'$SHELF'/The Show"}}'
expect "a folder opens in Finder" '.system == "open" and .with == "'$SHELF'/The Show"'
send '{"command": "show_folder", "args": {"path": "/etc"}}'
expect "one outside the library does not" '.system == "open" and .with == "'$SHELF'"'
SEASON="$SHELF/The Show/Season 1"
send '{"command": "show_film", "args": {"path": "'$SEASON'/The Show S01E01.mkv"}}'
expect "a film is picked out in Finder" '.system == "open" and .with == "'$SEASON'/The Show S01E01.mkv"'
send '{"command": "show_film", "args": {"path": "/etc/hosts"}}'
expect "one outside the library is not" '.answer == "show_film" and (.with.Err | length) > 0'
for watched in true false; do
  send '{"command": "mark_watched", "args": {"path": "'$SEASON'/The Show S01E01.mkv", "watched": '$watched'}}'
  expect "marked by hand: watched $watched" '.answer == "mark_watched" and (.with | has("Ok"))'
  expect "and the interface hears of it" '.event == "library"'
  send '{"command": "library"}'
  expect "the library agrees" '.answer == "library" and .with.Ok.folder.folders[0].folders[0].films[0].watched == '$watched
done
# A folder elsewhere. Moving it away and back stands in for a drive that is pulled out.
OTHER=$T/drive/Films
mkdir -p $OTHER && mv "$FILMS/The Show S01E10.mkv" "$OTHER/Elsewhere.mkv"
send '{"command": "add_folder", "args": {"path": "'$SHELF'/The Show"}}'
expect "a folder of the library is not added twice" '.answer == "add_folder" and (.with.Err | contains("already"))'
send '{"command": "add_folder", "args": {"path": "'$OTHER'"}}'
expect "one elsewhere is added" '.answer == "add_folder" and (.with | has("Ok"))'
expect "and the interface hears of it" '.event == "library"'
send '{"command": "library"}'
expect "its films are in the library" '.answer == "library" and .with.Ok.places[0].state == "here" and any(.with.Ok.folder.folders[]; .path == "'$OTHER'" and .films[0].title == "Elsewhere")'
MARK=$(wc -l <$LOG)
mv $T/drive $T/away
expect "the interface hears that a drive went" '.event == "library"' 8
send '{"command": "library"}'
expect "its films keep their place" '.answer == "library" and .with.Ok.places[0].state == "away" and any(.with.Ok.folder.folders[]; .path == "'$OTHER'" and .films[0].title == "Elsewhere")'
MARK=$(wc -l <$LOG)
mv $T/away $T/drive
expect "and that it came back" '.event == "library"' 8
send '{"command": "library"}'
expect "with its films" '.answer == "library" and .with.Ok.places[0].state == "here"'
send '{"command": "take_off_folder", "args": {"path": "'$OTHER'"}}'
expect "it is taken off" '.answer == "take_off_folder" and (.with | has("Ok"))'
send '{"command": "library"}'
expect "and gone from the library" '.answer == "library" and .with.Ok.places == []'
[ -f "$OTHER/Elsewhere.mkv" ] && echo "ok      its files stay" || { echo "FAILED  its files stay"; exit 1; }
send '{"command": "clear_history"}'
expect "the history is cleared" '.answer == "clear_history" and (.with | has("Ok"))'
send '{"command": "history"}'
expect "and empty" '.answer == "history" and .with.Ok == []'
send '{"command": "small_window", "args": {"on": true, "shape": 1.7778}}'
expect "the window gets small, in the shape of the film" '.answer == "small_window" and .with.Ok.width == 400 and .with.Ok.height == 225'
# macOS notes whole points. A window that stood between two comes back up to one point larger, and only once.
for time in "has its old size again" "does not grow with every change"; do
  send '{"command": "small_window", "args": {"on": false, "shape": 1.7778}}'
  expect "and $time" '.answer == "small_window" and .with.Ok.width == 1280 and (.with.Ok.height | . == 720 or . == 721)'
  send '{"command": "small_window", "args": {"on": true, "shape": 1.7778}}'
  expect "small once more" '.answer == "small_window" and .with.Ok.width == 400'
done
send '{"command": "close"}'
gone "closing the window ends the app"
grep -qE "1280 72[01]" $DATA/window.txt && echo "ok      the big window's size is remembered, not the small one's" || { echo "FAILED  window.txt: $(<$DATA/window.txt)"; exit 1; }
[ -s $DATA/window.txt ] && echo "ok      the window's place is remembered" || { echo "FAILED  the window's place is remembered"; exit 1; }
echo "All passed in $SECONDS seconds."
