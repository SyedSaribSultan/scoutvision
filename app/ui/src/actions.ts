// Everything a person can do, in one place. Buttons, keys and menus all call these.
import type { Client, WindowButton } from './client'
import type { Controls } from './controls'
import type { Countdown } from './countdown'
import { briefTrack } from './brief'
import type { Arriving, Command, Quality, RecentFilm, Settings, SubtitleLook, SubtitleSearch, SubtitleSlot, SubtitleSource, SubtitleTrouble, Wants } from './contract'
import { describeDrop, sortFiles } from './files'
import { audioName, delayName, nameTracks, oneLine, percent, speedName, subtitleName } from './format'
import { createHold } from './hold'
import { introAt } from './intro'
import { folderAbove } from './library'
import { myLook, sizeNames } from './looks'
import type { Seeker } from './seek'
import { filmOpen, type Player, type Store } from './store'
import type { SleepTimer } from './sleep'
import { type About, type CardFilm, type Menu, type MenuPage, pagesAbove, type Sleep, type Ui } from './ui'

export const speeds = [0.5, 0.75, 1, 1.25, 1.5, 2]
/** While the mouse or the key is held down. */
export const fastest = 2
const volumeStep = 0.05
const delayStep = 0.1
/** Within this many seconds of its start, "previous chapter" means the one before. */
const chapterGrace = 3

const closedMenu = { menu: null, page: null, card: null }

/** A jump further than this, in seconds, can be taken back for a while. */
const bigJump = 60
const jumpOffer = 15_000
const takenOffOffer = 8000

const clamp = (value: number, low: number, high: number) => Math.min(Math.max(value, low), high)

interface Parts {
  client: Client
  player: Player
  ui: Store<Ui>
  controls: Controls
  seeker: Seeker
  countdown: Countdown
  sleep: SleepTimer
  /** False when a party does not leave it to one person. */
  send(command: Command): boolean
  refreshLibrary(): Promise<void>
  /** Everything the start screen shows. */
  refreshStart(): void
}
export type Actions = ReturnType<typeof createActions>

