# System design: ScoutVision

| | |
|---|---|
| **Status** | Approved on 22 December 2026. The Mac player, the library, film pages, sharing and subtitles from the web are built. The Windows version first ran on a real PC on 27 December 2026. The Linux version is built and not yet run on one. There is no phone or TV version. The [README](../README.md) has the current state. |
| **Written** | 22 December 2026 |
| **Name** | ScoutVision. The folder keeps its first name, `media-player`. |
| **Evidence** | Four research reports. Every fact below traces to one of them. They are working papers and not part of the public copy. |

## How to read this

- **Sections 1 to 3** say what the app is, what "perfect" can honestly mean, and the one big idea.
- **Sections 4 to 8** are the design: parts, engines, the player contract, the library, the data.
- **Sections 9 to 12** cover what we reuse, the build order, speed targets and risks.
- **Section 13** lists the decisions that are yours.

## 1. What we are building

- **One app for all your media.** A player first. A Netflix-style home later, on the same foundation.
- **Top picture and sound.** Dolby Vision, HDR10, HDR10+, HLG, Dolby Atmos, DTS:X, on the best route each device allows.
- **Fast and light.** Opens instantly, sips power, small download.
- **Runs on everything.** Mac and Windows first. Phones and TVs after, without a rewrite.
- **Honest.** The app always shows what the file contains and what actually reached your screen and speakers.

## 2. What "perfect" can mean on each device

Two of your wishes hit limits that no app can remove. They belong to the platforms and to Dolby's licensing, not to our design.

- **True Dolby Vision exists only where the device has Dolby's own decoder.** Apple devices have it. Windows PCs do not expose it to any open player.
- **Full Atmos from Blu-ray audio (TrueHD) has no licensed decoder on any computer.** It reaches full quality only when the raw signal is passed to a receiver or soundbar.

This table is the honest target. It uses the formats found in your own Downloads folder.

| Format (your files) | MacBook Pro, built-in screen and speakers | Windows laptop |
|---|---|---|
| **Dolby Vision profile 8** (two films) | True Dolby Vision, through Apple's own decoder | Mapped to HDR10. Good, but not Dolby's own processing |
| **Dolby Vision profile 7** (two films) | Converted live to profile 8.1. The extra layer's brightness can be folded in | The extra layer is used (new in mpv 0.42, still has bugs), then HDR10 |
| **HDR10** (two films) | Full HDR on the XDR screen | Full HDR10 when Windows HDR is on |
| **Atmos in Dolby Digital Plus** (three series) | Real Atmos, rendered by Apple on speakers and AirPods | 5.1 on the laptop. Full Atmos through HDMI to a receiver |
| **Atmos in TrueHD** (three films) | Lossless 7.1. A rebuilt height bed is available, marked experimental | 7.1 on the laptop. Full Atmos through HDMI to a receiver |
| **DTS-HD MA** (one film) | Lossless 7.1 | 7.1, or untouched through HDMI |
| **Subtitles: PGS, VobSub, SRT** | All supported | All supported |

- **External screens on a Mac:** Apple converts Dolby Vision to HDR10 for non-Apple displays. A Mac never sends a Dolby Vision signal.
- **A Mac cannot pass TrueHD to a receiver.** Windows can.

## 3. The one big idea: one app, a different engine per device

No single playback engine is the best everywhere.

- **mpv** plays every file on every desktop. It cannot produce true Dolby Vision or object Atmos, and on a Mac it uses about three times the processor of Apple's player.
- **Apple's own player** gives true Dolby Vision, real Atmos and very low power. It exists only on Apple devices.
- **Android's player (Media3)** uses each device's own Dolby hardware. It exists only on Android.

So the app has **one interface, one shared core, and one "player contract"**. Behind that contract sits the best engine for each device. The best apps studied all work this way (Moonfin, Skrin, Plozz, Swiftfin). The one app that forces a single engine everywhere, Plezy, maintains about 145 patches to do it.

## 4. The parts

```
┌──────────────────────────────────────────────────────────────┐
│ INTERFACE   React + TypeScript, tokens from Figma            │
│ Player controls, home, library, film pages, search.          │
└──────────────────────────────▲───────────────────────────────┘
                               │ the player contract (section 6)
┌──────────────────────────────┴───────────────────────────────┐
│ SHELL   Tauri 2                                              │
│ Window, menus, shortcuts, file opening, updates.             │
│ The video is a native surface UNDER a see-through interface. │
└───────┬───────────────────────┬──────────────────────┬───────┘
        │                       │                      │
┌───────▼────────┐     ┌────────▼────────┐    ┌────────▼───────┐
│ APPLE ENGINE   │     │ MPV ENGINE      │    │ ANDROID ENGINE │
│ AetherEngine   │     │ libmpv          │    │ Media3         │
│ Mac first.     │     │ Windows, Linux. │    │ Later: phones  │
│ Later: iPhone, │     │                 │    │ and Android TV │
│ iPad, Apple TV │     │                 │    │                │
└────────────────┘     └─────────────────┘    └────────────────┘
┌──────────────────────────────────────────────────────────────┐
│ CORE   Rust, no interface code                               │
│ Now: probing, resume, titles, track choice, the library.     │
│ Later: sync.                                                 │
└──────────────────────────────────────────────────────────────┘
```

