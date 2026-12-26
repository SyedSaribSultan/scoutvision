# System design: sharing a film with friends

| | |
|---|---|
| **Status** | Built on 25 December 2026: parties, sending, automatic quality, links and torrents. Tested on one Mac. **Nothing has run between two homes or on a real Windows PC yet.** Section 1a says where the app differs from this design |
| **Covers** | Sending a film, watching it while it arrives, torrents, and the watch party that sits on top |
| **Drawn in** | Figma, ScoutVision page, section 13 |
| **Evidence** | Two research reports, on watching together and on links and torrents, and the tests beside them. They are working papers and not part of the public copy |

## 1. The answer first

- **Yes, we can stream to friends.** The best way is to send the real file in pieces and let them play it while it arrives.
- **Streaming and downloading are the same thing here.** The only difference is which piece is sent next.
- **Everyone who has a piece passes it on.** You send each piece about once, not once per friend.
- **You may leave early.** As soon as every piece is with somebody, the friends finish among themselves.
- **You watch in 4K, each friend in what their line carries.** Your Mac makes lighter copies while you watch. Each friend's app picks the best one that arrives in time, every 4 seconds anew (section 4a).
- **No server of ours, no account, no monthly cost.**

**What it means for an 8.5 GB film, when all four homes upload at 30 Mbps**

| Way | All three friends have it after |
|---|---|
| One friend after the other, or an ordinary torrent program between you | 1 hour 53 minutes |
| **This design, in theory** | 38 minutes |
| **This design, with the 8 to 18 % we lost in the tests** | 41 to 45 minutes |

## 1a. As built, and its limits

The rest of this page is the design from before building. Where the two differ, this section counts.

**Where it lives:** `app/share` holds the links, pieces, party, automatic quality, web links and torrents. `app/shell/src/together.rs` connects it to the app. `app/maker` builds the ffmpeg that makes the lighter copies.

| In the design | In the app |
|---|---|
| The lighter copies come from each engine | One small ffmpeg 9.1 that comes with the program, on Mac, Windows and Linux |
| Sound in every language, as its own stream | One stereo track inside the picture's parts: the one the host picked |
| A step with sound only | Not built. 240 is the lightest |
| Disc subtitles go as small pictures | Not sent with lighter copies. Text subtitles are |
| One copy only on battery | Not built |
| After 30 seconds without the host, a friend takes over | Not built. The friends' apps look for the host again and again |
| A friend who has the same film helps to send it | Not built. Nothing is sent to them, and they send nothing |
| Sending goes on quietly with the window closed | The window is minimised, and the app closes by itself when all is sent |

**Other limits**

- **A party has four people at most:** the host and three friends.
- **No lighter copies** for films in Dolby Vision profile 5, or without sound. Friends then get the film itself.
- **On Linux** lighter copies need a video chip that can write H.264 or HEVC: Intel, AMD or NVIDIA. Without one, films go out as they are.
- **HDR on Windows** needs a graphics card that can write 10-bit HEVC. Without one, there are no lighter copies of an HDR film.
- **Switching quality** between the film itself and a lighter copy can put the subtitle choice back to the usual rule.

## 2. Why not a screen share

| | Screen share | Pieces of the real file |
|---|---|---|
| **Picture and sound** | Re-made live. Dolby Vision and Atmos are lost | Untouched. Each friend gets the best their device can show |
| **Your upload** | Once for every friend | About once in total, when friends can pass pieces on |
| **A short dip in the internet** | Blur or a freeze at once | Hidden by what has already arrived |
| **Afterwards** | Nothing is left | The film is in their library, if they want it |
| **What it needs** | Enough upload for the re-made picture | Enough upload for the film, or some patience |

- **A screen share wins in one case:** your upload is slower than the film, and nobody wants to wait.
- **Automatic quality takes that case too.** Lighter copies travel in parts like the film itself, so they wait in store on the friend's side. A dip in the internet that would freeze a screen share is not seen.

## 3. The three choices a friend sees

| Choice | In plain words | When it is offered |
|---|---|---|
| **Watch now** | "Starts in a few seconds, in automatic quality" | Always, down to a line of about 0.3 Mbps. It is the full film when that arrives at least 1.4 times as fast as it plays |
| **Start later, in full quality** | "Ready to start in 25 minutes. It keeps arriving while you watch" | The full film arrives slower than that. The app works out the earliest safe start |
| **Get it first** | "Ready in 1 hour 10 minutes" | Always |

