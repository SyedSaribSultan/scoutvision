# Testing

What is checked, how to run it, what was measured, and what still needs a person.

## The checks

Every check runs silent. None of them changes your films or the app's own data. The first run of a check also builds what it needs, so it takes longer than the time shown.

| Check | What it proves | Time |
|---|---|---|
| `cd app && cargo test -p scoutvision-core` | Film recognition, titles, track choice, resume, the films before and after, subtitle files, stills, reading the library | 1 s |
| `cd app/ui && npm run typecheck && npm test` | The interface's logic and its messages to the shell | 5 s |
| `checks/ui-render/run.sh <picture folder>` | Every state at three window sizes: page errors, overflow, clipped text, elements outside the window. Leaves the pictures to look at | 30 s |
| `checks/shell.sh` | The real app with a pretend engine: opening, saving places, restarting, errors, the recent list, marking by hand, history, sound settings, the library, the small window, closing | 20 s |
| `checks/engine-mpv.sh FILM...` | The Windows engine on a Mac, on real films, without a picture | 1 min for three films |
| `checks/linux.sh` | On Linux, on a pretend screen: the engine alone, then the real app. The film seen through the page the right way up, resizing, the small window, the desktop's media panel, closing | 1 min |
| `windows/check.ps1 -App <folder> -Film <film>` | On a Windows PC: the app starts, a film opens and can be seen through the interface, resizing, pausing, closing. Leaves pictures and the log | 1 min |
| `checks/engine/run.sh` | The real engine on films from Downloads, three at a time. They are named in `checks/engine/films.local`, which is not committed, or given as arguments | 4 min |
| `cd app && cargo test -p scoutvision-share` | Three friends getting one film, closing and going on, watching while it arrives, staying in step, strangers, automatic quality on a held line, web links, torrents. Pretend homes, a pretend site and a pretend torrent, all inside this Mac. Needs `app/maker/build.sh mac` once | 1 to 2 min |
| `cd app && cargo test -p scoutvision-share -- --ignored --nocapture` | Two homes on this Mac find each other through iroh's public service, six times. **It uses the internet** | 1 min |
| `checks/together.sh FILM` | Two copies of the real app, host and friend: invite, letting in, watching while it arrives, staying in step, chat, changing quality, the same film at the end. **It uses the internet** to find the other copy | 2 to 4 min |
| `cd app && cargo test -p scoutvision-online` | Stories and subtitles against a pretend service: matching, what goes out, refusals. With `real_ -- --ignored` the real services. **That uses the internet** | 1 s |
| `checks/links.sh FILM` | The real app with a film from a pretend site: reading the link, watching, a jump, the film in the library with its place kept | 2 min |

**More on the sharing checks**

- **`WEAK=150000 checks/together.sh FILM`** holds the host's sending to that many bytes a second, 1.2 Mbps here. The friend gets lighter copies, and the film is not kept.
- **`KEEP=1`** keeps the temporary folder with the logs of `together.sh` or `links.sh`.
- **`LINK=<address> checks/links.sh`** tries a real link instead: it reads it, watches its start and removes it. **It uses the internet.**
- **`app/maker/build.sh mac`** builds the ffmpeg for lighter copies into `app/target/maker`. `windows` does the same for Windows and needs `windows/get-tools.sh` first. It does nothing when the build is there already. `install.sh` and `windows/build.sh` call it themselves.

For a run by hand, these can be set: `SV_MUTE=1` (silent), `SV_BACKGROUND=1` (behind other windows), `SV_DATA=<folder>` (separate data), `SV_LIBRARY=<folder>` (another library), `SV_LOG=1` (every message as a line of JSON), `SV_UPLOAD=<bytes a second>` (the most that sharing may send).

## Measured on the MacBook Pro M3 Max, 22 December 2026

| Measure | Target | Result |
|---|---|---|
| Open to first picture | under 1 s | 0.2 to 0.25 s in the packed app, files already in the disk cache |
| CPU while playing 4K | under 10 % of one core | Dolby Digital Plus Atmos episode 10 %, first Dolby Vision profile 7 film 9 %, second 14 % with picture subtitles |
| CPU while nothing plays | about 0 | 0 % |
| Memory while playing | under 300 MB | Atmos episode 108 MB, first profile 7 film 168 MB. **The second profile 7 film misses it: it climbs for about 90 s, then stays between 480 and 515 MB** |
| App size | under 80 MB | 62 MB |

The second profile 7 film is an 80 Mbit/s disc copy. About 220 MB of its memory is Apple's own playback buffer. A smaller forward buffer was tried and did not help.

The Atmos episode and the first profile 7 film were measured for 10 s soon after opening, before the last engine fix. Launch to window was not measured on its own.

**The library, measured on 23 December 2026** with 36 films in 4K, 9 folders:

| Measure | Result |
|---|---|
| Making a cover, once per film | 1 to 5 s. Dark films take longest, because more moments are tried |
| Memory with every cover made, nothing playing | 32 MB |
| CPU with every cover made, nothing playing | 0 % |

**Pictures for the timeline and sound settings, measured on 25 December 2026** on five films in 4K:

| Measure | Result |
|---|---|
| A picture for the timeline while the film plays | Half come within 0.04 to 0.12 s, the slowest took 0.16 s |
| Switching clear voices or night sound | The film stands still for 0.1 to 0.5 s |

**Closing the window, measured on 26 December 2026** with the packed app, from the press to the empty screen:

