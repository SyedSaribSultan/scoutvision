# The player contract

One set of messages between the interface, the shell and any engine. The interface never knows which engine runs. `app/ui/src/contract.ts` is the exact definition; the Rust types in `app/core/src/contract.rs` mirror it. Everything is JSON in camelCase. Times are seconds as numbers.

## Interface to shell (Tauri commands)

| Command | Arguments | Returns |
|---|---|---|
| `open_film` | `path`, `fromStart?: boolean` | nothing. Fails with a text |
| `player` | `command: Command` | nothing |
| `snapshot` | none | `Snapshot`: everything known right now, for a page that just loaded |
| `recent` | none | `RecentFilm[]`, the films to carry on with, newest first, at most 24. Finished films, missing files and films taken off are left out |
| `forget` | `id` | nothing. Forgets one film with its place |
| `set_off_list` | `id`, `off: boolean` | nothing. Takes a film off the recent list, or puts it back. Its place is kept. Watching it puts it back too |
| `mark_watched` | `path`, `watched: boolean` | nothing. Its place goes to the end, or back to the start |
| `history` | none | `View[]`: every time a film was watched, newest first |
| `clear_history` | none | nothing. Places in films are kept |
| `preview` | `seconds` | the bytes of a tiny JPEG of the open film at that time |
| `fonts` | none | `string[]`: the fonts on this computer, by name |
| `neighbours` | none | `Neighbours`: the films before and after the open one. Episodes go by number, and on into the folder of the next season. Other films go by their place in the folder. Only a film with `isSeries` plays by itself after this one. The shell also tells the engine which media keys have somewhere to go (`mediaKeys`). A press comes back as the event `mediaKey`, and the interface opens the film |
| `library` | none | `Library`: the whole folder tree, or the `problem` that keeps it from being read |
| `small_window` | `on`, `shape` | nothing. Only the film, 400 wide, above the other apps in the lower right corner. `shape` is the film's width divided by its height. Off: the window is where and as large as it was. A window closed while small opens large the next time |
| `show_folder` | `path` or null | nothing. Opens that folder of the library, or the library itself, in the system's file manager |
| `add_folder` | `path` or none | nothing. Adds a folder to the library. Without a path the system asks which one. A folder that lies inside the library, or around it, is refused with a reason |
| `take_off_folder` | `path` | nothing. Takes an added folder off the library. Its files stay as they are |
| `film_page` | `path` | `FilmPage`: what this computer knows about a film, for its own page |
| `film_details` | `path`, `ask` | `FilmDetails`: story and cast, or why there are none. `ask` looks it up even when nobody would by themselves, such as a home video |
| `details_search` | `words`, `series` | `FilmChoice[]`: what the words could mean, to correct a wrong match |
| `details_choose` | `path`, `id` or null | nothing. This is the film. Null: none of them, so no story |
| `details_source` | `path` | nothing. Opens the page the story comes from |
| `details_has_key`, `details_set_key` | none, `key` | Whether there is a key for TMDB, and setting or removing it. The key itself never comes back |
| `find_subtitles` | none | `SubtitleSearch`: subtitles from the web for the open film, best match first, or the `trouble` that keeps them away |
| `take_subtitle` | `id` | null when it worked, otherwise the trouble. Keeps the file, puts it on the film and turns subtitles on |
| `open_subtitle_key` | none | nothing. Opens the text file the OpenSubtitles key belongs in |
| `open_subtitle_source` | `source` | nothing. Opens the website the subtitles come from |
| `show_film` | `path` | nothing. Picks out a film of the library in the system's file manager |
| `open_privacy_settings` | none | nothing. Opens System Settings where access to Downloads is given |
| `get_settings` / `set_settings` | none / `patch` | `Settings` |
| `pick_film` / `pick_subtitle` | none | opens the system file dialog, then opens the pick |
| `window_buttons` | `shown: boolean` | nothing. Shows or hides close, minimise and zoom, together with the controls |

**Watching with friends** (`app/shell/src/together.rs`)

