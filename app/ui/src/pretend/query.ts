// Reads the page address, so any state can be opened directly. Everything is optional:
//
//   state=     idle, idle-empty, loading, waiting, seeking, playing, paused, ended (a next episode follows),
//              ended-last (nothing follows), error
//   library=   full, empty, denied, broken: what the library's folder holds
//              drives, away, unseen, many: with further folders, one with its drive not connected, one that may not be read, nine
//   folder=    a folder of the library, such as Northbound/Season 1, or the whole path of one elsewhere
//   search=    words in the search field
//   history=1  the page with every evening
//   about=     the title of a film anywhere in the library: its page is open
//   story=     found, episode, long, unsure, nothing, removed, unknown, off, offline, looking: what is known about it
//   online=1   the page that says what may go online     has-key  a key for TMDB is in use
//   card=      the title of a film in the library's first folder: its menu is open
//   taken=1    a film was just taken off the row
//   error=     notFound, cannotOpen, unsupported, interrupted, other
//   film=      salt, harbour, north, many (more languages than fit)
//   at=        seconds into the film
//   subs=      off, text, one, urdu, styled, long, picture, two, two-pictures, text-over-picture, picture-over-text, corners
//   open=      audio, subtitles, speed, help, details, order. Two with a comma: open=audio,details
//              inner pages by their name: second, find, look, font, allFonts, lookMore, lookSecond, sleep
//   look=      yellow, box, faint, bar, below, mono: subtitles other than the default
//   find=      what looking for subtitles online leads to, by the names in finds.ts
//   previews=  wait: the pictures for the timeline never come
//   stops=     seconds until the film stops by itself
//   jumped=    seconds: where the viewer was before a jump
//   brief=     seconds: subtitles are shown only until there
//   controls=  hidden (only together with freeze)
//   hover=     seconds: the pointer rests on the timeline there
//   scrub=     seconds: the timeline is being dragged there
//   tip=       the pointer rests on the button with this name, such as Audio
//   drop=      film, subtitle, subtitle-no-film, other: a file is held over the window
//   countdown= seconds left until the next episode
//   notice=    any short text
//   fast=      1 while something is held down
//   volume=    0 to 1        muted=1      speed=1.5      fullscreen=1      small=1
//   system=    windows or linux: with window buttons and other key names. maximized=1 goes with it
//   backdrop=  still, dark, bright, none: what stands in for the video
//   first-torrent  torrents were not explained yet
//   share=     a party or films on their way, by the names in sharing.ts
//   dialog=    start, join, room, closing, link, link-empty, torrents, which, starting, folders
//   fault=     why the open dialog could not do it
//   chat=1     the chat is open      unread=  lines not seen yet      starts=  3, 2 or 1 before the film starts
//   freeze=1   time stands still and nothing moves
import type { ErrorKind, PlayState, SubtitleLook } from '../contract'
import { describeDrop } from '../files'
import { type Dialog, type Menu, type MenuPage, pagesAbove, type Ui } from '../ui'
import { films, type FilmName, recentFilms, type SubtitleScene, subtitleScenes } from './films'
import { type FindName, finds } from './finds'
import { pretendInvite, type ShareName, shares } from './sharing'
import { filmsIn } from '../library'
import { type StoryName, stories } from './details'
import { libraries, type LibraryName, libraryPath } from './library'

const states = ['idle', 'idle-empty', 'loading', 'waiting', 'seeking', 'playing', 'paused', 'ended', 'ended-last', 'error'] as const
const errors: ErrorKind[] = ['notFound', 'cannotOpen', 'unsupported', 'interrupted', 'other']
const menus: Menu[] = ['audio', 'subtitles', 'speed', 'quality', 'help', 'order']
const pages = Object.keys(pagesAbove) as MenuPage[]
const looks = {
  mine: {}, yellow: { size: 'large', color: '#ffe27a', border: 'thick' }, box: { color: '#ffffff', border: 'none', background: 'soft' },
  faint: { size: 'tiny', border: 'none', shadow: 'strong' }, bar: { inBlackBar: true }, below: { second: 'sameBelow', font: 'Inter', bold: true },
  mono: { font: 'Courier Prime', height: 20, background: 'solid', color: '#ff8040' },
} satisfies Record<string, Partial<SubtitleLook>>
const dialogs = {
  start: { kind: 'start', path: films.salt.film.path, title: films.salt.film.title }, join: { kind: 'join', invite: pretendInvite, copied: true }, room: { kind: 'room' }, closing: { kind: 'closing' },
  link: { kind: 'link', link: 'https://archive.org/download/salt-country/Salt.Country.2021.2160p.mkv' }, 'link-empty': { kind: 'link', link: '' }, torrents: { kind: 'torrents', from: null }, which: { kind: 'which' }, starting: { kind: 'starting', id: films.salt.film.id }, folders: { kind: 'folders' },
} satisfies Record<string, Dialog>
const drops = { torrent: 'Northbound.S01.torrent', film: 'Harbour.Lights.2019.2160p.mkv', subtitle: 'Salt.Country.2021.eng.srt', 'subtitle-no-film': 'Salt.Country.2021.eng.srt', other: 'Holiday budget.pdf' }