| Part | Choice | Why |
|---|---|---|
| **Interface** | React + TypeScript | Your skills and your design system carry over. One interface on five or six targets |
| **Shell** | Tauri 2 (stable) | Proven with video on Mac, Windows, Linux and Android TV. Installers of 20 to 45 MB in comparable apps |
| **Core** | Rust, with no Tauri code inside | It can later serve an Apple TV app, which Tauri cannot run |
| **Engines** | One per platform family | Section 5 |

**Why not the alternatives**

- **Flutter** is the only single codebase proven on all seven platforms. It would mean rebuilding your design system in Dart, larger installers, and a one-person engine fork for Apple TV.
- **Fully native apps** give the best feel but need three separate interfaces.
- **Building on Plozz** ties us to Swift and Apple only. We keep its engine and leave its app.

**Known costs of this choice**

- **No CSS effects on the picture.** The video is not part of the web page, so CSS cannot blur or clip it. Controls over the picture use solid or gradient scrims.
- **See-through moments.** A transparent window shows the desktop if nothing paints. Launch, first frame, fullscreen and resize each need a deliberate cover.
- **Apple TV needs its own SwiftUI interface** later. Tauri cannot run there.

## 5. The engines

### 5.1 Apple engine (Mac now; iPhone, iPad, Apple TV later)

- **What it is:** a small Swift module around AetherEngine, the open-source engine inside Plozz.
- **How it works:** FFmpeg opens the file and repackages it on the fly. Apple's own player decodes and displays it. Apple's Dolby Vision and Atmos processing therefore stay intact.
- **Options we would switch on:** profile 7 brightness folding, and the rebuilt height beds for TrueHD and DTS:X.
- **Measured by its author:** about 40 mW of graphics power for 4K HDR, against roughly 900 mW for mpv.
- **Caution:** it is eight months old, changes often, and rests on one maintainer. We pin an exact version.

### 5.2 mpv engine (Windows and Linux; fallback on Mac)

- **What it is:** libmpv, built under the LGPL licence, called directly from Rust.
- **Built on 23 December 2026** in `app/engine-mpv`, cross-compiled on the Mac by `windows/build.sh`. First run on a real PC on 27 December 2026.
- **Windows:** mpv draws into its own child surface under the interface. Windows HDR switches on automatically. Hardware decoding is on.
- **Linux, since 27 December 2026:** neither X11 nor Wayland has a place for a film under a page one can see through. So mpv opens no window there. It paints through its OpenGL interface into a surface that GTK draws first, and GTK lays the page over it, in one window. The media panel, the media keys and keeping the screen on are asked of the desktop over D-Bus, because mpv only does that for a window of its own.
- **No HDR on Linux:** that OpenGL surface has ordinary colours, so mpv maps HDR and Dolby Vision down to them. HDR would need a Wayland window that mpv owns, and that has no place under the page.
- **Packages, not an AppImage:** an AppImage would bring its own copy of the page's engine, and those often stay blank with a newer graphics driver. A `.deb` and an `.rpm` use the system's own.
- **Audio:** mpv decodes to 5.1 or 7.1. Raw Dolby and DTS through HDMI to a receiver is planned, not built.
- **On Mac:** not built. It gets added only if a file turns up that the Apple engine cannot play.

### 5.3 Android engine (later)

- **What it is:** Media3, Google's player, in a small Kotlin plugin.
- **Proven:** Skrin and Ventic already run a Tauri interface over Media3 on Android TV.

### 5.4 Choosing the engine

- **The engine is set by the device**, when the app is built.
- **On Mac:** the Apple engine only. There is no mpv fallback.
- **On Windows and Linux:** always mpv.
- **The choice is visible** in the playback details panel, never hidden.

## 6. The player contract

Every engine answers the same small set of messages. The interface never knows which engine is running.

| Group | Messages |
|---|---|
| **Commands** | open (file, start position), play, pause, stop, seek (exact or fast), set speed, set volume, choose audio track, choose subtitle track, second subtitle track, add subtitle file, audio delay, subtitle delay, set passthrough |
| **Reads** | tracks, chapters, statistics, capabilities |
| **Truth** | picture: what the file is, what was served, what the screen received. Sound: raw passthrough, system Atmos, decoded bed, or downmix |
| **Events** | loaded, playing, paused, waiting, position, duration, tracks changed, subtitle cue, ended (finished or error), audio fell back |