| Command | Arguments | Returns |
|---|---|---|
| `sharing` | none | `Share`: everything about parties, films on their way and links, for a page that just loaded |
| `party_open` | `path`, `name` | nothing. Opens a party for that film. Fails with a text |
| `party_join` | `invite`, `name` | nothing. Joins a friend's party. Fails with a text |
| `party_choose` | `wants: Wants`, `keep: boolean` | nothing. A friend asks for the film: watch now, get it first, or nothing, because it is here already |
| `party_admit` | `id`, `yes: boolean` | nothing. The host lets a friend in, or not |
| `party_start` | none | nothing. The host starts the film for everybody, from where the host's own player stands |
| `party_film` | none | nothing. Back to the party's film, for somebody who closed it |
| `party_say` | `text` | nothing. A line of chat |
| `party_leave` | none | nothing. For the host this ends the party |
| `copied_invite` / `copied_link` | none | the invite or the link in the clipboard, or null. Other contents are never returned |

**Films on their way, and films going out**

| Command | Arguments | Returns |
|---|---|---|
| `arriving_open` | `id` | nothing. Plays a film while it arrives. Fails with a text |
| `arriving_quality` | `id`, `quality: Quality` | nothing. The player follows by itself |
| `arriving_pause` / `sending_pause` | `id`, `paused: boolean` | nothing |
| `arriving_keep` | `id` | nothing. The film goes into the library when it is whole |
| `arriving_remove` | `id` | nothing. Stops it and clears it away |
| `sending_stop` | `id` | nothing |
| `close_now` | none | nothing. Closes, although friends still need this computer |
| `close_when_sent` | none | nothing. Pauses, minimises the window, and closes when nothing travels any more |

**Films from a link.** One link at a time, and its answer comes with `share`.

| Command | Arguments | Returns |
|---|---|---|
| `link_look` | `link` | nothing. Finds out what a web address or a magnet link leads to |
| `link_file` | `path` | nothing. The same for a torrent file |
| `link_take` | `chosen: number[]`, `keep: boolean` | nothing. Gets the film. `chosen` are the numbers of the films in a torrent |
| `link_drop` | none | nothing. Lets go of the link and what was fetched to look at it |

Player events reach the interface on one Tauri channel named `player`, payload `PlayerEvent`. A second channel, `library`, has no payload: it means "read the library again". Two more belong to sharing:

- **`share`** carries a whole `Share` each time, never a part of it. It comes when something changed, a few times a second at most.
- **`closing`** has no payload. The window was told to close while friends still need this computer. The interface asks, then calls `close_now` or `close_when_sent`.

## Shell to engine (C functions, main thread unless said otherwise)

| Function | Meaning |
|---|---|
| `char *sv_attach(void *nsWindow, void (*onEvent)(const char *json))` | Puts the video view under the web view and registers the event callback. Returns null, or an error text |
| `char *sv_probe(const char *path)` | Reads a file without playing it. Blocking, for a worker thread. Returns `Probe` JSON or `{"error": "..."}` |
| `char *sv_still(const char *path, double seconds, const char *outPath)` | Writes a JPEG, 544 pixels wide, of the nearest keyframe, so it comes at once. Black bars are cut off, so it can be narrower. Shown in ordinary colours even for HDR films. Blocking, for a worker thread. Returns null, or an error text |
| `char *sv_cover(const char *path, double duration, const char *outPath)` | Writes a JPEG that stands for the whole film: the first of five moments between 20 % and 46 % that is bright enough, or else the brightest. Otherwise like `sv_still` |
| `char *sv_preview(const char *path, double seconds, const char *outPath)` | Writes a small JPEG for the timeline, of the nearest keyframe. Quick enough to follow the pointer. Otherwise like `sv_still` |
| `void sv_open(const char *json)` | Opens a film. JSON is `EngineOpen` |
| `void sv_command(const char *json)` | JSON is `Command` |
| `char *sv_snapshot(void)` | `Snapshot` without the shell's own fields |
| `void sv_free(char *text)` | Frees any text returned above |