export interface Scene {
  state: PlayState
  film: FilmName
  hasRecent: boolean
  library: LibraryName
  error: ErrorKind
  position: number | null
  subtitles: SubtitleScene | null
  volume: number
  muted: boolean
  speed: number
  fullscreen: boolean
  maximized: boolean
  backdrop: 'still' | 'dark' | 'bright' | 'none'
  frozen: boolean
  tip: string | null
  look: Partial<SubtitleLook>
  previews: boolean
  find: FindName
  share: ShareName
  knowsTorrents: boolean
  story: StoryName | null
  hasKey: boolean
  ui: Partial<Ui>
}

export function readScene(search: string): Scene {
  const query = new URLSearchParams(search)
  const choice = <T extends string>(name: string, options: readonly T[], otherwise: T): T => {
    const value = query.get(name)
    if (value === null) return otherwise
    // A typing mistake should not pass for a checked state.
    if (!options.includes(value as T)) throw new Error(`?${name}=${value} is not known. Use one of: ${options.join(', ')}`)
    return value as T
  }
  const number = (name: string) => (query.has(name) ? Number(query.get(name)) : null)

  const state = choice('state', states, 'idle')
  const ended = state === 'ended' || state === 'ended-last'
  const film = choice('film', Object.keys(films) as FilmName[], state === 'ended' ? 'north' : 'salt')
  const open = query.get('open')?.split(',') ?? []
  const unknown = open.find((name) => !['details', ...pages, ...menus].includes(name))
  const page = pages.find((page) => open.includes(page)) ?? null
  if (unknown) throw new Error(`?open=${unknown} is not known. Use: details, ${[...pages, ...menus].join(', ')}`)
  const drop = query.has('drop') ? choice('drop', Object.keys(drops) as (keyof typeof drops)[], 'film') : null
  const frozen = query.has('freeze')
  const card = libraries.full.folder.films.find(({ title }) => title === query.get('card'))
  if (query.has('card') && !card) throw new Error(`?card=${query.get('card')} is not in the library's first folder.`)

  const about = query.has('about') ? filmsIn(libraries.full.folder).find(({ title }) => title === query.get('about')) : null
  if (about === undefined) throw new Error(`?about=${query.get('about')} is not in the library.`)

  return {
    state: ended ? 'ended' : state === 'idle-empty' ? 'idle' : state,
    film,
    hasRecent: state !== 'idle-empty',
    library: choice('library', Object.keys(libraries) as LibraryName[], state === 'idle-empty' ? 'empty' : 'full'),
    error: choice('error', errors, 'cannotOpen'),
    position: number('at'),
    subtitles: query.has('subs') ? choice('subs', Object.keys(subtitleScenes) as SubtitleScene[], 'off') : null,
    volume: number('volume') ?? 0.8,
    muted: query.has('muted'),
    speed: number('speed') ?? 1,
    fullscreen: query.has('fullscreen'),
    maximized: query.has('maximized'),
    backdrop: choice('backdrop', ['still', 'dark', 'bright', 'none'], 'still'),
    frozen,
    tip: query.get('tip'),
    look: looks[choice('look', Object.keys(looks) as (keyof typeof looks)[], 'mine')],
    previews: query.get('previews') !== 'wait',
    find: choice('find', Object.keys(finds) as FindName[], 'found'),
    share: choice('share', Object.keys(shares) as ShareName[], 'none'),
    knowsTorrents: !query.has('first-torrent'),
    story: query.has('story') ? choice('story', Object.keys(stories) as StoryName[], 'found') : null,
    hasKey: query.has('has-key'),
    ui: {
      menu: card ? 'film' : page ? (page === 'sleep' ? 'speed' : 'subtitles') : (menus.find((menu) => open.includes(menu)) ?? null),
      page,
      card: card ?? null,
      details: open.includes('details'),
      small: query.has('small'),
      controls: query.get('controls') !== 'hidden',
      hover: number('hover'),
      scrub: number('scrub'),
      drop: drop && describeDrop([drops[drop]], drop !== 'subtitle-no-film'),
      countdown: number('countdown') ?? (frozen && state === 'ended' ? 7 : null),
      notice: query.get('notice'),
      fast: query.has('fast'),
      folder: query.get('folder')?.replace(/^(?!\/)/, `${libraryPath}/`) ?? null,
      search: query.get('search') ?? '',
      showsHistory: query.has('history'),
      about: about && { path: about.path, title: about.title, page: null, details: null, broken: false },
      showsOnline: query.has('online'),
      takenOff: query.has('taken') ? recentFilms[4]! : null,
      sleepLeft: number('stops'),
      jumpedFrom: number('jumped'),
      dialog: query.has('dialog') ? dialogs[choice('dialog', Object.keys(dialogs) as (keyof typeof dialogs)[], 'start')] : null,
      dialogError: query.get('fault'),
      chat: query.has('chat'),
      unread: number('unread') ?? 0,
      startsIn: number('starts'),
      brief: query.has('brief') ? { until: number('brief')!, back: null } : null,
    },
  }
}