| Film open | Before (0.9.0) | Now (0.10.0) |
|---|---|---|
| A 4K series episode, 20 minutes in | 1.05 s, and no still was made in time | 0.03 s |
| A Dolby Digital Plus Atmos episode, 20 minutes in | 0.84 s | 0.04 s |
| The first episode in a party | 0.8 s | 0.03 s. The app itself ends half a second later, out of sight |

It waited for an exact still, decoded in 4K. The still is now the nearest keyframe, and the window goes before anything else.

**Sharing, measured on 25 December 2026** with `checks/together.sh`, two copies of the app on one Mac:

| Measure | Good line | Held to 1.2 Mbps |
|---|---|---|
| The film opens for the friend after | about 1.4 s | about 2.5 s |
| Apart after a jump | 0.052 s | 0.001 s |
| Apart with the film itself | 0.020 s | |
| Apart with a lighter copy | 0.029 s | |
| The film in the friend's library | Identical, byte for byte | Not kept |

**The Windows engine with a lighter copy that is arriving**, on the Mac without a picture, through the app's own local address. A pretend film of 3 minutes:

| Measure | Result |
|---|---|
| Reading what the film is | 0.21 s, with length, picture and sound right |
| `checks/engine-mpv.sh`'s cases at that address | All that fit passed: start in the middle, jumps, pause, speed, sound shaping, stills, the end. Two did not fit, because the film has one subtitle track and they need two |
| Changing between 240, 360 and 480 while playing | No picture errors |
| A jump over 90 s of missing film, held to 1.6 Mbps | Stood still for 11 s |

## Not checked yet

| What | Why |
|---|---|
| Window buttons hiding with the controls, dark menus, no white flash at launch | Screen capture is not permitted for the checks |
| Media keys: play and pause, also after a film has ended, next and previous | They need a real key press |
| How clear voices and night sound sound | It needs ears. The checks prove that the film goes on and that the right setting reaches the engine |
| Fullscreen, moving the window, dropping files, both file dialogs | They need a hand on the mouse |
| How rebuilt height sound sounds | It needs ears, and speakers that play Atmos |
| The library in the real window, by eye | Screen capture is not permitted. The same pages were checked as pictures |
| The question from macOS about Downloads, and the page shown after "Don't Allow" | It needs a person to answer it |
| **The rest on a real Windows PC:** HDR, media keys, dragging the window | The picture under the interface and resizing were tried on one PC on 27 December 2026. These were not |
| **A party between two homes**, and the slow relay when no direct link is possible | It needs a second home. All sharing checks ran on one Mac |
| Sharing on a real Windows PC, and lighter copies made there | Not checked there, and the maker there has never run |
| A party of four people, or a whole film long | Only up to three friends with a small pretend film were tried |
| **Linux on somebody's own computer:** decoding and lighter copies on a graphics card, real sound, NVIDIA's driver, a Wayland desktop with two screens | It ran on a virtual computer without a graphics card |
| The `.rpm` for Intel and AMD on Fedora | The Intel and AMD `.deb` was installed and played a film on fresh Ubuntu 22.04 and 24.04 computers at GitHub (`.github/workflows/linux.yml`). On Debian 12 and Fedora 45 only the ARM packages were tried |
| Automatic quality on Linux | Its test makes a film with a Mac's video chip. The other sharing tests pass on Linux |
| DTS:X, HLG, HDR10+, Dolby Vision 5, styled ASS subtitles | No test film |

## Faults found by the checks on 25 December 2026, and mended

| Fault | Cause | Proof |
|---|---|---|
| **Changing the audio track while paused sent the film back to 0:00**, now and then | The engine was loading for a tenth of a second. On a busy Mac the app missed that, and did not put the place right | 2 in 108 before, 0 in 216 after. `checks/engine` now does it six times per film, with other films beside it |
| **Pictures on the timeline stayed black** in 0.7.0 and 0.8.0 | The app's security rule for pictures did not allow the addresses they come under. The picture check ran without that rule | The rule allows them. The picture check now runs under the app's own rule, and failed before the fix |
| **A Dolby Vision profile 7 film stood still for ever at its end**, so it never counted as finished | One sound track runs 66 seconds longer than the picture | It ends with the picture now. `checks/engine` jumps to the end of a film in two ways |

## Open fault

| Fault | Cause | Seen |
|---|---|---|
| **Changing the sound track while paused moves a Dolby Vision profile 7 film back by about half a second**, at some places | The part of the film that is loaded again begins 0.55 s late in the file, and the engine puts the paused film that much too early. Each further change moves it on by about 0.04 s. It is not the old jump to 0:00 | 3 of 4 runs with that film alone on 25 December 2026. Also in the run with all films, three at a time: 0.55 s. The check allows less than 0.5 s |

## Known limits

- **Picture subtitles** can take about a second to appear after a jump.
- **On Windows** a film in Dolby Vision profile 5 has no still and no cover, Dolby Vision is shown as HDR10, and sound is never passed raw to a receiver.
- **Sharing, links and torrents** have their own list in [SHARING.md](SHARING.md), section 1a.
- **Changing the audio track or its delay** reloads the film at the same place.
- **A subtitle file added by hand** is not remembered for the next time, and one that cannot be read says nothing.
- **A film without English subtitles** shows none until a file is added.
- **The Now Playing panel** shows previous and next in place of its 10 second jumps when the folder holds another film. macOS has room for one pair.
- **The Now Playing panel** shows the length of the whole file, also for the odd film whose sound runs on after the picture.
- **Fonts of this computer** can be chosen for subtitles. On another computer without that font, the letters fall back to a plain one.
