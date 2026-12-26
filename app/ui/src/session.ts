// Puts the parts together. Created once, before React starts.
import { createActions, type Actions } from './actions'
import type { Connection } from './client'
import type { Command, PlayerEvent, Share } from './contract'
import { createControls, type Controls } from './controls'
import { createCountdown } from './countdown'
import { watchCues, type VisibleCues } from './cues'
import { isWindows } from './platform'
import { createPreviews, type Previews } from './previews'
import { createSeeker } from './seek'
import { clock } from './format'
import { orderNews } from './sharing'
import { handleKey, handleKeyUp } from './shortcuts'
import { createSleep } from './sleep'
import { createPlayer, createStore, filmOpen, type Player, type Store } from './store'
import { freshUi, type Ui } from './ui'

/** Seconds to change your mind before the next episode starts. */
export const countdownFrom = 10
/** Skipping back further than this, in seconds, is looking for a scene and not for a line. */
const briefReach = 60

export interface Session {
  player: Player
  ui: Store<Ui>
  cues: Store<VisibleCues>
  previews: Previews
  controls: Controls
  actions: Actions
  /** Time stands still, for checks. */
  frozen: boolean
  start(): Promise<void>
  stop(): void
}

const idleControls: Controls = { wake() {}, hold() {}, stop() {} }

