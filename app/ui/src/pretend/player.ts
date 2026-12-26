// A player that plays nothing. It answers like the real one, so the interface can run in any browser.
import type { Client, Connection, FileDrag } from '../client'
import type { Command, Film, Neighbour, Neighbours, PlayerEvent, PlayState, RecentFilm, Settings, Snapshot, SubtitleSlot, View } from '../contract'
import { myLook } from '../looks'
import { noFilm } from '../store'
import { cuesFor, films, type PretendFilm, pretendHistory, recentFilms, stillAt, stillOf, subtitleScenes } from './films'
import { finds } from './finds'
import { choices, hasStory, pretendPage, stories } from './details'
import { libraries } from './library'
import { readScene, type Scene } from './query'
import { pretendInvite, shares } from './sharing'

const tick = 0.25
const known = Object.values(films)

export function pretend(search: string): Connection {
  const scene = readScene(search)
  const client = createPretendClient(scene)
  if (scene.frozen) document.documentElement.dataset.frozen = ''
  if (scene.backdrop !== 'none') void showBackdrop(client, scene.backdrop)
  if (scene.tip) restOn(scene.tip)
  return { client, ui: scene.ui, frozen: scene.frozen }
}

/** Puts the pointer on a button as soon as the page has it. */
function restOn(label: string) {
  const element = document.querySelector(`[aria-label="${label}"], [data-tip="${label}"]`)
  if (element) element.dispatchEvent(new PointerEvent('pointerover', { bubbles: true }))
  else setTimeout(restOn, 20, label)
}

