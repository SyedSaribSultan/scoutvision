// The player contract. Every engine, the shell and the interface speak these messages.
// Explained in docs/CONTRACT.md. The Rust mirror is app/core/src/contract.rs: change both together.

export type PlayState = 'idle' | 'loading' | 'playing' | 'paused' | 'seeking' | 'waiting' | 'ended' | 'error'

export interface AudioTrack {
  id: number
  /** The title written in the file, if any. */
  title: string | null
  /** ISO code as written in the file, such as "eng". */
  language: string | null
  /** Lower-case codec name, such as "truehd", "eac3", "dts". */
  codec: string
  /** Profile name when the codec has one, such as "DTS-HD MA". */
  profile: string | null
  channels: number
  /** Dolby Atmos or DTS:X heights in the track. */
  objects: 'atmos' | 'dtsx' | null
  isDefault: boolean
  isCommentary: boolean
  isDescription: boolean
}

export interface SubtitleTrack {
  id: number
  title: string | null
  language: string | null
  codec: string
  /** Text tracks take the interface's own style. Picture tracks keep the disc's look. */
  kind: 'text' | 'picture'
  isDefault: boolean
  isForced: boolean
  isHearingImpaired: boolean
  isExternal: boolean
}

export interface Chapter { title: string; start: number }

export interface Picture {
  width: number
  height: number
  /** Frames per second, 0 when unknown. */
  frameRate: number
  /** Bits per colour, such as 10. 0 when unknown. */
  bitDepth: number
  codec: string
  /** What the file is. */
  source: 'sdr' | 'hdr10' | 'hdr10plus' | 'hlg' | 'dolbyVision'
  /** Dolby Vision profile, such as "7" or "8.1". Null for anything else. */
  dolbyVisionProfile: string | null
  /** What is being shown now. */
  shown: 'sdr' | 'hdr10' | 'hdr10plus' | 'hlg' | 'dolbyVision'
}

export interface Sound {
  /** How the chosen track reaches the speakers. */
  delivery: 'untouched' | 'lossless' | 'heights' | 'reencoded' | 'decoded' | 'none'
  /** The engine's own words, for the details panel only. */
  detail: string
}

export interface TextRun { text: string; bold: boolean; italic: boolean; underline: boolean; color: string | null }

export interface Cue {
  id: number
  start: number
  end: number
  body:
    | { type: 'text'; runs: TextRun[]; /** Numpad position, 2 is bottom centre. */ align: number }
    | { type: 'picture'; src: string; x: number; y: number; width: number; height: number }
}

export type SubtitleSlot = 'main' | 'second'

export type ErrorKind = 'notFound' | 'cannotOpen' | 'unsupported' | 'interrupted' | 'other'
export interface PlayerError { kind: ErrorKind; message: string }

export type PlayerEvent =
  | { type: 'opened'; film: Film }
  | { type: 'state'; state: PlayState }
  | { type: 'position'; position: number; buffered: number }
  | { type: 'duration'; duration: number }
  | { type: 'tracks'; audio: AudioTrack[]; subtitles: SubtitleTrack[]; audioId: number | null; subtitleId: number | null; secondSubtitleId: number | null }
  | { type: 'chapters'; chapters: Chapter[] }
  | { type: 'picture'; picture: Picture }
  | { type: 'sound'; sound: Sound }
  | { type: 'firstFrame' }
  /** Replaces every cue known for that slot. */
  | { type: 'cues'; slot: SubtitleSlot; cues: Cue[] }
  | { type: 'volume'; volume: number; muted: boolean }
  | { type: 'speed'; speed: number }
  | { type: 'delays'; audio: number; subtitles: number }
  | { type: 'error'; error: PlayerError }
  /** Pressed on the keyboard, on headphones or in the system's Now Playing panel. */
  | { type: 'mediaKey'; key: 'previous' | 'next' }

