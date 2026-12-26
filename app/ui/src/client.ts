// The only file that talks to the shell. Inside Tauri it is the real thing. In a browser a pretend
// player answers, so the interface can be built and checked anywhere. The app itself never carries it.
import { convertFileSrc, invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { getCurrentWindow } from '@tauri-apps/api/window'
import type { Command, FilmChoice, FilmDetails, FilmPage, Library, LibraryFolder, Neighbours, PlayerEvent, Quality, RecentFilm, Settings, Share, Snapshot, SubtitleSearch, SubtitleSource, SubtitleTrouble, View, Wants } from './contract'
import type { Ui } from './ui'

export type FileDrag = { type: 'enter' | 'drop'; paths: string[] } | { type: 'leave' }
export type Stop = () => void
export type WindowButton = 'minimize' | 'maximize' | 'close'

export interface Client {
  /** `fromStart` leaves out the place where the viewer stopped. */
  openFilm(path: string, fromStart?: boolean): Promise<void>
  send(command: Command): Promise<void>
  snapshot(): Promise<Snapshot>
  /** `still` comes back as an address an image can load. */
  recent(): Promise<RecentFilm[]>
  forget(id: string): Promise<void>
  /** Takes a film off the recent list, or puts it back. Its place is kept. */
  setOffList(id: string, off: boolean): Promise<void>
  markWatched(path: string, watched: boolean): Promise<void>
  /** Every evening, newest first. Stills come back as addresses. */
  history(): Promise<View[]>
  clearHistory(): Promise<void>
  /** A small picture of the open film at that time, as an address. Whoever asks lets go of it. */
  preview(seconds: number): Promise<string>
  /** Facts from the file. Nothing goes online for them. The cover comes back as an address. */
  filmPage(path: string): Promise<FilmPage>
  /** `ask` also looks up a video whose name may be a private one. */
  filmDetails(path: string, ask: boolean): Promise<FilmDetails>
  searchDetails(words: string, series: boolean): Promise<FilmChoice[]>
  /** Null takes the details away, and they stay away. */
  chooseDetails(path: string, id: string | null): Promise<void>
  /** Opens the page the details come from. */
  openDetailsSource(path: string): Promise<void>
  hasDetailsKey(): Promise<boolean>
  /** Tries a key for TMDB and keeps it. An empty one takes the kept one away. */
  setDetailsKey(key: string): Promise<void>
  /** There is a new story. */
  onDetailsChange(listener: () => void): Promise<Stop>
  /** The names of the fonts on this computer. */
  fonts(): Promise<string[]>
  neighbours(): Promise<Neighbours>
  /** Everything in the library's folder. Covers come back as addresses an image can load. */
  library(): Promise<Library>
  /** Lets the viewer pick a further folder for the library. Fails with a sentence fit to show. */
  addFolder(): Promise<void>
  /** Takes a folder off the library. Its files stay. */
  takeOffFolder(path: string): Promise<void>
  /** Opens a folder of the library in Finder. */
  showFolder(path: string | null): Promise<void>
  /** Shows a film in Finder. */
  showFilm(path: string): Promise<void>
  openPrivacySettings(): Promise<void>
  /** The library changed on the disk, or a cover was made. */
  onLibraryChange(listener: () => void): Promise<Stop>
  getSettings(): Promise<Settings>
  setSettings(patch: Partial<Settings>): Promise<Settings>
  pickFilm(): Promise<void>
  pickSubtitle(): Promise<void>
  /** Looks for subtitles for the open film on the web. */
  findSubtitles(): Promise<SubtitleSearch>
  /** Puts one of them on the film and keeps it. Null when that worked. */
  takeSubtitle(id: string): Promise<SubtitleTrouble | null>
  /** Opens the file the key for OpenSubtitles belongs in. */
  openSubtitleKey(): Promise<void>
  openSubtitleSource(source: SubtitleSource): Promise<void>
  onEvent(listener: (event: PlayerEvent) => void): Promise<Stop>
  onFileDrag(listener: (drag: FileDrag) => void): Promise<Stop>
  setFullscreen(on: boolean): Promise<void>
  /** Reports the state now, then every change, however it came about. */
  onFullscreen(listener: (on: boolean) => void): Promise<Stop>
  /** `shape` is the film's width divided by its height. */
  setSmall(on: boolean, shape: number): Promise<void>
  startWindowDrag(): Promise<void>
  /** For the window buttons the page draws on Windows and Linux. */
  pressWindowButton(button: WindowButton): Promise<void>
  /** Reports the state now, then every change. */
  onMaximized(listener: (on: boolean) => void): Promise<Stop>
  /** The system's close, minimise and zoom buttons. */
  showWindowButtons(shown: boolean): Promise<void>

  // Sharing and watching together. What comes of it is told through `onShare`.
  onShare(listener: (share: Share) => void): Promise<Stop>
  /** Opens a party for the film at this path. */
  openParty(path: string, name: string): Promise<void>
  joinParty(invite: string, name: string): Promise<void>
  /** The friend's answer to "How would you like to watch?" */
  chooseCopy(wants: Wants, keep: boolean): Promise<void>
  letIn(id: string, yes: boolean): Promise<void>
  startParty(): Promise<void>
  /** Opens the party's film again, after somebody went back to the library. */
  openPartyFilm(): Promise<void>
  say(text: string): Promise<void>
  leaveParty(): Promise<void>
  openArriving(id: string): Promise<void>
  /** The quality for a film watched while it arrives. The player goes on at the same place. */
  setQuality(id: string, quality: Quality): Promise<void>
  pauseArriving(id: string, paused: boolean): Promise<void>
  keepArriving(id: string): Promise<void>
  removeArriving(id: string): Promise<void>
  pauseSending(id: string, paused: boolean): Promise<void>
  stopSending(id: string): Promise<void>
  /** The invite in the clipboard, or null. Nothing else in there is looked at. */
  copiedInvite(): Promise<string | null>
  /** The link in the clipboard, or null. */
  copiedLink(): Promise<string | null>
  /** What a link leads to comes with `onShare`. */
  readLink(link: string): Promise<void>
  readTorrentFile(path: string): Promise<void>
  /** `chosen` are the numbers of the films. */
  takeLink(chosen: number[], keep: boolean): Promise<void>
  dropLink(): Promise<void>
  copy(text: string): Promise<void>
  /** The window was told to close while friends still need this computer. */
  onClosing(listener: () => void): Promise<Stop>
  closeNow(): Promise<void>
  /** Goes on sending without its window, and closes by itself afterwards. */
  closeWhenSent(): Promise<void>
}

export interface Connection {
  client: Client
  /** What the page starts with. Only the pretend player sets anything here. */
  ui: Partial<Ui>
  /** Time stands still, so a picture of the page is always the same. */
  frozen: boolean
}

const withCovers = (folder: LibraryFolder): LibraryFolder => ({
  ...folder,
  folders: folder.folders.map(withCovers),
  films: folder.films.map((film) => ({ ...film, cover: film.cover && convertFileSrc(film.cover) })),
})

/** There is no event for fullscreen or maximised. Every change resizes the window, many times during its animation. */
async function followSize(ask: () => Promise<boolean>, listener: (on: boolean) => void): Promise<Stop> {
  const report = async () => listener(await ask())
  await report()
  let timer: ReturnType<typeof setTimeout> | undefined
  return getCurrentWindow().onResized(() => {
    clearTimeout(timer)
    timer = setTimeout(report, 150)
  })
}

const shell: Client = {
  openFilm: (path, fromStart = false) => invoke('open_film', { path, fromStart }),
  send: (command) => invoke('player', { command }),
  snapshot: () => invoke('snapshot'),
  async recent() {
    const films = await invoke<RecentFilm[]>('recent')
    // A film keeps one file for its still. The time in the address makes the page load the newer picture.
    return films.map((film) => ({ ...film, still: film.still && `${convertFileSrc(film.still)}?v=${encodeURIComponent(film.watchedAt)}` }))
  },
  forget: (id) => invoke('forget', { id }),
  setOffList: (id, off) => invoke('set_off_list', { id, off }),
  markWatched: (path, watched) => invoke('mark_watched', { path, watched }),
  async history() {
    const views = await invoke<View[]>('history')
    return views.map((view) => ({ ...view, still: view.still && convertFileSrc(view.still) }))
  },
  clearHistory: () => invoke('clear_history'),
  preview: async (seconds) => URL.createObjectURL(new Blob([await invoke<ArrayBuffer>('preview', { seconds })], { type: 'image/jpeg' })),
  async filmPage(path) {
    const page = await invoke<FilmPage>('film_page', { path })
    return { ...page, cover: page.cover && convertFileSrc(page.cover) }
  },
  filmDetails: (path, ask) => invoke('film_details', { path, ask }),
  searchDetails: (words, series) => invoke('details_search', { words, series }),
  chooseDetails: (path, id) => invoke('details_choose', { path, id }),
  openDetailsSource: (path) => invoke('details_source', { path }),
  hasDetailsKey: () => invoke('details_has_key'),
  setDetailsKey: (key) => invoke('details_set_key', { key }),
  onDetailsChange: (listener) => listen('details', listener),
  fonts: () => invoke('fonts'),
  neighbours: () => invoke('neighbours'),
  async library() {
    const library = await invoke<Library>('library')
    return { ...library, folder: library.folder && withCovers(library.folder) }
  },
  addFolder: () => invoke('add_folder'),
  takeOffFolder: (path) => invoke('take_off_folder', { path }),
  showFolder: (path) => invoke('show_folder', { path }),
  showFilm: (path) => invoke('show_film', { path }),
  openPrivacySettings: () => invoke('open_privacy_settings'),
  onLibraryChange: (listener) => listen('library', listener),
  getSettings: () => invoke('get_settings'),
  setSettings: (patch) => invoke('set_settings', { patch }),
  pickFilm: () => invoke('pick_film'),
  pickSubtitle: () => invoke('pick_subtitle'),
  findSubtitles: () => invoke('find_subtitles'),
  takeSubtitle: (id) => invoke('take_subtitle', { id }),
  openSubtitleKey: () => invoke('open_subtitle_key'),
  openSubtitleSource: (source) => invoke('open_subtitle_source', { source }),
  onEvent: (listener) => listen<PlayerEvent>('player', (event) => listener(event.payload)),
  onFileDrag: (listener) =>
    getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type !== 'over') listener(payload)
    }),
  setFullscreen: (on) => getCurrentWindow().setFullscreen(on),
  onFullscreen: (listener) => followSize(() => getCurrentWindow().isFullscreen(), listener),
  onMaximized: (listener) => followSize(() => getCurrentWindow().isMaximized(), listener),
  pressWindowButton(button) {
    const window = getCurrentWindow()
    return button === 'minimize' ? window.minimize() : button === 'maximize' ? window.toggleMaximize() : window.close()
  },
  setSmall: (on, shape) => invoke('small_window', { on, shape }),
  startWindowDrag: () => getCurrentWindow().startDragging(),
  showWindowButtons: (shown) => invoke('window_buttons', { shown }),
  async onShare(listener) {
    const stop = await listen<Share>('share', (event) => listener(event.payload))
    listener(await invoke<Share>('sharing'))
    return stop
  },
  openParty: (path, name) => invoke('party_open', { path, name }),
  joinParty: (invite, name) => invoke('party_join', { invite, name }),
  chooseCopy: (wants, keep) => invoke('party_choose', { wants, keep }),
  letIn: (id, yes) => invoke('party_admit', { id, yes }),
  startParty: () => invoke('party_start'),
  openPartyFilm: () => invoke('party_film'),
  say: (text) => invoke('party_say', { text }),
  leaveParty: () => invoke('party_leave'),
  openArriving: (id) => invoke('arriving_open', { id }),
  setQuality: (id, quality) => invoke('arriving_quality', { id, quality }),
  pauseArriving: (id, paused) => invoke('arriving_pause', { id, paused }),
  keepArriving: (id) => invoke('arriving_keep', { id }),
  removeArriving: (id) => invoke('arriving_remove', { id }),
  pauseSending: (id, paused) => invoke('sending_pause', { id, paused }),
  stopSending: (id) => invoke('sending_stop', { id }),
  copiedInvite: () => invoke('copied_invite'),
  copiedLink: () => invoke('copied_link'),
  readLink: (link) => invoke('link_look', { link }),
  readTorrentFile: (path) => invoke('link_file', { path }),
  takeLink: (chosen, keep) => invoke('link_take', { chosen, keep }),
  dropLink: () => invoke('link_drop'),
  copy: (text) => navigator.clipboard.writeText(text),
  onClosing: (listener) => listen('closing', listener),
  closeNow: () => invoke('close_now'),
  closeWhenSent: () => invoke('close_when_sent'),
}

export async function connect(): Promise<Connection> {
  if (import.meta.env.MODE === 'production' || isTauri()) return { client: shell, ui: {}, frozen: false }
  const { pretend } = await import('./pretend/player')
  return pretend(location.search)
}