export function createPretendClient(scene: Scene): Client {
  const listeners = new Set<(event: PlayerEvent) => void>()
  const fullscreenListeners = new Set<(on: boolean) => void>()
  let fullscreen = scene.fullscreen
  let recent: RecentFilm[] = scene.hasRecent ? recentFilms : []
  let settings: Settings = { audioLanguages: ['eng'], subtitleLanguages: ['eng'], subtitles: 'on', heights: false, playNext: true, volume: scene.volume, libraryOrder: 'name', subtitleLook: { ...myLook, ...scene.look }, clearVoices: 'off', nightSound: false, name: scene.hasRecent ? 'Sarib' : '', knowsTorrents: scene.knowsTorrents, onlineDetails: true, onlineSubtitles: scene.find !== 'off' }
  let history: View[] = scene.hasRecent ? pretendHistory() : []
  let open: PretendFilm | null = null
  let now: Snapshot = { ...withoutPageFields(), volume: scene.volume, muted: scene.muted, speed: scene.speed }
  let later: ReturnType<typeof setTimeout> | undefined
  /** What the film goes back to once it stops loading or seeking. */
  let wantsToPlay = scene.state !== 'paused' && scene.state !== 'ended'

  const tell = (event: PlayerEvent) => {
    for (const listener of listeners) listener(event)
  }
  const setState = (state: PlayState) => {
    now = { ...now, state }
    tell({ type: 'state', state })
  }
  const tellPosition = () => tell({ type: 'position', position: now.position, buffered: now.buffered })
  const tellTracks = () => {
    const { audio, subtitles, audioId, subtitleId, secondSubtitleId } = now
    tell({ type: 'tracks', audio, subtitles, audioId, subtitleId, secondSubtitleId })
  }
  const tellCues = (slot: SubtitleSlot) => {
    const id = slot === 'main' ? now.subtitleId : now.secondSubtitleId
    // Like the engine, the delay goes into the cue times.
    const cues = cuesFor(now.subtitles.find((track) => track.id === id), now.duration)
      .map((cue) => ({ ...cue, start: cue.start + now.subtitleDelay, end: cue.end + now.subtitleDelay }))
    tell({ type: 'cues', slot, cues })
  }
  const afterAWhile = (work: () => void, wait: number) => {
    clearTimeout(later)
    later = setTimeout(work, wait)
  }

  /** Everything the engine knows once a film is read. */
  const load = (film: PretendFilm, position: number) => {
    open = film
    now = {
      ...now, film: film.film, position, buffered: Math.min(position + 95, film.duration), duration: film.duration,
      audio: film.audio, subtitles: film.subtitles, audioId: film.audio[0]?.id ?? null, subtitleId: film.subtitleId, secondSubtitleId: null,
      chapters: film.chapters, picture: film.picture, sound: film.sound, firstFrame: true, audioDelay: 0, subtitleDelay: 0, error: null,
    }
  }

  function openFilm(path: string, fromStart = false) {
    const entry = known.find((entry) => entry.film.path === path)
    const listed = recentFilms.find((film) => film.path === path)
    const film: Film = entry?.film ?? listed ?? { id: path, path, title: path.split('/').pop() ?? path, subtitle: null }
    clearTimeout(later)
    wantsToPlay = true
    setState('loading')
    now = { ...now, film }
    tell({ type: 'opened', film })
    afterAWhile(() => {
      load({ ...(entry ?? films.salt), film }, fromStart ? 0 : (listed?.position ?? 0))
      tell({ type: 'duration', duration: now.duration })
      tellTracks()
      tell({ type: 'chapters', chapters: now.chapters })
      tell({ type: 'picture', picture: now.picture! })
      tell({ type: 'sound', sound: now.sound! })
      tellCues('main')
      tellPosition()
      tell({ type: 'firstFrame' })
      setState('playing')
    }, 900)
  }

  function seek(position: number, exact: boolean) {
    setState('seeking')
    // A quick seek lands on a keyframe nearby.
    const landed = Math.min(exact ? position : Math.round(position / 5) * 5, now.duration)
    now = { ...now, position: landed, buffered: Math.min(landed + 60, now.duration) }
    afterAWhile(() => {
      tellPosition()
      setState(wantsToPlay ? 'playing' : 'paused')
    }, exact ? 160 : 60)
  }

  function obey(command: Command) {
    if (!open && !['volume', 'mute'].includes(command.type)) return
    switch (command.type) {
      case 'play': {
        wantsToPlay = true
        if (now.state === 'ended') return seek(0, true)
        return now.state === 'seeking' ? undefined : setState('playing')
      }
      case 'pause': wantsToPlay = false; return setState('paused')
      case 'toggle': return obey({ type: wantsToPlay ? 'pause' : 'play' })
      case 'stop': {
        clearTimeout(later)
        recent = recent.map((film) => (film.id === now.film?.id ? { ...film, position: now.position } : film))
        open = null
        now = { ...withoutPageFields(), volume: now.volume, muted: now.muted }
        return tell({ type: 'state', state: 'idle' })
      }
      case 'seek': return seek(command.position, command.exact)
      case 'speed': now = { ...now, speed: command.speed }; return tell(command)
      case 'volume':
      case 'mute':
        now = command.type === 'volume' ? { ...now, volume: command.volume } : { ...now, muted: command.muted }
        return tell({ type: 'volume', volume: now.volume, muted: now.muted })
      case 'audioTrack': now = { ...now, audioId: command.id }; return tellTracks()
      case 'subtitleTrack':
        now = { ...now, [command.slot === 'main' ? 'subtitleId' : 'secondSubtitleId']: command.id }
        tellTracks()
        return tellCues(command.slot)
      case 'addSubtitle': {
        const id = Math.max(0, ...now.audio.map((track) => track.id), ...now.subtitles.map((track) => track.id)) + 1
        const track = { id, title: command.path.split('/').pop() ?? null, language: command.language ?? null, codec: 'srt', kind: 'text' as const, isDefault: false, isForced: false, isHearingImpaired: false, isExternal: true }
        now = { ...now, subtitles: [...now.subtitles, track], subtitleId: id }
        tellTracks()
        return tellCues('main')
      }
      case 'audioDelay': now = { ...now, audioDelay: command.seconds }; return tell({ type: 'delays', audio: now.audioDelay, subtitles: now.subtitleDelay })
      case 'subtitleDelay':
        now = { ...now, subtitleDelay: command.seconds }
        tell({ type: 'delays', audio: now.audioDelay, subtitles: now.subtitleDelay })
        tellCues('main')
        return tellCues('second')
    }
  }

  const run = () => {
    if (now.state !== 'playing') return
    const position = Math.min(now.position + tick * now.speed, now.duration)
    now = { ...now, position, buffered: Math.min(Math.max(now.buffered, position + 40), now.duration) }
    tellPosition()
    if (position >= now.duration) {
      wantsToPlay = false
      setState('ended')
    }
  }

  // The state asked for in the address.
  if (scene.state !== 'idle') {
    const isArriving = shares[scene.share].arriving.some(({ id }) => id === films[scene.film].film.id)
    const film = isArriving ? { ...films[scene.film], film: { ...films[scene.film].film, path: 'http://127.0.0.1/pretend.mkv' } } : films[scene.film]
    if (scene.state === 'loading' || scene.state === 'error') now = { ...now, film: film.film }
    else load(film, scene.position ?? (scene.state === 'ended' ? film.duration : film.duration * 0.42))
    now = { ...now, state: scene.state, error: scene.state === 'error' ? { kind: scene.error, message: 'Pretend error' } : null }
    if (scene.subtitles) {
      const kind = subtitleScenes[scene.subtitles]().main[0]?.body.type
      now = { ...now, subtitleId: now.subtitles.find((track) => track.kind === kind)?.id ?? null }
    }
  }

  return {
    openFilm: async (path, fromStart) => openFilm(path, fromStart),
    send: async (command) => obey(command),
    snapshot: async () => now,
    recent: async () => recent,
    forget: async (id) => { recent = recent.filter((film) => film.id !== id) },
    setOffList: async (id, off) => {
      const film = recentFilms.find((film) => film.id === id)
      recent = off || !film ? recent.filter((film) => film.id !== id) : [film, ...recent]
    },
    markWatched: async (path) => { recent = recent.filter((film) => film.path !== path) },
    history: async () => history,
    clearHistory: async () => { history = [] },
    preview: async (seconds) => {
      if (!scene.previews) return new Promise(() => {})
      const names = ['north', 'harbour', 'low', 'night', 'orchard', 'salt']
      // Handed over the way the real one is.
      return URL.createObjectURL(await (await fetch(stillAt(names[Math.floor(seconds / 700) % names.length]!)!)).blob())
    },
    fonts: async () => ['American Typewriter', 'Arial', 'Avenir Next', 'Baskerville', 'Courier New', 'Didot', 'Futura', 'Georgia', 'Gill Sans', 'Helvetica Neue', 'Menlo', 'Optima', 'Palatino', 'Times New Roman', 'Verdana'],
    showFilm: async () => {},
    neighbours: async (): Promise<Neighbours> => {
      const row = [films['north-3'], films.north, films['north-5']].map(({ film }): Neighbour => ({ ...film, isSeries: true }))
      const at = row.findIndex(({ id }) => id === now.film?.id)
      return { previous: row[at - 1] ?? null, next: at < 0 ? null : (row[at + 1] ?? null) }
    },
    filmPage: async (path) => pretendPage(path),
    filmDetails: (path, ask) => {
      const name = ask && scene.story === 'unknown' ? 'found' : scene.story ?? (/Northbound/.test(path) ? 'episode' : hasStory(path) ? 'found' : 'unknown')
      return stories[name] ? Promise.resolve(stories[name]) : new Promise(() => {})
    },
    searchDetails: async (words) => choices.filter(({ title }) => title.toLowerCase().includes(words.split(' ')[0]!.toLowerCase())),
    chooseDetails: async () => {},
    openDetailsSource: async () => {},
    hasDetailsKey: async () => scene.hasKey,
    setDetailsKey: async (key) => { if (key === 'wrong') throw 'TMDB does not know this key. Copy it again, without anything around it.' },
    onDetailsChange: async () => () => {},
    library: async () => libraries[scene.library],
    addFolder: async () => {},
    takeOffFolder: async () => {},
    showFolder: async () => {},
    openPrivacySettings: async () => {},
    onLibraryChange: async () => () => {},
    getSettings: async () => settings,
    setSettings: async (patch) => (settings = { ...settings, ...patch }),
    pickFilm: async () => openFilm(films.harbour.film.path),
    findSubtitles: async () => (scene.find === 'off' && !settings.onlineSubtitles ? finds.off : (finds[scene.find === 'off' ? 'found' : scene.find] ?? new Promise(() => {}))),
    takeSubtitle: async (id) => {
      const language = finds.found.found.find((one) => one.id === id)?.language
      obey({ type: 'addSubtitle', path: `/subtitles/online.${language}.${id}.srt`, language })
      return null
    },
    openSubtitleKey: async () => {},
    openSubtitleSource: async () => {},
    pickSubtitle: async () => obey({ type: 'addSubtitle', path: '/Users/you/Downloads/Picked subtitles.srt' }),
    async onEvent(listener) {
      listeners.add(listener)
      if (scene.subtitles) {
        const cues = subtitleScenes[scene.subtitles]()
        listener({ type: 'cues', slot: 'main', cues: cues.main })
        listener({ type: 'cues', slot: 'second', cues: cues.second })
      } else if (open) listener({ type: 'cues', slot: 'main', cues: cuesFor(now.subtitles.find((track) => track.id === now.subtitleId), now.duration) })
      const timer = scene.frozen ? undefined : setInterval(run, tick * 1000)
      return () => {
        clearInterval(timer)
        clearTimeout(later)
        listeners.delete(listener)
      }
    },
    // A browser does not tell where a dropped file lives, so there is nothing real to pass on.
    onFileDrag: async (_listener: (drag: FileDrag) => void) => () => {},
    setSmall: async () => {},
    async setFullscreen(on) {
      fullscreen = on
      for (const listener of fullscreenListeners) listener(on)
    },
    async onFullscreen(listener) {
      fullscreenListeners.add(listener)
      listener(fullscreen)
      return () => fullscreenListeners.delete(listener)
    },
    startWindowDrag: async () => {},
    showWindowButtons: async () => {},
    onShare: async (listener) => (listener(shares[scene.share]), () => {}),
    openParty: async () => {},
    joinParty: async () => {},
    chooseCopy: async () => {},
    letIn: async () => {},
    startParty: async () => {},
    openPartyFilm: async () => {},
    say: async () => {},
    leaveParty: async () => {},
    openArriving: async () => {},
    setQuality: async () => {},
    pauseArriving: async () => {},
    keepArriving: async () => {},
    removeArriving: async () => {},
    pauseSending: async () => {},
    stopSending: async () => {},
    copiedInvite: async () => pretendInvite,
    copiedLink: async () => 'https://archive.org/download/salt-country/Salt.Country.2021.2160p.mkv',
    readLink: async () => {},
    readTorrentFile: async () => {},
    takeLink: async () => {},
    dropLink: async () => {},
    copy: async () => {},
    onClosing: async () => () => {},
    closeNow: async () => {},
    closeWhenSent: async () => {},
    pressWindowButton: async () => {},
    async onMaximized(listener) {
      listener(scene.maximized)
      return () => {}
    },
  }
}

function withoutPageFields(): Snapshot {
  const { cues: _cues, positionAt: _positionAt, ...snapshot } = noFilm
  return snapshot
}

/** Something to look at where the native video view would be, in the shape of the film. */
async function showBackdrop(client: Client, kind: Exclude<Scene['backdrop'], 'none'>) {
  const backdrop = document.createElement('div')
  document.body.prepend(backdrop)
  const paint = async () => {
    const { film, picture } = await client.snapshot()
    const still = film && stillOf(film)
    const shape = picture ? picture.width / picture.height : 16 / 9
    const fill = kind === 'bright' ? '#f4efe6' : kind === 'dark' || !still ? '#20262f' : `url("${still}") center / cover`
    backdrop.style.cssText = `position:fixed;inset:0;margin:auto;z-index:-1;width:min(100vw,${100 * shape}vh);height:min(100vh,${100 / shape}vw);background:${film ? fill : 'none'}`
  }
  document.documentElement.style.background = '#000'
  await client.onEvent(({ type }) => {
    if (type === 'picture' || type === 'state') void paint()
  })
  await paint()
}