export type Command =
  | { type: 'play' } | { type: 'pause' } | { type: 'toggle' } | { type: 'stop' }
  | { type: 'seek'; position: number; /** Exact lands on the frame; fast on the nearest keyframe. */ exact: boolean }
  | { type: 'speed'; speed: number }
  | { type: 'volume'; volume: number } | { type: 'mute'; muted: boolean }
  | { type: 'audioTrack'; id: number }
  /** `brief`: only for a moment, so it is not remembered as the viewer's choice. */
  | { type: 'subtitleTrack'; slot: SubtitleSlot; id: number | null; brief?: boolean }
  /** The language of a file from the web is known. */
  | { type: 'addSubtitle'; path: string; language?: string }
  | { type: 'audioDelay'; seconds: number } | { type: 'subtitleDelay'; seconds: number }
  /** From the shell alone: which of the two keys have somewhere to go. */
  | { type: 'mediaKeys'; previous: boolean; next: boolean }
  /** From the shell alone, when the setting changes. */
  | { type: 'shapeSound'; clearVoices: ClearVoices; nightSound: boolean }
  /** Quieter for the sleep timer, 0 to 1. The volume itself stays as it is. A new film starts at 1. */
  | { type: 'fade'; level: number }

export interface Film {
  /** Recognises the film by its content, so a rename keeps its place. */
  id: string
  path: string
  /** A readable name made from the file name. */
  title: string
  /** Such as "Season 1, episode 9" or "2021". Null when unknown. */
  subtitle: string | null
}
export interface RecentFilm extends Film {
  position: number
  duration: number
  watchedAt: string
  /** Path of a small picture of the frame where the viewer stopped. Null until there is one. */
  still: string | null
}
/** Another film of the same folder. Only one of the same series plays by itself after this one. */
export interface Neighbour extends Film { isSeries: boolean }
export interface Neighbours { previous: Neighbour | null; next: Neighbour | null }

/** One time a film was watched. */
export interface View {
  film: Film
  /** Path of a small picture. Null until there is one. */
  still: string | null
  startedAt: string
  /** Seconds really watched. */
  seen: number
  finished: boolean
  /** 2 when it was finished once before. */
  time: number
}

/** How far speech is lifted out of the rest. */
export type ClearVoices = 'off' | 'some' | 'more'
export type SubtitleSize = 'tiny' | 'small' | 'medium' | 'large' | 'huge'

/** A subtitle file on the web that can be taken. */
export interface FoundSubtitle {
  id: string
  /** ISO code, such as "eng". */
  language: string
  /** The versions of the film it was made for, as its maker wrote them. May be empty. */
  release: string
  /** `file`: it was made for this very file. */
  fit: 'file' | 'release' | 'other'
  isHearingImpaired: boolean
}
export type SubtitleSource = 'subvault' | 'openSubtitles'
/** Why there are no subtitles from the web. `off` is the viewer's own switch. `limit` ends with the day. */
export type SubtitleTrouble = 'off' | 'noKey' | 'wrongKey' | 'limit' | 'noAnswer' | 'unusable'
/** The answer of `find_subtitles`, best match first. Empty without trouble means there are none. */
export interface SubtitleSearch { found: FoundSubtitle[]; source: SubtitleSource | null; trouble: SubtitleTrouble | null }

/** How text subtitles are drawn. Pictures from a disc only follow the size and the height. */
export interface SubtitleLook {
  /** The name of a font the app brings, or of one on this computer. */
  font: string
  size: SubtitleSize
  /** Such as "#d3d3d3". */
  color: string
  border: 'none' | 'black' | 'thick'
  shadow: 'none' | 'subtle' | 'strong'
  background: 'none' | 'soft' | 'solid'
  /** How far above the lower edge of the picture, in percent of its height. */
  height: number
  /** For films with black bars: the text goes into the lower one. */
  inBlackBar: boolean
  lineSpacing: number
  bold: boolean
  /** Colours written in the subtitle file win over `color`. */
  fileColors: boolean
  /** How the second language stands beside the first. */
  second: 'smallerAbove' | 'sameAbove' | 'smallerBelow' | 'sameBelow'
}

export interface Settings {
  audioLanguages: string[]
  subtitleLanguages: string[]
  subtitles: 'off' | 'forced' | 'on'
  /** Experimental: rebuilt height sound from TrueHD Atmos and DTS:X. */
  heights: boolean
  playNext: boolean
  volume: number
  libraryOrder: 'name' | 'newest'
  subtitleLook: SubtitleLook
  clearVoices: ClearVoices
  /** Loud parts quieter, quiet parts louder. */
  nightSound: boolean
  /** What friends call the viewer in a party. Empty until asked for once. */
  name: string
  /** The words about torrents were read once. */
  knowsTorrents: boolean
  /** May look up film details online. */
  onlineDetails: boolean
  /** May look for subtitles online. */
  onlineSubtitles: boolean
}

