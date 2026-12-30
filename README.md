# ScoutVision

A film player for the Mac that plays Dolby Vision, HDR and Atmos files the way Apple's own apps do. There are versions for Windows and Linux too. The Linux one waits for its first run on a real PC. It opens on a home with your films and where you left off. Phones and TVs may come later.

## Status

- **Phase 1, the player:** built on 22 December 2026.
- **The library:** built on 23 December 2026, version 0.2.0.
- **Previous and next, subtitles on by default:** 23 December 2026, version 0.3.0.
- **Media keys for previous and next, Escape as the way back, instant tooltips:** 23 December 2026, version 0.4.0.
- **Tags beside the title, a click on the film plays or pauses, long track names shortened:** 23 December 2026, version 0.5.0.
- **The Windows version:** first built on 23 December 2026, now version 0.13.1. First run on a real PC on 27 December 2026. The picture stayed black there up to 0.13.0, and 0.13.1 shows it. **HDR and films to and from friends are not tested there yet.**
- **Subtitle looks, clear voices, night sound, pictures on the timeline, history, sleep timer:** 25 December 2026, version 0.7.0.
- **Watching with friends, automatic quality, films from links and torrents:** built on 25 December 2026. Tested on one Mac. **Not yet run between two homes.**
- **More folders and drives, posters, film pages, subtitles from the web:** built on 25 December 2026, version 0.8.0.
- **Small window, and pictures on the timeline that really show:** 26 December 2026, version 0.9.0.
- **Skip intro, and closing at once:** 26 December 2026, version 0.10.0.
- **Hold for 2×:** 26 December 2026, version 0.11.0.
- **Posters from the web taken out again:** 27 December 2026, version 0.12.0. The cards show a picture from the film, as before. Stories and cast stay.
- **The Linux version:** 27 December 2026, version 0.13.0. Tested on Linux without a real screen or graphics card. **Not yet run on somebody's own computer.**

There is no telemetry and no account. A film goes to a friend only when you invite them and let them in. [SHARING.md](docs/SHARING.md) says what sharing, links and torrents send out.

## Download