- **Keep or clear away:** one tick, "Keep it in my library afterwards". It is on for Get it first, and off for Watch now.
- **The app picks the best choice** and marks it. The friend can press another one.
- **Numbers come from the first ten seconds of real sending.** There is no speed test to run.

**The sums behind it**

- `F` film size, `D` its length, `r = F / D` its rate, `N` the friends still missing it. `U` is your upload, `S` the uploads of everybody together, yours included.
- **Speed each friend can count on:** `R = min(U, S / N)`, and never more than their own download.
- **Watch now in full quality** when `R ≥ 1.4 r`. Below that, Watch now means automatic quality.
- **Start later:** wait `1.15 × F / R − D`. Then the last piece lands before it is needed.
- **Get it first:** `1.15 × F / R`.
- **1.15 and 1.4 come from the tests.** They get tuned after the first real evening.

## 4. The parts

```
 YOU                                         ALI, SARA, OMAR
┌──────────────────────────────┐            ┌──────────────────────────────┐
│ INTERFACE  invite, progress  │            │ INTERFACE  join, choose, wait│
├──────────────────────────────┤            ├──────────────────────────────┤
│ SHELL      commands, events  │            │ SHELL                        │
├──────────────────────────────┤            ├──────────────────────────────┤
│ SHARE      new Rust crate    │            │ SHARE                        │
│  room      who, clock, chat  │◄──────────►│  room                        │
│  pieces    what goes next    │◄──────────►│  pieces ──► local address    │
│  links     iroh, encrypted   │   direct   │  links          │            │
├──────────────────────────────┤            ├─────────────────▼────────────┤
│ LIBRARY    your film, as is  │            │ PLAYER   plays that address  │
└──────────────────────────────┘            └──────────────────────────────┘
          every friend is also linked to every other friend
```