The engine calls `onEvent` on the main thread. The text is only valid during the call.

**Two engines export these functions.** `app/engine-apple` (Swift) on Apple devices and `app/engine-mpv` (Rust) on Windows and Linux. The differences:

- `sv_attach` takes the window's `HWND` on Windows and its `GtkWindow` on Linux.
- Picture subtitles are drawn by mpv itself, so no such cues are sent.
- Track ids are the stream's index in the file, on both. A saved choice of track means the same everywhere.

## Opening a film, step by step

1. The shell calls `sv_probe` on a worker thread.
2. `core` recognises the film, finds its saved place, and picks the audio and subtitle track by its rules, or the viewer's saved choice.
3. The shell calls `sv_open` with those choices. The audio track is chosen before the first frame, because a later switch costs a reload.
4. The shell passes engine events on to the interface. It saves the position every 5 seconds, on pause, on closing and on opening another film.

**A film that is still arriving** opens the same way, with an address in place of a path: `http://127.0.0.1:<port>/<secret>/...`. It answers on this computer only.

- **The film itself** is one file at that address. A read of a missing part waits, and that part is fetched first.
- **Lighter copies** are a playlist, `film.m3u8`, in parts of 4 seconds. Every part names its own opening, because its quality is known only when it arrives.
- **Another quality can be another address.** Between the film itself and a lighter copy, the player opens the new one and goes on where the party is.
- **What film it is** comes from the friend's app or the link, because it cannot be recognised by its content yet.
- **No still is made of it**, because that reads all over the film.

## Which subtitles come on

Subtitles are **on by default**, in the viewer's language (English). The first track that fits is taken, in this order:

1. The film's own choice, when the viewer once picked one by hand.
2. The full dialogue before the version that also describes sounds.
3. A track inside the film before a file beside it.
4. Text before pictures: text is sharp at any size and is there at once after a jump.
5. Lines for foreign speech only, when there is nothing fuller.

Turning subtitles off by hand counts for the next films too. Foreign speech then still gets its lines. Picking a track turns them on again.

A track shown **for a moment** (`brief: true`, after a skip back with subtitles off) is not remembered and counts for nothing here.

## Film details

- **Films** come from English Wikipedia and Wikidata, **series** from TVmaze. Neither needs a key. Their texts are CC BY-SA, so the page always links back.
- **With a key of your own**, films and series come from TMDB. It is for non-commercial use, and wants this sentence shown: "This product uses the TMDB API but is not endorsed or certified by TMDB."
- **What goes out:** title and year, or the name of the series, or the words the viewer types. The caller calls itself `film-details/1.0`. Episodes are compared here.
- **A video without a year or an episode number** may be a home video. It is looked up only when the viewer asks.
- **While the setting `onlineDetails` is off** nothing goes out. What was found before stays.
- **It goes slowly on purpose.** Wikipedia allows 10 questions a minute, so a large library fills over time. The event `details` says that something came in. `SV_BACKGROUND=1` leaves the looking in the background out.
- **Kept** in `details/` and `tmdb-key.txt` in the app's data folder.

## Subtitles from the web

- **Nothing goes out unless the viewer asks**, and nothing at all while the setting `onlineSubtitles` is off.
- **Episodes** come from Subvault, a free service without a key, for personal use. It learns the name of the series, the season, the episode and the languages.
- **Films** come from OpenSubtitles, and so do episodes Subvault does not have. It learns the title, the year or the episode, the languages and a fingerprint of the file. Nobody learns the file's name.
- **OpenSubtitles needs a key** that belongs to the app's owner. It lies in `opensubtitles-key.txt` in the app's data folder, and never appears in the log or in a message to the interface. Its rules do not allow asking every viewer for a key of their own. A free key gives 5 files a day, and the interface has to name the source.
- **A file that was taken** lies in `subtitles/<film id>/` in the app's data folder. The viewer's own folders are not touched. It is there again the next time.

## How subtitles look

