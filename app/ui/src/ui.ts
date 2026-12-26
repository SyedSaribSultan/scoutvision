// What the page knows besides the film: what is open, what is shown, and the lists from the shell.
import type { FilmDetails, FilmPage, Library, Neighbour, RecentFilm, Settings, Share, View } from './contract'
import type { DropKind } from './files'

/** Only one is open at a time. Any press outside and Escape close it. */
export type Menu = 'audio' | 'subtitles' | 'speed' | 'quality' | 'help' | 'order' | 'film'

/** A page inside a menu, and the page around it. Null is the menu's first page. */
export const pagesAbove = {
  second: null, find: null, look: null, font: 'look', allFonts: 'font', lookMore: 'look', lookSecond: 'lookMore', sleep: null,
} as const satisfies Record<string, string | null>
export type MenuPage = keyof typeof pagesAbove

/** When the film stops by itself. `at` is a time on the computer's clock, in milliseconds. */
export type Sleep = { kind: 'end' } | { kind: 'episodes'; left: number } | { kind: 'time'; at: number; minutes: number }

/** The film a card stands for, for its menu. */
export interface CardFilm { path: string; title: string; watched: boolean }

/** A question in the middle of the window that the viewer asked for. Those that friends bring about come from `share`. */
export type Dialog = { kind: 'start'; path: string; title: string } | { kind: 'join'; invite: string; copied: boolean } | { kind: 'room' } | { kind: 'closing' }
  /** `link` is what was copied. `torrents` explains them once, before anything goes out. */
  | { kind: 'link'; link: string } | { kind: 'torrents'; from: { link: string } | { path: string } | null }
  /** Waits until a film from a link can start. */
  | { kind: 'starting'; id: string }
  /** Every folder the library is made of. */
  | { kind: 'folders' }
  /** Which film or series the page that is open is about. */
  | { kind: 'which' }

export interface About { path: string; title: string; page: FilmPage | null; details: FilmDetails | null; /** The file could not be read. */ broken: boolean }

export interface Ui {
  /** False until the shell has said what it is doing. */
  ready: boolean
  menu: Menu | null
  page: MenuPage | null
  /** Whose menu is open, while `menu` is "film". */
  card: CardFilm | null
  /** The details panel stays open while the film runs, so it is not a menu. */
  details: boolean
  controls: boolean
  fullscreen: boolean
  /** Only the film, in a small window above the other apps. */
  small: boolean
  /** Only told where the page draws the window buttons, for the middle one. */
  maximized: boolean
  /** The time under the finger while the timeline is dragged, in seconds. */
  scrub: number | null
  /** The time under the pointer, in seconds. */
  hover: number | null
  drop: { kind: DropKind; name: string } | null
  /** A short line that says what a key press did, or that something small failed. */
  notice: string | null
  /** Whole seconds until the next episode starts. */
  countdown: number | null
  nextDismissed: boolean
  sleep: Sleep | null
  /** Whole seconds until the film stops. Only in the last minute. */
  sleepLeft: number | null
  /** The film runs fast for as long as something is held down. */
  fast: boolean
  /** Where the viewer was before a big jump, for a moment after it. */
  jumpedFrom: number | null
  /** Subtitles shown only until this place, after a skip back. `back` is what comes after them. */
  brief: { until: number; back: number | null } | null
  /** How far the controls reach into the window from each edge, in pixels. */
  topInset: number
  bottomInset: number
  /** The file asked for last, to name it and try it again when it fails. */
  path: string | null
  /** Null until the shell has answered. */
  recent: RecentFilm[] | null
  /** The films before and after this one in its folder. */
  previous: Neighbour | null
  next: Neighbour | null
  /** Null until the shell has answered. */
  library: Library | null
  /** The folder that is open, by its path. Null for the library itself. */
  folder: string | null
  search: string
  /** The film just taken off the recent list, while it can be put back. */
  takenOff: RecentFilm | null
  /** Null until the shell has answered. */
  history: View[] | null
  showsHistory: boolean
  /** The film whose page is open. Each part is null until the shell has answered. */
  about: About | null
  showsOnline: boolean
  /** By the path of the film. */
  /** The fonts of this computer. Null until someone looks. */
  fonts: string[] | null
  settings: Settings | null
  /** Friends, and films on their way. Null until the shell has answered. */
  share: Share | null
  dialog: Dialog | null
  /** Why the open dialog could not do what it was told. */
  dialogError: string | null
  /** The host may put the waiting room aside before the film starts. */
  roomAside: boolean
  /** The link is read in the background, until something is found. */
  linkAside: boolean
  chat: boolean
  /** Lines the viewer has not seen yet. */
  unread: number
  /** 3, 2, 1. */
  startsIn: number | null
}

export const freshUi: Ui = {
  ready: false, menu: null, page: null, card: null, details: false, controls: true, fullscreen: false, small: false, maximized: false, scrub: null, hover: null, drop: null,
  notice: null, countdown: null, nextDismissed: false, sleep: null, sleepLeft: null, fast: false, jumpedFrom: null, brief: null, topInset: 0, bottomInset: 0, path: null, recent: null, previous: null, next: null, library: null, folder: null, search: '',
  takenOff: null, history: null, showsHistory: false, about: null, showsOnline: false, fonts: null, settings: null, share: null, dialog: null, dialogError: null, roomAside: false, linkAside: false, chat: false, unread: 0, startsIn: null,
}