| Part | Job | Choice | Why |
|---|---|---|---|
| **Links** | Find each other, get through home routers, encrypt | [iroh](https://github.com/n0-computer/iroh) 1.7 (MIT or Apache-2.0) | Stable since 1.0. Direct links, with a slow free relay as the fallback |
| **Pieces** | Decide what goes to whom, check it, write it | Our own, about 300 lines in the test | The two ready ones do not fit, see below |
| **Torrents** | Fetch magnet links and `.torrent` files | [librqbit](https://github.com/ikatson/rqbit) 9.1 (Apache-2.0) | Best fit for strangers' torrents. It ends in the same local address |
| **Local address** | Let the player read a film that is not complete | Our own small server on `127.0.0.1` | A read of a missing part waits, and that part jumps the queue |
| **Room** | Who is here, shared clock, play and pause, chat | Our own messages over the same links, with the timing rules of [Open Watch Party](https://github.com/edde746/openwatchparty) | The links exist anyway. No outside service sees the film's title, and no permission is needed while the app is private |

**Why our own piece exchange**

- **librqbit fetches in order.** All friends ask for the same piece at the same moment. In our test you sent 3.00 copies and the friends passed on nothing: 30.4 seconds, where ours took 12.
- **iroh-blobs asks one source after another**, and its own readme says it is not ready for production.
- **What we lose:** friends with Plezy or other Open Watch Party apps cannot join. All of yours will use ScoutVision, so this costs little.

## 4a. Automatic quality

**In one line:** you send what each line can carry, they never see a spinner, and your own picture stays untouched.

**The qualities**

| Quality | At most | Really used, in three films | Picture and sound |
|---|---|---|---|
| **Full** | As the film is | 8 to 80 Mbps | The untouched file. Dolby Vision, Atmos |
| **1080** | 6 Mbps | 0.9 to 2.2 | HDR stays HDR. Stereo |
| **720** | 2.5 Mbps | 0.5 to 1.4 | The same |
| **480** | 1 Mbps | 0.3 to 0.8 | The same |
| **360** | 0.45 Mbps | 0.2 to 0.5 | The same |
| **240** | 0.18 Mbps | 0.24, sound included | For the worst lines |
| **Sound only** | 0.05 Mbps | Not tested | The last picture stays, dimmed. "The picture comes back with your internet" |

**What a friend can choose:** **Automatic** (from the start), **Full**, **Save data** (never above 480). The player says what is on: "Automatic, 1080 now".

**On your side: making the copies**

1. **The film is read and decoded once**, by the video chip. All copies come out of that one pass, cut into parts of 4 seconds at the same moments.
2. **Only what somebody needs is made.** Three friends on 720 cost one copy. Nobody on 480 means that no 480 is made.
3. **It runs ahead of the party**, up to 4 times as fast as the film plays, and rests when 10 minutes are ready.
4. **The parts are kept until the party ends**, so a late friend or a jump back costs nothing. All five for a two-hour film take about 4 GB. Without that space, only the last 30 minutes are kept.
5. **Every part goes on the signed list** with its fingerprint. Friends pass parts on to each other exactly like pieces of the film.

**Sharing out your upload**

- Your upload is the limit: 80 % of it may be used.
- **A quality costs its rate about once**, however many friends watch it, as long as they can pass parts on. For friends who cannot, it costs once each.
- **Everybody starts on the lightest.** Then the friend with the poorest picture is raised a step, again and again, until your upload or their line is full.
- **Friends are brought together when it saves a copy.** Three on 720 beat one on 1080, one on 720 and one on 480.
- **A change upwards waits 10 seconds**, so nobody is moved back and forth.

| Your upload | Three friends with good lines get |
|---|---|
| **2 Mbps** | 480 or 720 |
| **5 Mbps** | 720, or 1080 in quiet scenes |
| **10 Mbps** | 1080 |
| **Film's rate × 1.75 and more** | The full film, when they pass it on |

**On the friend's side: choosing**

- **The app chooses, not the player.** The player asks this computer for part 12 and gets the best version of it that has arrived. The choosing is the same code on Mac and Windows.
- **Every part carries its own picture settings.** Otherwise the Windows engine keeps those of the first quality, and the picture breaks at the first change. The maker writes them into each part, so the parts are the same for everybody.
- **The first part is always the lightest**, so the film starts at once and climbs within seconds.
- **The less in hand, the more careful.** Under 8 seconds in hand, a part may use 40 % of the line. Up to 20 seconds, 65 %. Above that, 85 %.
- **Two minutes are kept in hand.** That is what makes a dropped connection invisible.
- **A part that comes too slowly is given up** for the lightest one, if that saves the picture.
- **With time in hand, weak parts not yet watched are fetched again**, better.
- **The size of every part is on the list**, so nothing is guessed. A quiet scene may come in 1080 on a line that carries only 720 in a chase.

**States of a friend's quality**

| State | What the person sees | Leaves when | Goes to |
|---|---|---|---|
| **Starting light** | "Starts in a few seconds" | 8 seconds are in hand | Climbing |
| **Climbing** | The picture gets sharper | The line is full, or the best is reached | Holding |
| **Holding** | Nothing. The menu says "Automatic, 1080 now" | The line or your upload changes | Climbing, Dropping |
| **Dropping** | A softer picture, no stop | The line carries it again | Holding, Sound only |
| **Sound only** | "The picture comes back with your internet" | 8 seconds of picture are in hand | Climbing |
| **Empty** | "Waiting for the internet. Your place is kept" | 8 seconds are in hand | Starting light |
| **Full chosen, too slow** | "The full film comes in too slowly" with **Go automatic** and **Wait 6 minutes** | They choose | Climbing, Paused |

**States of the maker**

| State | Leaves when | Goes to |
|---|---|---|
| **Not needed** | A friend cannot take the full film | Making |
| **Making** | 10 minutes are ready, or it is too slow | Resting, Falling behind |
| **Resting** | Less than 5 minutes are ready, or someone jumps | Making |
| **Falling behind** (slower than 1.2 times playing speed: hot, on battery, busy) | One quality fewer helps, from the top down | Making, One quality |
| **One quality** | There is room again | Making |
| **Cannot make any** (no fitting video chip) | Another person in the party has the whole film and a chip that can | Not needed. Otherwise friends choose between Full and Start later |

**What still has to be right**

- **Your own film comes first.** The maker works at low priority and rests when the player drops a picture.
- **On battery** it makes one copy only, and says so once.
- **Sound:** every friend may listen in another language. So sound travels as its own stream, beside the picture.
- **Subtitles** in text go first and whole. Those that are pictures go as the small pictures the app already draws.
- **A lighter copy never enters the library.** With "Keep it" ticked, the full film follows in the background, after the party or when there is room beside it. The card says when it will be whole.
- **In step:** all qualities share one clock, so the party does not notice who watches what.

## 5. How pieces travel

1. **A film is cut into pieces.** 1 MB for files under 4 GB, 4 MB above that.
2. **Every piece has a fingerprint** (BLAKE3). Your Mac reads films at 5 GB a second for this, so a 52 GB disc film takes about 10 seconds. Sending starts at once, because the list travels as it is made.
3. **Only the first sender's list counts.** A piece from anyone else is checked against it. A damaged or false piece is thrown away and that link is closed.
4. **The receiver says what it has. The sender picks.** This is the key rule. The sender knows what it already gave to others, so two friends never get the same piece early.

**The order in which a sender picks**

1. **Due soon:** a piece the friend will play within the next stretch, about two minutes.
2. **Rare:** the piece the fewest others have. Ties go to the earliest in the film.
3. **Nothing left to give:** say so, and ask again when something new has arrived.

**Three rules the tests forced on us**

| Rule | What happened without it |
|---|---|
| **A slow sender is not asked for pieces that are due soon.** Slow means three times slower than the best link | One dead-slow friend held the first piece, and the film took 43 seconds to start |
| **A late piece may be asked for a second time, only from a quick sender** | Two slow friends took both chances, and the film never started |
| **The last pieces are fetched twice at the end** | One slow link holds up "finished". The price is 2 to 7 % sent for nothing |

**Being a good guest on everyone's internet**

- **Uploading takes at most 80 %** of what the line can do, so calls stay clear. One setting changes it.
- **During a party** the film's pieces give way to the room's own messages.
- **Friends are told** that they help to pass the film on, and can switch it off.

## 6. Getting through to each other

| Situation | How often | What we do |
|---|---|---|
| **Same home** | When you visit | The link stays inside the home and is as fast as the Wi-Fi |
| **Direct between homes** | About 9 in 10 by iroh's own count. A study of a similar method found 7 in 10 | Normal case |
| **No direct link between two people** | The rest | Their pieces go through a third friend who reaches both. The free relay carries messages and the odd piece, slowly |
| **No direct link to anyone** | Rare | Say so plainly: "Your network blocks direct links. Try a phone hotspot, or get the film another way" |

- **Four people have six links.** The film arrives as long as everyone reaches one person who has it.

## 7. The states

Every state has a name, a reason and a way out. A screen exists for each one a person can see.

### 7.1 A film on its way (receiver)

```
 Offered ──► Checking space ──► Waiting for a sender ──► Arriving ──► Final check ──► Ready
    │              │                    ▲    │              │              │
 Declined     Not enough space          └────┴── Paused ◄───┘        Bad pieces: back to Arriving
```

| State | What the person reads | Leaves when | Goes to |
|---|---|---|---|
| **Offered** | "Sarib wants to send you Salt Country. 8.5 GB" | They choose | Checking space, or Declined |
| **Already here** | "You have this film" | At once. The film id is equal | Ready |
| **Checking space** | Nothing, it takes a moment | Free space is compared with the film plus 5 GB | Waiting for a sender, or Not enough space |
| **Not enough space** | "Needs 8.5 GB. You have 3 GB free" | Space is freed, seen by itself | Checking space |
| **Waiting for a sender** | "Nobody who has it is online. It goes on by itself" | Somebody with a missing piece appears | Arriving |
| **Arriving** | "12 minutes left" | Last piece, pause, or all senders gone | Final check, Paused, Waiting for a sender |
| **Paused by you** | "Paused at 43 %" | They press Continue | Waiting for a sender |
| **Paused, no internet** | "No internet. It goes on by itself" | The internet is back | Waiting for a sender |
| **Paused, disk full** | "Your disk is full" | Space is freed | Checking space |
| **Paused, app closed** | Shown at the next start: "Going on with Salt Country" | The app opens | Waiting for a sender |
| **Final check** | "Checking" | The whole file is compared with the film id | Ready, or back to Arriving for the bad pieces |
| **Source changed** | "The film was changed on Sarib's computer" | They ask again, or remove it | Offered, or Removed |
| **Ready** | The normal film card | | |
| **Removed** | Nothing | | |

### 7.2 A film going out (sender)

| State | What you read | Leaves when | Goes to |
|---|---|---|---|
| **Asked** | "Ali would like Salt Country. 8.5 GB" | You press Send or Not now | Sending, or Declined |
| **Sending, you are needed** | "Sending to 3 friends. Stay online for 18 more minutes" | Every piece is with somebody | Sending, you may leave |
| **Sending, you may leave** | "You can close now. They will finish together, but slower" | All friends have it | Done |
| **Waiting for friends** | "Ali and Omar are offline" | A friend is back | Sending |
| **Paused by you** | "Paused" | You press Continue | Sending |
| **Film moved or changed** | "This film was moved. Find it again" | You point to it, and its id fits | Sending, or Stopped |
| **Done** | "Everyone has it" | | |
| **Stopped** | "Stopped. Ali has 60 %" | You start it again | Sending |

- **Closing the window while you are needed** asks one question: "Your friends still need you for 18 minutes." **Keep sending quietly**, or **Stop and close**.
- **Your computer stays awake** while you are needed and it has power. A closed lid still sleeps.

### 7.3 One link between two people

| State | Leaves when | Goes to |
|---|---|---|
| **Looking** | An answer comes, or 20 seconds pass | Direct, Through the relay, or Out of reach |
| **Direct** | Silence for 15 seconds | Lost |
| **Through the relay** | A direct path is found. The search never stops | Direct |
| **Lost** | Tried again after 1, 2, 4, 8, then every 15 seconds | Looking |
| **Out of reach** | The network changes, or a minute passes | Looking |
| **Closed for bad pieces** | Not again in this session | |

### 7.4 Playing a film that is still arriving

| State | What the person reads | Leaves when | Goes to |
|---|---|---|---|
| **Collecting the start** | "Starts in about 20 seconds" | The first 30 seconds, the last piece and the film id's three samples are here | Playing |
| **Playing** | The normal player. The timeline shows what is here | The next 2 seconds are missing | Waiting for a piece |
| **Waiting for a piece** | "Getting the next part" | 10 seconds are here again | Playing |
| **Jumped ahead** | "Getting this part" | 10 seconds from the new place are here | Playing |
| **Falling behind**, only with Full chosen | "Coming in slower than it plays" with **Go automatic** and **Wait 6 minutes** | They choose | Playing, or Paused |
| **Nobody has the rest** | "Everyone who has the rest is offline. Your place is kept" | A sender is back | Waiting for a piece |

### 7.5 The party

| State | Leaves when | Goes to |
|---|---|---|
| **Open** | The first friend joins | Gathering |
| **Gathering** | Everyone is Ready, or the host starts without someone | Counting |
| **Counting** (3, 2, 1) | The shared moment arrives | Playing |
| **Playing** | Someone pauses, or a player runs dry for half a second | Paused, or Waiting for one |
| **Paused** ("Ali paused") | Anyone presses play | Counting, in short form |
| **Waiting for one** ("Waiting for Sara") | Sara is ready, or 15 seconds pass | Playing. Sara catches up alone, and cannot hold the room again for a minute |
| **Host gone** | The host is back within 30 seconds, or not | Same state. After 30 seconds the longest-present friend is host |
| **Ended** | The host ends it, everyone leaves, or 24 hours pass | |

**One person in the party:** Joining → Same film? → Choosing how to get it → Getting it → Ready → In step → Catching up → Dropped (the seat is kept 5 minutes) → Left.

### 7.6 Rules that hold in every state

1. **A film enters `Movies & TV` only when it is whole and checked.** Until then it lives in a hidden folder on the same disk.
2. **Nothing is written over a film you already have.** Same name, other content: the new one gets "(2)".
3. **Nothing is sent without a yes** from the person who owns the film.
4. **Only people in the party can ask**, and only for the film on offer. They never see the rest of the library.
5. **Closing, crashing or losing power costs at most the pieces on their way.** A note on disk lists what is here, and it is written after the piece itself.
6. **Leaving a party never stops a film that is arriving.** Stopping a film never closes the party.
7. **No state is a dead end.** Each one moves on by itself or has a button.

## 8. Everything that can go wrong

| What happens | What the app does |
|---|---|
| **You close the laptop halfway** | Friends share what they have. If pieces are missing, the film waits for you and goes on by itself |
| **A friend joins late** | They get pieces from everyone at once. The others are not slowed on purpose: the due pieces still go first |
| **A friend leaves halfway** | Their pieces are given to somebody else. What only they had is sent again |
| **A friend has a very slow line** | They are not waited for by the others' downloads. In a party, the 15-second rule applies |
| **A friend's upload is close to nothing** | They only receive. You send more, and the times shown get longer |
| **Two friends sit in one home** | The film comes in once and crosses the Wi-Fi |
| **A friend already has the same file** | Nothing is sent. They become a second sender from the first second |
| **A friend has another cut** | The three answers of section 11 in Figma. "Get Sarib's copy" is added to them |
| **You start sending a second film** | It waits its turn. The film a party is watching always goes first |
| **A series** | Episodes go in order. Each one can be watched as soon as it is ready |
| **The film is itself still arriving at yours** | Allowed for pieces already checked. A second step, not in the first build |
| **The invite is forwarded to a stranger** | Joining needs the host's yes the first time. A locked party takes nobody |
| **The app versions differ** | The first message holds a version. "Ali needs the newest ScoutVision", with nothing half working |
| **The clock on a computer is wrong** | The room has its own clock. The computer's clock is never used |
| **Subtitle files beside the film** | They are small and go first |
| **The disk is slow or on a network** | Writing falls behind, so less is asked for |
| **An old Mac or PC cannot show 4K** | It gets automatic quality up to 1080 |
| **A friend is on a phone's internet** | Save data is offered first, and it says how much an hour will use |
| **Three friends, three very different lines** | Each has their own quality. The weakest never pulls down the others |
| **Your own upload drops** | All friends go down a step together, and pass on more among themselves |
| **You jump 40 minutes ahead** | The maker starts there at once. The first new part is ready after about 1 second |

## 9. Safety and honesty

- **Links are encrypted from end to end.** The free relay sees addresses and amounts, never the film or its name.
- **Friends can technically see each other's internet address.** The first invite says so in one line.
- **The invite is a key.** It holds the host's address and a secret. It is about 80 letters, so it is copied, not typed. It stops working when the party ends.
- **Finding each other uses iroh's free public service.** It learns that two computers want to talk, not why. This is the one outside service, and the first invite says so.
- **The local address** listens on this computer only, with a random secret that changes every time.
- **Names from others are cleaned** before they touch the disk. Only video and subtitle files are accepted.

**Torrents are in the public version too.** Decided on 25 December 2026. The app has no search, no list of sites and no trackers of its own. Before the first torrent it says once that strangers can see your internet address.

## 9a. Links and torrents

The viewer always brings the link. **The app has no search, no catalogue and no list of trackers.**

**How to add one:** Cmd+V, the link button at the top, or a torrent file dropped on the window. The app says what it found, with size and free space, before anything is kept.

| | A web address | A magnet link or torrent file |
|---|---|---|
| **Comes from** | One site | Many strangers |
| **How** | 4 connections, each fetching another stretch, in pieces of 1 MB | librqbit |
| **Watching while it arrives** | The start and the end come first, then what follows the player's place | The same, when it is one film. Several films go straight to the library |
| **What is fetched** | The film | Films and their subtitles. Samples start unticked, other files are left out |
| **After closing the app** | Goes on where it stopped | The same |

**Web addresses**

- **A web page is refused.** The address has to lead to the video itself.
- **Before you decide**, only the ends of the film and what a look at it needs are fetched. A film you never decided on is cleared away at the next start.
- **A link can end.** After 4 refusals in a row the app says so. A fresh link to the same film goes on where the old one stopped.
- **A site without support for parts** is read from start to end, so a jump has to wait.
- **No fingerprints:** nobody says what the right pieces are. If the site has a file of another size, the app stops and says so.

**Torrents**

- **Several films** go into a folder with the torrent's name. Nothing is written over.
- **Names are cleaned.** Paths that lead out of the folder are refused, and so are torrents with more than 5000 files.
- **Sending ends with the download.** Then the torrent is removed.

**What goes out**

| To whom | What they learn |
|---|---|
| **The site of a web address** | Your internet address and what you fetch, as with a browser. The app calls itself only "Mozilla/5.0" |
| **Strangers in a torrent** | Your internet address, and which torrent it is. They also get parts of it from you while it comes in, at most 1 MB a second |
| **The torrent's trackers and the public DHT network** | The same: they connect people who have the torrent |
| **iroh** | Nothing. It is not started for links |

- **The words about torrents** come once, before anything goes out.
- **Your router's settings are not touched**, and torrents do not search your home network.

**In the library**

- Films arrive in the hidden folder `.arriving` and move over when they are whole. Your place in a film moves with it.
- **5 GB stay free.** With less, the download pauses, and goes on by itself when there is room.

**Limits:** a rare torrent may have nobody to send it, and strangers are slower to begin than friends (section 11). No real site and no torrent from outside has been tried in the finished app at the time of writing.

## 10. What changes in the code

| Where | Change |
|---|---|
| **`app/share`** (new) | Links, pieces, room and local address. No Tauri inside |
| **`app/engine-apple`, `app/engine-mpv`** | The maker: one film in, parts in several qualities out. The video chip on a Mac, the one of the graphics card on Windows |
| **`app/core`** | A `transfers` table: film id, state, pieces here, from whom, keep or clear away |
| **Contract** | `open_film` takes a source: a file, or something arriving. New: `offer`, `accept`, `decline`, `pause_transfer`, `remove_transfer`, `party`. New channel `transfers` |
| **`app/engine-apple`** | Open an address as well as a path. Chapters and track names are read once the needed parts are here |
| **`app/engine-mpv`** | The same, and no Atmos search on something arriving |
| **Library** | A row "On its way", only while something is |
| **`Info.plist`** | Sending works with the window closed. No new permission for the internet |

## 11. What was tested on 25 December 2026

Random data, one Mac, every "home" held to a fixed upload. **Links between real homes, their delays and their routers were not part of it.** The numbers below come from the runs of the final rules. The film rate and uploads were chosen so that each run lasts under a minute.

**Sending 100 MB to three friends**

| Case | All done after | Best possible | One by one | Copies you sent |
|---|---|---|---|---|
| **Everyone uploads equally** | 11.9 s | 10.5 s | 31.5 s | 1.1 |
| **Friends upload at a quarter of yours** | 20.8 s | 18.0 s | 31.5 s | 1.8 |
| **One friend sends damaged pieces** | 15.2 s | 10.5 s | 31.5 s | 1.5 |
| **You leave after 11.5 s** | 12.0 s | 10.5 s | 31.5 s | 1.1 |
| **Sara closes the app at half, back after 2 s** | 12.3 s | 10.5 s | 31.5 s | 1.1 |
| **librqbit, everyone equal** | 30.5 s | 10.5 s | 31.5 s | 3.0 |

- In every case all files were identical to the original. Sara fetched only the 50 pieces she lacked.

**Watching live, three friends, a 42-second film**

| Your upload, against the film's rate | Friends' uploads | Starts after | Stops for |
|---|---|---|---|
| **1.4 times** | 1.4 times each | 6 s | 0 s |
| **2 times** | 0.6 times each | 9 s | 0 s |
| **3.5 times** | Almost nothing | 8 s | 0 s |
| **1.4 times** | One almost nothing, two at 1.4 | 6 to 11 s | Up to 1.6 s |
| **1.4 times** | 0.4 times each. Not enough in total | 14 s | 6 to 7 s, as expected |

**The real Mac engine, playing a film that is still arriving**

| Case | Result |
|---|---|
| **52 Mbps film in Dolby Vision, 30 seconds in hand** | Plays after 0.8 s, 20 s without a stop, still Dolby Vision |
| **8 Mbps episode, 30 seconds in hand** | Plays after 1.3 s, no stops |
| **The same with under 10 seconds in hand** | One stop of about 4 seconds. So we collect 30 seconds first |
| **A jump into a part that comes 8 s later** | Goes on 1.4 s after it arrives |
| **A jump into a part that comes 40 s later** | The same. The engine does not give up |

**A real torrent, playing in the Mac engine while it arrives**

The free film Sintel from the public torrent network, one run, download held to 4 Mbps. The film needs about 1.2 Mbps.

| Step | Result |
|---|---|
| **Start** | Picture after 17 s |
| **The next 15 seconds** | No stops |
| **A jump to 70 %, with under a fifth of the film here** | Goes on after 24 s |

- It plays, but strangers are slower to begin than friends. A torrent needs the same "Collecting" screen, and the jump needs a line that says it is fetching that part.

**Making the lighter copies, on this M3 Max**

| Case | Speed | Load |
|---|---|---|
| **Four qualities at once, from a 4K film** | 4.4 to 6.3 times playing speed | 61 to 78 % of one core, 115 to 155 MB |
| **Five, while the same 80 Mbps film plays here** | 4.4 times | The film lost 0 pictures in 25 s and never stopped |
| **Six, with a lighter 4K among them** | 2 times | 56 % of one core. Not needed, so left out |

- The first part of every quality was ready after 1.0 to 1.3 seconds.

**Watching in automatic quality, the real Mac engine, one minute of a film**

| The line | Starts after | Stops | What was shown |
|---|---|---|---|
| **20 Mbps** | 1.3 s | None | 1080 from second 4 |
| **6 Mbps, then nothing at all for 15 s, then 6 again** | 2.5 s | None | 1080, a few parts in 720 and 360 |
| **Jumping between 3, 0.4, 2.5, 0.3 and 4 Mbps** | 3.5 s | None | 360 to 1080 |
| **5 Mbps, with a jump** | 3.0 s | None | The jump took 0.5 s. That part was already here |
| **0.55 Mbps** | 8 s | None | 360 and 480 |
| **0.3 Mbps** | 10 s | None | 240 |
| **0.26 Mbps, with 10 s of nothing** | 11 s | One, 0.2 s | 240 |
| **0.3 Mbps without the 240 quality** | 14 s | One, 17 s | 360. This is why there is a 240 |

- The line was pretend and steady between its changes. Real lines also lose packets.
- Apple's player confirmed the picture sizes. The changes were not watched by eye.

**The Windows engine, on the Mac, without a picture.** 48 seconds with another quality every 4 seconds, 11 changes between 240 and 1080:

| The parts | Result |
|---|---|
| **As they are** | Broken from the first change on. With the video chip, it stood still for 4 s |
| **Each with its own picture settings** | Every quality came through, no stops, no picture errors. A jump works, with the processor and with the video chip |

- One small sound error was reported in every run. Its place and cause are not known yet.
- libmpv came from IINA. The one shipped for Windows is another build and has not played this stream.

**The finished app**, two copies on this Mac, over iroh's public service (`checks/together.sh`):

| The host's line | The film opens after | Apart from the host |
|---|---|---|
| **Not held** | about 1.4 s | 0.02 s with the film itself, 0.03 s with a lighter copy, 0.05 s after a jump |
| **Held to 1.2 Mbps** | about 2.5 s | 0.001 s after a jump |

- The film in the friend's library was identical, byte for byte.
- Copies passed on between two friends, and links and torrents from a pretend site and a pretend sender, pass in `cargo test -p scoutvision-share`.
- The owner's line was measured at 62 Mbps up and 82 Mbps down.

**Not tested:** two homes, the free relay, four computers at once, a real Windows PC, making copies on Windows, Atmos on an arriving film, a large or rare torrent, an older Mac as the maker, a whole evening.

## 12. Build order

Steps 2 to 6 are built, and tried on one Mac only. Step 1 is still open, so no "Done when" that needs another home is met.

| Step | What | Done when |
|---|---|---|
| **1. Two homes** | The test program on two computers in two homes, with one real film | It arrives whole. The speed is within 25 % of the slower line |
| **2. Get it first** | Invite, ask, send, pause, go on after closing | A friend gets a film without help from you |
| **3. Watch now, in automatic quality** | The maker, the local address, both players, the waiting states | A 4K film plays through in another home on a line of 1 Mbps |
| **4. The party** | Shared play and pause, names, chat | Four people stay within half a second for a whole film |
| **5. Watch now, in full** | The film's own pieces, played while they arrive | A 25 Mbps film plays through while it arrives |
| **6. Torrents** | librqbit behind the same states and screens | A Blender film plays while it arrives, then lands in the library |

## 13. Open

1. **The first run on a real Windows PC.** Friends have Windows and Macs (answered on 25 December 2026), and every mix has to work. The Windows version has never run on a PC, so that comes before step 2.
2. **The first party between two homes.**
3. **Installing on a friend's Mac.** It needs an Apple chip (M1 or newer) and macOS 14.4. Intel Macs cannot run it. The app is not signed by a paid Apple developer account, so macOS stops the first start. Your friend must allow it by hand in System Settings, or the account costs $99 a year.