- **`Settings.subtitleLook` holds the look.** The interface draws it, so a change is seen at once and no engine is asked.
- **Pictures from a disc** follow only the size and the height. Their letters are part of the picture.
- **The start:** Courier Sans, small, light gray, a black border, a soft shadow, no background.

## Sound

- **Clear voices** lifts the centre channel by 5 or 9 dB. **Night sound** makes loud parts quieter and quiet parts louder. The shell sends both to the engine with the film (`EngineOpen`) and on every change (`shapeSound`).
- **Shaped sound is decoded.** With either one on, Dolby Atmos in Dolby Digital Plus is not passed on untouched. With both off it is again.
- **`fade`** turns a film down for the sleep timer. The volume the viewer set stays as it is, and a new film starts at full.

## How long a film is

`duration` ends with the picture on a Mac. A sound track may run on after it: in one film of the library by 66 seconds. The film counts as ended when the picture is over.

## Stills for the recent films

When a film stops, closes or is replaced, the shell saves the position and then asks for a still on a worker thread. It is written to `stills/<film id>.jpg` in the app's data folder, and `RecentFilm.still` holds that path. The interface loads it through Tauri's asset protocol, whose scope is this folder and `covers`. A still that fails is logged and left out: the card then shows its plain background. Forgetting a film deletes its still.

## Closing

The window goes first, then the shell pauses the film, saves its place and the window's, takes the still, and says goodbye to friends. The last two run side by side and get one second at the most. Nobody has to watch any of it.

## The library

- **The folder** is `Movies & TV` in the system's Downloads folder, on every system. The shell makes it when it is missing. `SV_LIBRARY` points checks to another folder.
- **More folders** can be added, also on other drives. `Library.places` lists them, and their films are in `Library.folder` like all others. `Movies & TV` is always there, and is where arriving films go.
- **A drive that is away** keeps its folder, its covers and its places, and the place says `away`. The shell looks for drives every 3 seconds.
- **`library` returns everything at once.** The interface moves through folders, sorts and searches on its own, without asking again.
- **What is in it:** folders as folders, videos as videos. Hidden files are left out. So are folders that hold other files but no video. An empty folder is shown, but only in `Movies & TV`. Names that start with `$` belong to Windows and are left out. Folders are read eight levels deep.
- **Unfinished downloads** come with `ready: false` and cannot be opened yet.
- **Covers** are made one at a time on a worker thread, and only while no film is open. They go to `covers/` in the app's data folder. A film changed in the last 10 seconds waits, because it may still be copying.
- **Places are found by content.** A film keeps its progress when it is renamed or moved.
- **The shell watches the folder** and sends `library` at most once a second.
- **The app never changes, moves or deletes a film.**

## Sharing

- **`Share` in `contract.ts` is the exact definition.** The Rust side is `app/share/src/view.rs` and `wire.rs`.
- **`arriving`** are films on their way here, from a friend, a site or a torrent (`kind`). `duration` is 0 while nobody knows it.
- **`canStart`** means the film will most likely run through. **`hasStart`** means it can start, but may stop on the way.
- **`sending`** are films going out. `needed`: friends cannot finish without this computer. `mayLeave`: they can.
- **`quality`** is null when the host cannot make lighter copies. The button in the bar shows `lines`, or Full with `isFull`, or Auto before the first part.
- **`link`** is what the viewer's link leads to: being read, found, or failed with a reason.
- **Settings:** `name` is what friends see. `knowsTorrents` says that the words about torrents were read, so they come once.
- **In a party** play, pause and jumps go to everybody. The interface sends the same `player` commands as always, and the shell passes them on.

## Rules

- **Errors** are classified by `kind`, never by reading the message.
- **`position` events** come about 4 times a second while playing, and never while paused.
- **Subtitles:** the engine sends cues with their times well before they are due. The interface draws them against the film clock.
- **Subtitle files** found beside a film get their ids from the core, starting at 10000, so the core can choose one before the film opens and remember it later. Files the viewer adds while watching get ids from 20000, given by the engine.
- **Picture subtitles** carry a PNG as a data URL and a box in fractions of the video picture (0 to 1).