/** What the file and this computer know about a film. The Rust side is app/shell/src/details.rs. */
export interface FilmPage {
  path: string
  title: string
  subtitle: string | null
  isEpisode: boolean
  /** Path of a picture from the film. Null until there is one. */
  cover: string | null
  size: number
  duration: number
  /** Where it goes on. 0 for a film not started, or finished. */
  position: number
  picture: Picture | null
  audio: AudioTrack[]
  /** The languages of its subtitles, those in files beside it too. */
  subtitles: (string | null)[]
  /** How often it was watched to its end, and when that was the last time. */
  times: number
  last: string | null
}
/** The story of a film or a series, and who knows it. The Rust side is app/online/src/details.rs. */
export type FilmDetails =
  | {
    state: 'found'
    source: 'Wikipedia' | 'TVmaze' | 'TMDB'
    link: string
    title: string
    year: number | null
    genres: string[]
    story: string | null
    directors: string[]
    cast: string[]
    /** The title of the episode. */
    episode: string | null
  }
  /** `unsure`: more than one could be it. `unknown`: nobody was asked, for a video that may be a private one. `removed` by the viewer. `off` is the switch. */
  | { state: 'unsure' | 'nothing' | 'removed' | 'unknown' | 'off' | 'offline' }
/** A film or series to choose from. */
export interface FilmChoice { id: string; title: string; note: string }

/** A folder of the library, with everything in it. */
export interface LibraryFolder {
  path: string
  /** A readable name made from the folder name. */
  title: string
  /** Such as "Season 1" or "2021". Null when unknown, or when the title says it. */
  detail: string | null
  /** When the newest film in it was added, in seconds since 1970. */
  added: number
  folders: LibraryFolder[]
  films: LibraryFilm[]
}
export interface LibraryFilm {
  path: string
  title: string
  detail: string | null
  added: number
  /** False while the file is still being downloaded. */
  ready: boolean
  /** Path of a small picture from the film. Null until there is one. */
  cover: string | null
  /** 0 until the file has been read once. */
  duration: number
  /** Where it goes on. 0 for a film not started, or finished. */
  position: number
  watched: boolean
}
/** Without a folder there is a problem. Denied: the viewer told the system that the app may not look into Downloads. */
export interface Library { folder: LibraryFolder | null; problem: 'denied' | 'other' | null; places: LibraryPlace[] }
/** A folder the viewer added to the library. Its films are in `Library.folder`, under the same path. */
export interface LibraryPlace {
  path: string
  title: string
  /** "Red Drive", or "E:". Null on the computer's own disk. */
  drive: string | null
  /** Away: its drive is not connected, or the folder is gone. Denied: the system does not let the app read it. */
  state: 'here' | 'away' | 'denied'
}

export interface Snapshot {
  film: Film | null
  state: PlayState
  position: number
  buffered: number
  duration: number
  audio: AudioTrack[]
  subtitles: SubtitleTrack[]
  audioId: number | null
  subtitleId: number | null
  secondSubtitleId: number | null
  chapters: Chapter[]
  picture: Picture | null
  sound: Sound | null
  firstFrame: boolean
  volume: number
  muted: boolean
  speed: number
  audioDelay: number
  subtitleDelay: number
  error: PlayerError | null
}

/** What `sv_probe` returns. */
export interface Probe { duration: number; audio: AudioTrack[]; subtitles: SubtitleTrack[]; chapters: Chapter[]; picture: Picture | null }

export interface ExternalSubtitle {
  /** Given by the core: 10000, 10001 and so on. The engine reports the track under this id. */
  id: number
  path: string
  language: string | null
  isForced: boolean
  isHearingImpaired: boolean
}

/** What `sv_open` takes. */
export interface EngineOpen {
  path: string
  /** For the system's Now Playing panel. */
  title: string
  subtitle: string | null
  startPosition: number
  audioId: number | null
  subtitleId: number | null
  /** Subtitle files found beside the film. */
  externalSubtitles: ExternalSubtitle[]
  heights: boolean
  clearVoices: ClearVoices
  nightSound: boolean
  volume: number
  muted: boolean
}

// Sharing films and watching together. The Rust side is app/share/src/view.rs and wire.rs.

/** What a friend is told about a film before anything is sent. */
export interface FilmCard { id: string; title: string; subtitle: string | null; file: string; size: number; duration: number }