export function createActions({ client, player, ui, controls, seeker, countdown, sleep, send, refreshLibrary, refreshStart }: Parts) {
  let noticeTimer: ReturnType<typeof setTimeout> | undefined
  let jumpTimer: ReturnType<typeof setTimeout> | undefined
  let takenOffTimer: ReturnType<typeof setTimeout> | undefined
  // The volume to come back to when someone dragged it all the way down.
  let lastHeard = 1
  let scrubFrom = 0
  let glideTarget = 0

  const notice = (text: string, time = 1500) => {
    clearTimeout(noticeTimer)
    ui.set({ notice: text })
    noticeTimer = setTimeout(() => ui.set({ notice: null }), time)
  }
  const attempt = (work: Promise<unknown>, failure: string) =>
    work.catch((error) => {
      console.error(failure, error)
      notice(failure)
    })
  const within = (position: number) => clamp(position, 0, player.get().duration)
  /** Offers the way back after a big jump. Looking around for a place keeps the first one. */
  const leap = (from: number, to: number) => {
    const { jumpedFrom } = ui.get()
    if (jumpedFrom === null && Math.abs(to - from) <= bigJump) return
    clearTimeout(jumpTimer)
    jumpTimer = setTimeout(() => ui.set({ jumpedFrom: null }), jumpOffer)
    ui.set({ jumpedFrom: jumpedFrom ?? from })
  }
  const seek = (position: number) => {
    controls.wake()
    leap(player.time(), within(position))
    seeker.finish(within(position))
  }

  /** What comes back when a long press ends. */
  let beforeFast = { speed: 1, paused: false, path: '' }
  const hold = createHold(
    () => {
      const { state, speed, film } = player.get()
      if (!film || !['playing', 'paused', 'waiting', 'seeking'].includes(state)) return false
      // A party keeps its speed and says so. The press is used up all the same.
      if (!send({ type: 'speed', speed: fastest })) return true
      beforeFast = { speed, paused: state === 'paused', path: film.path }
      if (beforeFast.paused) send({ type: 'play' })
      ui.set({ fast: true })
      return true
    },
    () => {
      if (!ui.get().fast) return
      ui.set({ fast: false })
      send({ type: 'speed', speed: beforeFast.speed })
      if (beforeFast.paused && player.get().film?.path === beforeFast.path) send({ type: 'pause' })
    })

  async function open(path: string, fromStart = false) {
    countdown.cancel()
    const { recent, previous, next } = ui.get()
    const film = [previous, next, ...(recent ?? [])].find((film) => film?.path === path) ?? null
    ui.set({ ...closedMenu, scrub: null, showsHistory: false, about: null, path })
    // Reading the file takes a moment. Say at once what is coming.
    player.set({ film, state: 'loading', firstFrame: false, error: null })
    try {
      await (fromStart ? client.openFilm(path, true) : client.openFilm(path))
      return true
    } catch (error) {
      // An error event says more than this text. It counts whether it comes before or after.
      if (player.get().state !== 'error') {
        player.apply({ type: 'error', error: { kind: 'cannotOpen', message: String(error) } })
        player.apply({ type: 'state', state: 'error' })
      }
      return false
    }
  }

  function setVolume(volume: number) {
    const next = Math.round(clamp(volume, 0, 1) * 100) / 100
    if (next >= 0.1) lastHeard = next
    if (player.get().muted && next > 0) send({ type: 'mute', muted: false })
    send({ type: 'volume', volume: next })
  }

  function setSubtitle(id: number | null, slot: SubtitleSlot = 'main') {
    const { subtitleId, secondSubtitleId } = player.get()
    if (slot === 'main') ui.set({ brief: null })
    // The same track twice would only cover itself.
    if (id !== null && slot === 'main' && id === secondSubtitleId) send({ type: 'subtitleTrack', slot: 'second', id: null })
    if (id !== null && slot === 'second' && id === subtitleId) return
    send({ type: 'subtitleTrack', slot, id })
  }

  /** Skipping back with subtitles off shows them until the viewer is where they were. */
  function whatDidTheySay(until: number) {
    const { subtitles, subtitleId, audio, audioId } = player.get()
    const { brief, settings } = ui.get()
    if (brief) return
    const shown = subtitles.find(({ id }) => id === subtitleId)
    if (shown && !shown.isForced) return
    const track = briefTrack(subtitles, settings?.subtitleLanguages ?? [], audio.find(({ id }) => id === audioId))
    if (!track) return
    send({ type: 'subtitleTrack', slot: 'main', id: track.id, brief: true })
    ui.set({ brief: { until, back: subtitleId } })
  }

  /** Starts or joins a party. What goes wrong is said in the dialog, which stays open. */
  async function enter(work: Promise<void>, name: string) {
    ui.set({ dialogError: null })
    try {
      await work
      const { settings } = ui.get()
      ui.set({ dialog: null, roomAside: false, chat: false, unread: 0, settings: settings && { ...settings, name: name.trim() } })
    } catch (error) {
      ui.set({ dialogError: String(error) })
    }
  }

  const actions = {
    notice,

    // Films
    open,
    pickFilm: () => attempt(client.pickFilm(), 'The file window did not open.'),
    retry() {
      const { path } = ui.get()
      if (path) void open(path)
    },
    /** Back to the start screen. */
    close() {
      countdown.cancel()
      ui.set({ ...closedMenu, details: false })
      send({ type: 'stop' })
      // The shell has let go of a film that failed, and says nothing more about it.
      if (player.get().state === 'error') player.apply({ type: 'state', state: 'idle' })
    },
    async forget(id: string) {
      ui.set({ recent: ui.get().recent?.filter((film) => film.id !== id) ?? null })
      await attempt(client.forget(id), 'The film could not be taken off the list.')
    },
    /** Off the row, with its place kept. For a while it can be put back. */
    async takeOff(film: RecentFilm) {
      clearTimeout(takenOffTimer)
      takenOffTimer = setTimeout(() => ui.set({ takenOff: null }), takenOffOffer)
      ui.set({ recent: ui.get().recent?.filter(({ id }) => id !== film.id) ?? null, takenOff: film })
      await attempt(client.setOffList(film.id, true), 'The film could not be taken off the list.')
    },
    async putBack() {
      const { takenOff } = ui.get()
      if (!takenOff) return
      ui.set({ takenOff: null })
      await attempt(client.setOffList(takenOff.id, false), 'The film could not be put back.')
      refreshStart()
    },
    playFromStart: (path: string) => open(path, true),
    async markWatched(path: string, watched: boolean) {
      ui.set(closedMenu)
      await attempt(client.markWatched(path, watched), 'The mark was not saved.')
      refreshStart()
    },
    showFilm(path: string) {
      ui.set(closedMenu)
      return attempt(client.showFilm(path), 'The folder did not open.')
    },
    openCardMenu: (card: CardFilm) => ui.set({ menu: 'film', page: null, card }),
    showHistory: (showsHistory: boolean) => ui.set({ ...closedMenu, showsHistory }),

    // The page of a film
    async openAbout(path: string, title: string) {
      ui.set({ ...closedMenu, about: { path, title, page: null, details: null, broken: false } })
      await actions.refreshAbout()
    },
    closeAbout: () => ui.set({ about: null }),
    /** `ask` also looks up what may be a private video. */
    async refreshAbout(ask = false) {
      const path = ui.get().about?.path
      if (!path) return
      // Somebody may have gone to another page before the answer comes.
      const tell = (news: Partial<About>) => {
        const { about } = ui.get()
        if (about?.path === path) ui.set({ about: { ...about, ...news } })
      }
      await Promise.all([
        client.filmPage(path).then((page) => tell({ page, broken: false }), (error) => {
          console.error('The film was not read', error)
          tell({ broken: true })
        }),
        client.filmDetails(path, ask).then((details) => tell({ details }), (error) => {
          console.error('No details', error)
          tell({ details: { state: 'offline' } })
        }),
      ])
    },
    async lookUp() {
      const { about } = ui.get()
      if (about) ui.set({ about: { ...about, details: null } })
      await actions.refreshAbout(true)
    },
    askWhichFilm: () => ui.set({ ...closedMenu, dialog: { kind: 'which' }, dialogError: null }),
    searchFilms: (words: string, isSeries: boolean) => client.searchDetails(words, isSeries),
    /** Null goes back to a frame from the film. */
    async chooseFilm(id: string | null) {
      const { about } = ui.get()
      if (!about) return
      await attempt(client.chooseDetails(about.path, id).then(() => {
        ui.set({ dialog: null })
        return actions.refreshAbout()
      }), 'That was not saved. Try again in a moment.')
    },
    readMore() {
      const { about } = ui.get()
      return about && attempt(client.openDetailsSource(about.path), 'The page did not open.')
    },
    hasDetailsKey: () => client.hasDetailsKey().catch(() => false),
    /** Says what is wrong with the key, or null. */
    setDetailsKey: (key: string): Promise<string | null> => client.setDetailsKey(key).then(() => null, String),
    showOnline: (showsOnline: boolean) => ui.set({ ...closedMenu, showsOnline, ...(showsOnline && { about: null }) }),
    aboutTorrents: () => ui.set({ dialog: { kind: 'torrents', from: null } }),
    async clearHistory() {
      await attempt(client.clearHistory().then(() => ui.set({ history: [] })), 'The history was not cleared.')
    },
    playPrevious() {
      const { previous } = ui.get()
      if (previous) void open(previous.path)
      else notice('There is nothing before this in the folder')
    },
    playNext() {
      const { next } = ui.get()
      if (next) void open(next.path)
      else notice('There is nothing after this in the folder')
    },
    cancelNext() {
      countdown.cancel()
      ui.set({ nextDismissed: true })
    },

    // The library
    openFolder: (folder: string | null) => ui.set({ ...closedMenu, folder, search: '' }),
    search: (search: string) => ui.set({ search }),
    showFolder: () => attempt(client.showFolder(ui.get().folder), 'The folder did not open.'),
    showPlaces: () => ui.set({ ...closedMenu, dialog: { kind: 'folders' }, dialogError: null }),
    async addFolder() {
      ui.set({ dialogError: null })
      try {
        await client.addFolder()
        await refreshLibrary()
      } catch (error) {
        ui.set({ dialogError: String(error) })
      }
    },
    async takeOffFolder(path: string) {
      ui.set({ dialogError: null })
      await attempt(client.takeOffFolder(path).then(refreshLibrary), 'The folder could not be taken off.')
    },
    openPrivacySettings: () => attempt(client.openPrivacySettings(), 'System Settings did not open.'),
    refreshLibrary: () => attempt(refreshLibrary(), 'The library could not be read.'),
    /** The search field is in the page only on the start screen. */
    focusSearch() {
      const input = document.querySelector<HTMLInputElement>('.search-input')
      input?.focus()
      input?.select()
    },

    // Playing
    /** After the end this plays the film again from its start. */
    toggle: () => void send({ type: 'toggle' }),
    /** The mouse on the film, or Space, goes down. A long press plays fast until `release`. */
    press: hold.press,
    /** True when it was a short press, which plays or pauses. */
    release: hold.release,
    seek,
    /** `held` is a key that repeats: quick seeks while it is down, an exact one at the end. */
    seekBy(seconds: number, held = false) {
      // Quick seeks land near their target, not on it, so a held key counts from its own last target.
      const target = within((held ? glideTarget : player.time()) + seconds)
      glideTarget = target
      controls.wake()
      if (seconds < 0 && seconds >= -10 && !held) whatDidTheySay(player.time())
      if (held) seeker.glide(target)
      else seeker.finish(target)
    },
    seekToFraction: (fraction: number) => seek(fraction * player.get().duration),
    // Dragging the timeline: the picture follows roughly, then lands exactly.
    scrubTo(position: number) {
      if (ui.get().scrub === null) scrubFrom = player.time()
      ui.set({ scrub: within(position) })
      seeker.move(within(position))
    },
    scrubEnd() {
      const { scrub } = ui.get()
      if (scrub === null) return
      leap(scrubFrom, scrub)
      seeker.finish(scrub)
      ui.set({ scrub: null })
    },
    /** Back to where the drag began. */
    scrubCancel() {
      if (ui.get().scrub === null) return
      seeker.finish(scrubFrom)
      ui.set({ scrub: null })
    },
    /** Back to where the viewer was before a big jump. */
    jumpBack() {
      const { jumpedFrom } = ui.get()
      if (jumpedFrom === null) return
      clearTimeout(jumpTimer)
      ui.set({ jumpedFrom: null })
      controls.wake()
      seeker.finish(jumpedFrom)
    },
    skipIntro() {
      const intro = introAt(player.get().chapters, player.time())
      if (intro) seek(intro.end)
    },
    chapter(direction: 1 | -1) {
      const { chapters } = player.get()
      if (!chapters.length) return notice('This film has no chapters')
      const time = player.time()
      const target = direction > 0
        ? chapters.find((chapter) => chapter.start > time + 0.1)
        : (chapters.findLast((chapter) => chapter.start < time - chapterGrace) ?? chapters[0])
      if (!target) return notice('This is the last chapter')
      seek(target.start)
      notice(target.title)
    },
    setSpeed(speed: number) {
      // The news comes first: in a party the command is refused, and says why.
      notice(`Speed ${speedName(speed)}`)
      send({ type: 'speed', speed })
    },
    stepSpeed(direction: 1 | -1) {
      const { speed } = player.get()
      const next = direction > 0 ? speeds.find((option) => option > speed) : speeds.findLast((option) => option < speed)
      actions.setSpeed(next ?? speed)
    },

    // Stopping by itself
    setSleep: (next: Sleep | null) => sleep.set(next),
    keepWatching: () => sleep.set(null),
    sleepLater: (minutes: number) => sleep.set({ kind: 'time', minutes, at: Date.now() + minutes * 60_000 }),

    // Sound
    setVolume,
    stepVolume(direction: 1 | -1) {
      const { muted, volume } = player.get()
      setVolume((muted && direction > 0 ? 0 : volume) + direction * volumeStep)
      notice(`Volume ${percent(player.get().volume)}`)
    },
    toggleMute() {
      const { muted, volume } = player.get()
      if (!muted && volume === 0) setVolume(lastHeard)
      else send({ type: 'mute', muted: !muted })
      const now = player.get()
      notice(now.muted ? 'Sound off' : `Volume ${percent(now.volume)}`)
    },
    setAudio(id: number) {
      if (id !== player.get().audioId) send({ type: 'audioTrack', id })
    },
    cycleAudio() {
      const { audio, audioId } = player.get()
      const at = (audio.findIndex((track) => track.id === audioId) + 1) % audio.length
      const track = audio[at]
      if (!track) return notice('This film has no sound')
      actions.setAudio(track.id)
      notice(oneLine(nameTracks(audio, audioName)[at]!))
    },
    setAudioDelay: (seconds: number) => send({ type: 'audioDelay', seconds: Math.round(seconds * 10) / 10 }),

    // Subtitles
    setSubtitle,
    cycleSubtitle() {
      const { subtitles, subtitleId } = player.get()
      if (!subtitles.length) return notice('This film has no subtitles')
      const at = subtitles.findIndex((track) => track.id === subtitleId) + 1
      setSubtitle(subtitles[at]?.id ?? null)
      notice(at < subtitles.length ? `Subtitles: ${oneLine(nameTracks(subtitles, subtitleName)[at]!)}` : 'Subtitles off')
    },
    /** The viewer is where they were before the skip, or somewhere else altogether. */
    endBrief() {
      const { brief } = ui.get()
      if (!brief) return
      ui.set({ brief: null })
      send({ type: 'subtitleTrack', slot: 'main', id: brief.back, brief: true })
    },
    keepSubtitles() {
      setSubtitle(player.get().subtitleId)
    },
    changeLook(patch: Partial<SubtitleLook>) {
      const { settings } = ui.get()
      if (!settings) return
      const subtitleLook = { ...settings.subtitleLook, ...patch }
      // On the picture at once. Saving comes after.
      ui.set({ settings: { ...settings, subtitleLook } })
      void actions.changeSettings({ subtitleLook })
    },
    stepSubtitleSize(direction: 1 | -1) {
      const at = sizeNames.indexOf((ui.get().settings?.subtitleLook ?? myLook).size) + direction
      if (sizeNames[at]) actions.changeLook({ size: sizeNames[at] })
    },
    async loadFonts() {
      if (ui.get().fonts) return
      await attempt(client.fonts().then((fonts) => ui.set({ fonts })), 'The fonts could not be read.')
    },
    setSubtitleDelay: (seconds: number) => send({ type: 'subtitleDelay', seconds: Math.round(seconds * 10) / 10 }),
    stepSubtitleDelay(direction: 1 | -1) {
      actions.setSubtitleDelay(player.get().subtitleDelay + direction * delayStep)
      notice(`Subtitles ${delayName(player.get().subtitleDelay).toLowerCase()}`)
    },
    pickSubtitle: () => attempt(client.pickSubtitle(), 'The file window did not open.'),
    async findSubtitles(): Promise<SubtitleSearch> {
      try {
        return await client.findSubtitles()
      } catch (error) {
        console.error('Looking for subtitles failed.', error)
        return { found: [], source: null, trouble: 'noAnswer' }
      }
    },
    /** Puts subtitles from the web on the film. Says what went wrong, or null. */
    async takeSubtitle(id: string): Promise<SubtitleTrouble | null> {
      try {
        const trouble = await client.takeSubtitle(id)
        if (trouble) return trouble
        ui.set({ brief: null })
        // In the menu the new one is ticked. Anyone who went elsewhere is told.
        if (ui.get().page === 'find') actions.showPage(null)
        else notice('Subtitles added')
      } catch (error) {
        console.error('The subtitles were not added.', error)
        notice('The subtitles could not be added.')
      }
      return null
    },
    openSubtitleKey: () => attempt(client.openSubtitleKey(), 'The file did not open.'),
    openSubtitleSource: (source: SubtitleSource) => attempt(client.openSubtitleSource(source), 'The website did not open.'),

    // The page itself
    toggleMenu: (menu: Menu) => ui.set({ ...closedMenu, menu: ui.get().menu === menu ? null : menu }),
    closeMenu: () => ui.set(closedMenu),
    showPage: (page: MenuPage | null) => ui.set({ page }),
    toggleDetails: () => ui.set({ details: !ui.get().details }),
    /** From the small window it leads back to the big one. */
    toggleFullscreen: () => (ui.get().small ? actions.toggleSmall() : attempt(client.setFullscreen(!ui.get().fullscreen), 'Fullscreen did not work.')),
    toggleSmall: () => actions.setSmall(!ui.get().small),
    async setSmall(small: boolean) {
      const { picture } = player.get()
      // First, so that the page never shows its big controls in the small window.
      ui.set(small ? { ...closedMenu, small, details: false } : { small })
      try {
        await client.setSmall(small, picture ? picture.width / picture.height : 16 / 9)
      } catch (error) {
        console.error(error)
        ui.set({ small: !small })
        notice('The window did not change.')
      }
    },
    startWindowDrag: () => void client.startWindowDrag().catch(console.error),
    pressWindowButton: (button: WindowButton) => attempt(client.pressWindowButton(button), 'The window did not answer.'),
    showWindowButtons: (shown: boolean) => void client.showWindowButtons(shown).catch(console.error),
    async changeSettings(patch: Partial<Settings>) {
      await attempt(client.setSettings(patch).then((settings) => ui.set({ settings })), 'The setting was not saved.')
    },
    /** Escape: one step back per press, from whatever lies on top down to the first page. */
    escape() {
      const { menu, page, scrub, countdown: counting, details, fullscreen, search, folder, library, showsHistory, about, showsOnline, dialog, chat, share, roomAside, linkAside, small } = ui.get()
      const { state } = player.get()
      if (menu) return page ? actions.showPage(pagesAbove[page]) : actions.closeMenu()
      if (scrub !== null) return actions.scrubCancel()
      if (share?.link && !linkAside) return void actions.leaveLink()
      if (dialog) return dialog.kind === 'room' ? actions.closeRoom() : actions.closeDialog()
      // The waiting room lies over the film before it starts.
      if (share?.party?.stage === 'in' && !share.party.order.started && !roomAside) return actions.closeRoom()
      if (small) return void actions.toggleSmall()
      if (chat) return actions.toggleChat()
      if (counting !== null) return actions.cancelNext()
      if (details) return actions.toggleDetails()
      if (state === 'idle') {
        if (about) return actions.closeAbout()
        if (showsOnline) return actions.showOnline(false)
        if (showsHistory) return actions.showHistory(false)
        if (search) return actions.search('')
        if (folder) return actions.openFolder(folderAbove(library?.folder, folder))
      }
      if (fullscreen) return void actions.toggleFullscreen()
      if (state !== 'idle') return actions.close()
      // Lets go of the search field, or of a card reached with the arrow keys.
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur()
    },

    // Friends
    askToStart: (path: string, title: string) => ui.set({ ...closedMenu, dialog: { kind: 'start', path, title }, dialogError: null }),
    async askToJoin() {
      const invite = await client.copiedInvite().catch(() => null)
      ui.set({ ...closedMenu, dialog: { kind: 'join', invite: invite ?? '', copied: invite !== null }, dialogError: null })
    },
    closeDialog: () => ui.set({ dialog: null, dialogError: null }),
    openRoom: () => ui.set({ ...closedMenu, dialog: { kind: 'room' } }),
    closeRoom: () => ui.set({ dialog: null, roomAside: true }),
    openParty: (path: string, name: string) => enter(client.openParty(path, name.trim()), name),
    joinParty: (invite: string, name: string) => enter(client.joinParty(invite, name.trim()), name),
    chooseCopy: (wants: Wants, keep: boolean) => attempt(client.chooseCopy(wants, keep), 'The answer did not go out.'),
    letIn: (id: string, yes: boolean) => attempt(client.letIn(id, yes), 'The answer did not go out.'),
    startParty: () => attempt(client.startParty(), 'The film did not start.'),
    leaveParty() {
      ui.set({ dialog: null, dialogError: null, chat: false, unread: 0 })
      return attempt(client.leaveParty(), 'The party did not end.')
    },
    backToParty: () => attempt(client.openPartyFilm(), 'The film did not open.'),
    async copyInvite() {
      const invite = ui.get().share?.party?.invite
      if (invite) await attempt(client.copy(invite).then(() => notice('Invite copied')), 'The invite was not copied.')
    },
    toggleChat() {
      const chat = !ui.get().chat
      ui.set({ ...closedMenu, chat, unread: 0, ...(chat && { details: false }) })
      if (chat) requestAnimationFrame(() => document.querySelector<HTMLElement>('[data-chat-input]')?.focus())
    },
    say: (text: string) => attempt(client.say(text), 'That did not go out.'),
    openArriving: (id: string) => attempt(client.openArriving(id), 'The film did not open.'),
    setQuality: (id: string, quality: Quality) => attempt(client.setQuality(id, quality), 'The quality did not change.'),
    pauseArriving: (id: string, paused: boolean) => attempt(client.pauseArriving(id, paused), 'That did not work.'),
    keepArriving: (id: string) => attempt(client.keepArriving(id), 'The film could not be moved into your library.'),
    async clearAway(id: string) {
      if (player.get().film?.id === id) actions.close()
      await attempt(client.removeArriving(id), 'The film could not be cleared away.')
    },
    pauseSending: (id: string, paused: boolean) => attempt(client.pauseSending(id, paused), 'That did not work.'),
    stopSending: (id: string) => attempt(client.stopSending(id), 'That did not work.'),
    closeNow: () => attempt(client.closeNow(), 'The window did not close.'),
    closeWhenSent() {
      ui.set({ dialog: null })
      return attempt(client.closeWhenSent(), 'The window did not answer.')
    },

    // Links
    async askForLink() {
      ui.set({ ...closedMenu, dialog: { kind: 'link', link: (await client.copiedLink().catch(() => null)) ?? '' }, dialogError: null })
    },
    /** A paste outside every field. An invite works as well. */
    async paste() {
      const [link, invite] = await Promise.all([client.copiedLink(), client.copiedInvite()]).catch(() => [null, null])
      if (invite) return actions.askToJoin()
      if (link) await actions.readLink({ link })
    },
    /** Torrents are explained once, before this computer talks to anybody. */
    async readLink(from: { link: string } | { path: string }) {
      const isTorrent = 'path' in from || /^\s*magnet:/i.test(from.link)
      if (isTorrent && !ui.get().settings?.knowsTorrents) return ui.set({ ...closedMenu, dialog: { kind: 'torrents', from } })
      ui.set({ ...closedMenu, dialog: { kind: 'link', link: 'link' in from ? from.link : '' }, linkAside: false })
      await attempt('path' in from ? client.readTorrentFile(from.path) : client.readLink(from.link), 'The link could not be read.')
    },
    async knowTorrents(from: { link: string } | { path: string } | null) {
      await actions.changeSettings({ knowsTorrents: true })
      if (from) await actions.readLink(from)
      else ui.set({ dialog: null })
    },
    takeLink(id: string, chosen: number[], keep: boolean) {
      ui.set({ dialog: keep ? null : { kind: 'starting', id } })
      return attempt(client.takeLink(chosen, keep), 'The film did not start.')
    },
    /** Reading goes on out of sight. Anything else is given up. */
    leaveLink() {
      if (ui.get().share?.link?.stage === 'looking') return ui.set({ dialog: null, linkAside: true })
      return actions.dropLink()
    },
    dropLink() {
      ui.set({ dialog: null, linkAside: false })
      return attempt(client.dropLink(), 'That did not work.')
    },
    /** At once when it will run through. Otherwise a dialog says how long to wait. */
    watchArriving: ({ id, canStart, state }: Arriving) => (canStart || state === 'whole' ? actions.openArriving(id) : ui.set({ dialog: { kind: 'starting', id } })),
    watchAnyway(id: string) {
      ui.set({ dialog: null })
      return actions.openArriving(id)
    },
    keepForLater(id: string) {
      ui.set({ dialog: null })
      return actions.keepArriving(id)
    },

    // Files held over the window
    dragOver: (paths: string[]) => ui.set({ drop: describeDrop(paths, filmOpen(player.get())) }),
    dragLeave: () => ui.set({ drop: null }),
    async drop(paths: string[]) {
      ui.set({ drop: null })
      const { film, torrent, subtitles } = sortFiles(paths)
      const { kind } = describeDrop(paths, filmOpen(player.get()))
      if (kind === 'torrent') return actions.readLink({ path: torrent! })
      if (kind === 'other') return notice('This is not a film or a subtitle file')
      if (kind === 'subtitleWithoutFilm') return notice('Open a film first, then drop its subtitles')
      if (film && !(await open(film))) return
      for (const path of subtitles) send({ type: 'addSubtitle', path })
    },

    stop: () => [noticeTimer, jumpTimer, takenOffTimer].forEach((timer) => clearTimeout(timer)),
  }
  return actions
}