Ready-made files are on the [releases page](https://github.com/SyedSaribSultan/scoutvision/releases/latest). The app is not signed, so the computer asks once when you first open it.

- **Mac:** the `mac-apple-silicon` zip. It needs an Apple chip (M1 or newer) and macOS 14.4 or newer.
- **Windows 10 or 11, 64-bit:** the `windows` zip.
- **Linux:** the `.deb` or `.rpm`, see [On Linux](#on-linux).

## Use it

To build it yourself on a Mac:

1. Close ScoutVision if it is open.
2. Run `./install.sh` in this folder. It builds everything and puts `ScoutVision.app` in Applications.
3. Open a film: double-click it in Finder with "Open With", drop it on the window, or press Cmd+O.
4. The first time, macOS asks whether ScoutVision may read the folder your films are in. Press Allow. macOS asks again after a reinstall, because the app is signed for this computer only.

- **Next and previous:** the buttons beside play, the keys N and P, or the media keys on the keyboard and headphones. Episodes go on into the next season.
- **Escape** goes back one step at a time, from a menu to the film, to its folder, to the first page.
- **Subtitles** are on from the start, in English. Turn them off once and they stay off. The subtitles menu has their font, size, colour and place, and can find subtitles online.
- **Through the slow parts:** hold the mouse on the film, or hold Space. It runs at 2× until you let go.
- **Missed a line?** With subtitles off, skip back and they show for that moment.
- **Voices too quiet, bangs too loud:** the sound menu has Clear voices and Night sound.
- **Doing something else meanwhile:** press S, or the button beside Fullscreen. The film goes on in a small window above your other apps. S or Escape brings the big one back.
- **Past the opening of an episode:** press "Skip intro" in the corner. It is there only when the file's chapters name the opening. Many files have no such chapter.
- **Falling asleep:** the speed menu has "Stop playing". It stops the film after a while, or at the end.
- **Watching with friends:** start a party from the film, send the invite, and let your friends in. Up to three can join. Each one gets the best quality their internet carries.
- **A film from a link:** press Cmd+V with a web address, a magnet link or an invite copied. A torrent file can be dropped on the window. The film can be watched while it arrives.

Press `?` in the app for every key.

## On Windows

1. On this Mac, run `windows/get-tools.sh` once. It fetches the compiler for Windows and libmpv, about 330 MB, into `app/target`. Nothing is installed.
2. Run `windows/build.sh`. It makes `windows/package/ScoutVision` and a zip of it.
3. On the PC, unzip it and open `ScoutVision.exe`. [READ-ME-FIRST.txt](windows/READ-ME-FIRST.txt) in the folder says the rest.

- **Dolby Vision** is shown as HDR10 there. No open player gets true Dolby Vision on Windows.
- **Sound** is decoded by the app. Raw Dolby and DTS to a receiver is not built yet.

## On Linux

For Intel and AMD computers, and for ARM computers (the files with `arm64` in the name). The packages are on the [releases page](https://github.com/SyedSaribSultan/scoutvision/releases/latest).

| Your Linux | File | Install it |
|---|---|---|
| Ubuntu 22.04 or newer, Mint 21 or newer, Debian 12 or newer | the `.deb` | `sudo apt install ./ScoutVision-*-linux-x64.deb` |
| Fedora | the `.rpm` | `sudo dnf install ./ScoutVision-*-linux-x64.rpm` |

- **HDR and Dolby Vision** are turned into ordinary colours there. The film plays on every screen, but never in HDR.
- **The app uses X11**, also on a Wayland desktop, because Wayland does not let a window stay above others or choose its place.
- **To build it,** run `linux/get-tools.sh` once and then `linux/build.sh`, on Ubuntu 22.04.

## The library

- The library is the folder **`Movies & TV`** in your Downloads. ScoutVision makes it when it is missing.
- **More folders and drives** can be added with the drive button at the top, "Where your films are". A drive that is not connected keeps its place, and its films play again when it is back.
- **Folders are folders, videos are videos.** Put a show in a folder and its seasons in folders inside it.
- New files show up by themselves. Pictures for them are made while nothing plays.
- Films keep their place when you move or rename them.
- ScoutVision never changes, moves or deletes your films.

- **Every film has a page** with its story, cast and picture quality. Right-click a film to open it. The globe button at the top says what may go online, with a switch for each.

## What is in this folder

| Item | What it is |
|---|---|
| [app/ui](app/ui) | The interface: React and TypeScript |
| [app/shell](app/shell) | The app around it: window, menu bar, opening files, saving places. Tauri and Rust |
| [app/core](app/core) | The rules: recognising films, titles, choosing tracks, resume, next episode. Rust, no window code |
| [app/share](app/share) | Parties, sending films, automatic quality, links and torrents. Rust, no window code |
| [app/online](app/online) | Stories, cast and subtitles from the web. Rust, no window code |
| [app/maker](app/maker) | Builds the small ffmpeg that makes lighter copies of a film |
| [app/engine-apple](app/engine-apple) | The video engine on Apple devices: a Swift layer over AetherEngine |
| [app/engine-mpv](app/engine-mpv) | The video engine on Windows and Linux: Rust over libmpv |
| [windows](windows) | Building the Windows version on a Mac, what goes into its folder, and its check for a real PC |
| [linux](linux) | Building the Linux version on Linux: libmpv, the packages, and the licences that go into them |
| [checks](checks) | The automatic checks. [docs/TESTING.md](docs/TESTING.md) says how to run them |
| [docs/CONTRACT.md](docs/CONTRACT.md) | The messages between interface, shell and engine |
| [docs/SYSTEM-DESIGN.md](docs/SYSTEM-DESIGN.md) | The full design: parts, engines, library, build order, risks |
| [docs/SHARING.md](docs/SHARING.md) | Watching with friends, automatic quality, links and torrents: how it works, what goes out, what was measured |
| [LICENSE](LICENSE) | MIT |

The build plan, the first proof and the research reports are working papers. They are not part of the public copy.

**The look** is designed in Figma, on the ScoutVision page of the sarib-design-system file. `app/ui/src/styles/tokens.css` holds the same values under the same names. Change both together.

## The design in five lines

- **One interface** in React, in a Tauri shell.
- **One shared core** in Rust for files, library and sync.
- **One player contract**, with the best engine behind it on each device.
- **Apple devices** use Apple's own Dolby Vision and Atmos through AetherEngine.
- **Windows and Linux** use mpv.

## Next

1. The rest of the checks on a real Windows PC: HDR, media keys, and films to and from friends.
2. The first party between two homes.
3. The first run on somebody's own Linux computer, with a graphics card.
4. More for the home screen, drawn in Figma section 12 and not built: My list, Pick for tonight.

## Licence

MIT, see [LICENSE](LICENSE). The engines and helper programs keep their own licences: AetherEngine on Apple devices, and elsewhere libmpv and ffmpeg with what they are built from. The texts are in [windows/licences](windows/licences) and [linux/licences](linux/licences).