**Subtitles**

- **Text subtitles (SRT, simple ASS)** are drawn by the interface. They look the same on every engine and can follow your design system.
- **A useful side effect:** the interface is standard brightness, so subtitles never glare at HDR peak.
- **Picture subtitles (PGS, VobSub)** arrive from the Apple engine as images with a place and a time. The interface draws them in step with the film clock. The mpv engine draws its own.

**Playback details panel**

- One key shows the truth: source format, served format, what the display got, how the sound is delivered, dropped frames, and which engine is in use.

## 7. The library and home (after the player)

The player comes first. The library is designed now so that nothing has to be rebuilt.

**One model for every kind of media**

- **Everything is an "item" with a kind:** film, show, season, episode, video, course, lesson, artist, album, track, collection.
- **A new kind needs no new tables.** Plex, Jellyfin and Stremio all work this way.
- **Files are separate from items.** One film can have several files, on several devices.

**Sources and providers are plug-ins**

*The original plan. Posters were taken out in 0.12.0: the cards show a picture from the film.*

| Plug-in type | Job | Examples |
|---|---|---|
| **Source** | List and open files | Local folders, mounted network shares; later direct SMB, online sources |
| **Metadata** | Names, posters, cast | TMDB, the offline IMDb list, AniList for anime, MusicBrainz for music |
| **Subtitles** | Find missing subtitles | Subvault for episodes, OpenSubtitles for films with a key of the app |
| **Segments** | Intro, recap and credits times | Chapter marks, open intro databases, our own audio analysis |

**Rules taken from the best prior work**

- **Refuse to guess.** A match must score well and clearly beat every rival. Otherwise it goes to a review list with the reason.
- **A missing drive never wipes the library.** Absent files are marked missing, not deleted.
- **Home videos and courses are never matched** against film databases. They use folder order and frame thumbnails.

**Home screen rows, in order**

1. Continue watching
2. Next up (the next unwatched episode of each series)
3. Recently added
4. Collections and genres, only when they have content

**Sync between your Mac and your Windows laptop, with no server**

- **Each device writes its own small log file** into a folder that both computers share, such as one in iCloud Drive or Dropbox. No such folder is set up today: the `work` folder is on this Mac only.
- **Merge rules:** the newest resume point wins. Nothing is ever marked unwatched by accident.
- **Trakt and SIMKL** stay optional extras. They cover only films, series and anime.

## 8. Data

| Store | Holds | If lost |
|---|---|---|
| **scoutvision.db** | Resume positions, watched marks, history, settings, added folders, which cover belongs to which film | Precious |
| **covers, stills** | Pictures made from the films | Made again |
| **details, subtitles** | Stories and cast, and subtitle files taken from the web | Fetched again |

- **The database is SQLite**, in the app's data folder.
- **Sync between devices is not built.**

## 9. What we take from where

| Project | Licence | What we take | How |
|---|---|---|---|
| **AetherEngine** | LGPL-3.0 with a store exception | The whole Apple engine | Used as a library, kept as separate files |
| **mpv, libplacebo, FFmpeg** | LGPL builds | The Windows and Linux engine | Used as libraries, kept as separate files |
| **Skrin** | MIT | Matching rules, scanner rules, file probing, thumbnail method, skip ranking, merge rules, its list of webview and remote-control pitfalls | Copied with credit |
| **Ventic** | MIT | The pattern of one contract over several engines; the Android TV plugin | Copied with credit |
| **Stremio core** | MIT | The shape of the provider plug-ins | Idea and structure |
| **Rust crates** | MIT and similar | `hunch` (file names), `dolby_vision` and `hdr10plus` (probing), `rusqlite`, `walkdir`, `notify`, `fast_image_resize`, `thumbhash` | Dependencies |
| **Frame Player, Soia, Plozz, Plezy, Jellyfin, Kodi, MacLC** | GPL | Lessons and conventions only | Read, never copied |

- **Why GPL code is "read only":** copying it would force the whole app to be GPL. Keeping to ideas leaves both doors open, private or public.
- **Dolby patents:** personal use is fine. Distributing the app would need a proper look at Dolby and DTS licensing first. The app has been public since 27 December 2026. Such a look is not recorded.

## 10. Build order

Each phase ends with something you can use. No phase starts until the one before it passes.

*The original plan. Posters were taken out in 0.12.0.*