export function createSession({ client, ui: startUi, frozen }: Connection): Session {
  const player = createPlayer(frozen ? () => 0 : undefined)
  const ui = createStore<Ui>({ ...freshUi, ...startUi })
  const controls = frozen ? idleControls : createControls(player, ui)
  const cues = watchCues(player)

  const send = (command: Command) => {
    if (isTheRooms(command)) return false
    player.predict(command)
    client.send(command).catch((error) => {
      console.error('The player did not take a command', command, error)
      actions.notice('The player did not answer')
    })
    return true
  }
  /** What a party does not leave to one person: the start, and the speed. */
  function isTheRooms({ type }: Command): boolean {
    const party = ui.get().share?.party
    if (party?.stage !== 'in' || party.film?.id !== player.get().film?.id) return false
    if (type === 'speed') {
      actions.notice('Everyone watches at the same speed')
      return true
    }
    return !party.order.started && ['play', 'pause', 'toggle', 'seek'].includes(type)
  }

  let counting: ReturnType<typeof setInterval> | undefined
  const heardShare = (share: Share) => {
    const before = ui.get().share?.party ?? null
    const { party } = share
    const said = party?.said.length ?? 0
    const isNew = before !== null && said > before.said.length ? party!.said.slice(before.said.length).filter(({ from }) => from !== party!.myId) : []
    const { dialog, share: heard } = ui.get()
    ui.set({ share, ...(isNew.length && !ui.get().chat && { unread: ui.get().unread + isNew.length }), ...(!party && before && { chat: false, unread: 0, startsIn: null, roomAside: false }) })
    if (frozen) return
    // The new address for a film whose link had ended: it goes on, and there is nothing to ask.
    if (heard?.link && !share.link && dialog?.kind === 'link') ui.set({ dialog: null })
    if (dialog?.kind === 'starting' && share.arriving.some(({ id, canStart, state }) => id === dialog.id && (canStart || state === 'whole'))) void actions.watchAnyway(dialog.id)
    const last = isNew.at(-1)
    const lost = party?.people.find((person) => person.state === 'away' && before?.people.some(({ id, state }) => id === person.id && state !== 'away'))
    const news = orderNews(before, party, clock)
    if (last && !ui.get().chat) actions.notice(`${last.name}: ${last.text}`, 4000)
    else if (lost) actions.notice(`${lost.name} lost the connection. The seat is kept.`, 4000)
    else if (news) actions.notice(news, 2500)
    // Only the start is counted down. Later orders are too close to see.
    if (party?.order.started && !before?.order.started && party.startsIn > 1000) {
      const until = performance.now() + party.startsIn
      const count = () => {
        const left = Math.ceil((until - performance.now()) / 1000)
        ui.set({ startsIn: left > 0 ? left : null })
        if (left <= 0) clearInterval(counting)
      }
      clearInterval(counting)
      counting = setInterval(count, 100)
      count()
    }
  }

  const seeker = createSeeker((position, exact) => send({ type: 'seek', position, exact }))
  const countdown = createCountdown((left) => ui.set({ countdown: left }), () => actions.playNext())
  const sleep = createSleep(player, ui, send)
  const previews = createPreviews(client)
  const actions = createActions({
    client, player, ui, controls, seeker, countdown, sleep, send, refreshLibrary: () => refresh.library(), refreshStart: () => refreshStart(),
  })

  const refresh = {
    recent: async () => ui.set({ recent: await client.recent() }),
    history: async () => ui.set({ history: await client.history() }),
    neighbours: async () => ui.set(await client.neighbours()),
    library: async () => ui.set({ library: await client.library() }),
    settings: async () => ui.set({ settings: await client.getSettings() }),
  }
  const quietly = (work: Promise<unknown>) => work.catch((error) => console.error(error))
  /** What the start screen shows. During a film nobody sees it, and it is asked for again afterwards. */
  const refreshStart = () => {
    if (filmOpen(player.get())) return
    void quietly(refresh.recent())
    void quietly(refresh.history())
    void quietly(refresh.library())
  }

  // What a change of film or state sets off.
  let last = player.get()
  const follow = () => {
    const now = player.get()
    const before = last
    last = now
    if (now.film !== before.film) {
      ui.set({ previous: null, next: null, nextDismissed: false, ...(before.film && { jumpedFrom: null, brief: null }), ...(now.film && { path: now.film.path }) })
      previews.clear()
    }
    const { brief } = ui.get()
    if (brief && (now.position >= brief.until || now.position < brief.until - briefReach)) actions.endBrief()
    // Only now is the shell done opening, and the disk free for another question.
    if (now.firstFrame && !before.firstFrame) void quietly(refresh.neighbours())
    if (now.state === before.state) return
    if (now.state === 'idle') {
      ui.set({ jumpedFrom: null, brief: null })
      // "At the end of this film" was about that film. A time on the clock holds for the next one too.
      if (ui.get().sleep?.kind !== 'time') sleep.set(null)
      refreshStart()
    }
    if (frozen) return
    if (before.state === 'ended') {
      countdown.cancel()
      ui.set({ nextDismissed: false })
    }
    if (now.state === 'ended') void quietly(offerNext())
  }
  async function offerNext() {
    const isBedtime = sleep.filmEnded()
    // Asked again, because a download may have finished meanwhile.
    await refresh.neighbours()
    const { next, settings } = ui.get()
    if (next?.isSeries && settings?.playNext && !isBedtime && !ui.get().share?.party && player.get().state === 'ended') countdown.start(countdownFrom)
  }

  const stops: (() => void)[] = []
  return {
    player, ui, cues: cues.visible, previews, controls, actions, frozen,

    async start() {
      // Events that arrive before the snapshot are kept and played after it, so nothing is missed.
      let early: PlayerEvent[] | null = []
      const take = (event: PlayerEvent) => {
        if (event.type !== 'mediaKey') player.apply(event)
        else if (event.key === 'next') actions.playNext()
        else actions.playPrevious()
      }
      stops.push(await client.onEvent((event) => (early ? early.push(event) : take(event))))
      const snapshot = await client.snapshot()
      stops.push(player.subscribe(follow))
      player.load(snapshot)
      for (const event of early) take(event)
      early = null

      const onKey = (event: KeyboardEvent) => {
        // The controls must be there before the focus can move to them.
        if (event.key === 'Tab') controls.wake()
        // In the last minute before it stops, any key means "I am still here". The buttons keep their own keys.
        if (ui.get().sleepLeft !== null && !(event.target instanceof Element && event.target.closest('.pill'))) {
          event.preventDefault()
          return actions.keepWatching()
        }
        // A question on top keeps the keys to itself.
        if (event.key !== 'Escape' && document.querySelector('.dialog')) return
        handleKey(event, actions, filmOpen(player.get()))
      }
      const onKeyUp = (event: KeyboardEvent) => handleKeyUp(event, actions)
      // Let go outside the window, or in another app.
      const letGo = () => void actions.release()
      let at = { x: -1, y: -1 }
      const onMouse = (event: MouseEvent) => {
        // WebKit also reports a "move" when the page changes under a resting mouse.
        if (event.screenX === at.x && event.screenY === at.y) return
        at = { x: event.screenX, y: event.screenY }
        controls.wake()
      }
      window.addEventListener('keydown', onKey)
      window.addEventListener('keyup', onKeyUp)
      window.addEventListener('mousemove', onMouse)
      const ends = ['pointerup', 'pointercancel', 'blur']
      for (const end of ends) window.addEventListener(end, letGo)
      stops.push(() => ends.forEach((end) => window.removeEventListener(end, letGo)), () => window.removeEventListener('keyup', onKeyUp))
      stops.push(() => window.removeEventListener('keydown', onKey), () => window.removeEventListener('mousemove', onMouse))

      stops.push(await client.onFullscreen((fullscreen) => ui.set({ fullscreen })))
      if (isWindows) stops.push(await client.onMaximized((maximized) => ui.set({ maximized })))
      stops.push(await client.onFileDrag((drag) => {
        if (drag.type === 'enter') actions.dragOver(drag.paths)
        else if (drag.type === 'leave') actions.dragLeave()
        else void actions.drop(drag.paths)
      }))
      stops.push(await client.onShare(heardShare))
      stops.push(await client.onClosing(() => ui.set({ dialog: { kind: 'closing' } })))
      stops.push(await client.onLibraryChange(refreshStart))
      stops.push(await client.onDetailsChange(() => {
        // A page that is still waiting asks for itself.
        if (ui.get().about?.details) void actions.refreshAbout()
      }))
      window.addEventListener('focus', refreshStart)
      stops.push(() => window.removeEventListener('focus', refreshStart))
      // Not waited for: macOS may first ask whether the app may look into Downloads.
      const library = quietly(refresh.library())
      await Promise.all([quietly(refresh.recent()), quietly(refresh.history()), quietly(refresh.settings()), ...(frozen ? [library] : [])])
      // Only the pretend player starts with a page open.
      if (ui.get().about) void actions.refreshAbout()
      ui.set({ ready: true })
    },

    stop() {
      for (const stop of stops.splice(0)) stop()
      cues.stop()
      controls.stop()
      countdown.cancel()
      clearInterval(counting)
      sleep.stop()
      previews.clear()
      actions.stop()
    },
  }
}