/** `nothing`: the same film is in their own library. `watch`: while it arrives. `film`: the whole film first. */
export type Wants = 'nothing' | 'watch' | 'film'
export interface Person {
  id: string
  name: string
  /** `choosing`: has the invite. `asking`: waits for the host's yes. `away`: the connection is lost, the seat is kept. */
  state: 'choosing' | 'asking' | 'getting' | 'ready' | 'away'
  wants: Wants
  /** How much of the film is there, 0 to 1. */
  have: number
}

export interface Party {
  isHost: boolean
  /** Null for a moment, until friends can find this computer. */
  invite: string | null
  myId: string
  hostName: string
  /** Null for a friend until the host has answered. */
  film: FilmCard | null
  /** `opening`: the host's film is being read, or the friend looks for the host. */
  stage: 'opening' | 'choosing' | 'asked' | 'in' | 'hostAway' | 'refused' | 'ended' | 'failed'
  /** With `opening`, 0 to 1. */
  done?: number
  /** With `refused`. */
  why?: 'no' | 'ended' | 'full' | 'theirVersionIsOld' | 'myVersionIsOld'
  /** With `failed`. */
  message?: string
  people: Person[]
  /** What every player should be doing. `by` pressed the button last, `waiting` is the person everybody waits for. */
  order: { started: boolean; playing: boolean; position: number; at: number; by: string; waiting: string | null }
  /** Milliseconds until the film starts, while it is being counted down. */
  startsIn: number
  said: { from: string; name: string; text: string }[]
}

/** A film on its way to this computer. */
export type Arriving = {
  id: string
  title: string
  subtitle: string | null
  kind: 'friend' | 'web' | 'torrent'
  /** The friend who sends it, or the site. Empty for a torrent. */
  from: string
  size: number
  /** In seconds. 0 while nobody knows, for a film from a link. */
  duration: number
  /** 0 to 1. */
  have: number
  /** Goes into the library when it is whole. */
  keep: boolean
  /** It can start now and will most likely run through. */
  canStart: boolean
  /** It can start now, but may stop on the way. */
  hasStart: boolean
  /** Seconds until then, when that is known. */
  startsIn: number | null
  /** The parts that are here, as fractions of the film. */
  spans: [number, number][]
} & (
  | { state: 'waiting' | 'paused' | 'checking' | 'whole' | 'ended' }
  | { state: 'arriving'; secondsLeft: number | null }
  | { state: 'noSpace'; needs: number; free: number }
  | { state: 'inLibrary'; path: string }
  | { state: 'failed'; message: string }
)

/** A film friends get from this computer. `mayLeave`: they can finish among themselves. */
export type Sending = { id: string; title: string } & (
  | { state: 'needed'; secondsLeft: number | null }
  | { state: 'mayLeave' | 'waiting' | 'paused' | 'changed' | 'done' }
)

/** The film a link leads to, or the films to choose from. */
export interface Found {
  id: string
  title: string
  subtitle: string | null
  /** The site. Null for a torrent. */
  from: string | null
  /** 0 while nobody knows. */
  duration: number
  films: { index: number; name: string; size: number; chosen: boolean }[]
  subtitles: number
  /** Files that are neither, and stay away. */
  others: number
  /** Bytes the disk has room for, with something left over. */
  room: number
}
export type LinkTrouble = 'notALink' | 'webPage' | 'noVideo' | 'ended' | 'noAnswer' | 'already'
/** What the viewer's link leads to. `ended`: the site no longer has the film. */
export type Link = { stage: 'looking'; torrent: boolean; seconds: number } | ({ stage: 'found' } & Found) | { stage: 'failed'; why: LinkTrouble }

/** `automatic`: the best the line carries. `full`: the film itself. `saveData`: 480 lines at most. */
export type Quality = 'automatic' | 'full' | 'saveData'

export interface Share {
  party: Party | null
  arriving: Arriving[]
  sending: Sending[]
  /** The link that is being read. One at a time. */
  link: Link | null
  /** The picture of the film it leads to, once that is known. */
  linkPicture: Picture | null
  /** For a film watched while it arrives. Null when the host cannot make lighter copies. */
  quality: {
    /** The film's id. */
    id: string
    chosen: Quality
    /** The lines of the picture now, such as 1080. Null for the film itself, and before the first part. */
    lines: number | null
    isFull: boolean
    /** The best lighter copy the host can make, in lines. */
    best: number
    canStart: boolean
    /** The parts of the lighter copies that are here, as fractions of the film. */
    spans: [number, number][]
  } | null
  /** The party's film in this computer's own library. */
  mine: string | null
}