| Phase | What gets built | Done when |
|---|---|---|
| **0. Two proofs** | A: Apple engine under a Tauri window on this Mac. B: mpv under a Tauri window on a Windows PC | See the pass list below |
| **1. The player** | Open and drag in files, controls, timeline with chapters, audio and subtitle choice, all subtitle types, resume, next episode in a folder, playback details panel, shortcuts, fullscreen | You use it daily in place of Plozz and IINA |
| **2. Library base** | Folder scanning, folder browsing, frame thumbnails, Continue watching | Every kind of media can be browsed and resumed |
| **3. Poster wall and home** | File-name parsing, matching with a review list, posters, detail pages, home rows | It looks and feels like a streaming app |
| **4. Comfort** | Mac to Windows sync, skip intro and credits, subtitle download | Start on one machine, finish on the other |
| **5. More kinds** | Anime, courses, music, online sources | One home for all of it |
| **6. Phones** | Android through Tauri and Media3; iPhone and iPad | Same interface in your pocket |
| **7. TVs** | Android TV; Apple TV with its own SwiftUI interface | Same library on the sofa |

**Phase 0 pass list (tested on your own films). History: the first Windows run was on 27 December 2026**

- **A profile 7 film and a profile 8 film** play as Dolby Vision on the Mac, at full XDR brightness.
- **A Dolby Digital Plus Atmos episode** plays with real Atmos on the MacBook speakers.
- **Picture matches Plozz**, which uses the same engine, side by side.
- **Play, pause and seek** work from the web interface, with no flash of the desktop.
- **Processor use** stays under 10 % of one core for 4K HDR on the Mac.
- **On a Windows PC:** the same interface drives mpv, with HDR10 when Windows HDR is on.

**If proof A fails**

1. Use mpv on the Mac for now, and accept "mapped" Dolby Vision there.
2. Or give the Mac its own Swift window for the video, with the React interface kept for everything else.

## 11. Speed and weight targets

These are targets. Phase 0 measures them for real.

| Measure | Target |
|---|---|
| **App launch to window** | Under half a second |
| **File open to first frame** | Under one second for a local file |
| **Seek** | Under a tenth of a second |
| **4K HDR playback on the Mac** | Under 10 % of one core |
| **Idle while paused** | Close to zero processor use |
| **Memory while playing** | Under 300 MB |
| **Installer** | Under 80 MB |

- **Known trap:** a Tauri player measured 6 % processor use while idle, because the web interface kept painting. Ours stops painting when the controls are hidden.

## 12. Risks

| Risk | How likely | What we do |
|---|---|---|
| **The Apple engine has never been hosted in Tauri** | Medium | Proof A tests exactly this before anything else is built |
| **AetherEngine changes or stalls** | Medium | Pin a version. Keep the mpv engine ready as the Mac fallback. The contract hides the engine |
| **Profile 7's extra layer is imperfect everywhere** | Certain | Use the brightness-folding option. Show the truth in the details panel |
| **Windows never gets true Dolby Vision** | Certain | Best HDR10 mapping available, shown honestly |
| **Remote-control navigation in a web interface is hard** | High, but phase 7 | Skrin documented about 60 pitfalls. We start from its list |
| **Building mpv ourselves for Mac** | Only if the fallback is needed | Follow the build recipes of MPVKit and Frame Player |

## 13. Decisions

On 22 December 2026 you said to go with what is recommended. These are the recommendations taken.

| Decision | Taken | Why |
|---|---|---|
| **Start phase 0** | Yes. Proof A is built and passes | It was the one unproven part of the design |
| **Private or public** | Private at first. Public since 27 December 2026, MIT, with downloads | At first: no signing cost, no Dolby licensing question. A licensing review is not recorded |
| **Linux** | Built on 27 December 2026, as packages for Ubuntu, Mint, Debian and Fedora | For you and for friends who use it |
| **Devices after Mac and Windows** | Android TV and Android phone first, then iPhone and iPad, then Apple TV | Tauri with Media3 is already proven on Android. Apple TV needs its own interface, so it comes last |
| **The name** | ScoutVision | Chosen on 22 December 2026 |
| **Order of the next features** | Comfort and memory, a proper home, links, watching together | Chosen on 25 December 2026 |
| **Torrents** | In the public version too | Chosen on 25 December 2026. See `SHARING.md` |
| **Stories, cast and subtitles from the internet** | Yes, with a switch for each service | Chosen on 25 December 2026. Posters were built too and taken out on 27 December 2026: the cards show a picture from the film |
| **Friends without the film** | The app sends it to them, or they watch while it arrives | Chosen on 25 December 2026. See `SHARING.md` |

**Still open, because only you know them**

1. **Do you own a receiver or soundbar?** It decides whether raw Atmos passthrough on Windows is worth building early.
