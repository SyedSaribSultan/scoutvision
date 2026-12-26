// What the components use. Each hook hands over ready values, and props to spread where behaviour is needed.
import {
  createContext, type KeyboardEvent, type PointerEvent, type RefObject, useContext, useEffect, useLayoutEffect, useMemo, useRef, useState,
} from 'react'
import { type Actions, speeds } from './actions'
import { aboutFacts, aboutHead, aboutTags, missingStory } from './about'
import type { Arriving, Cue, FilmChoice, Found, LibraryPlace, LinkTrouble, Neighbour, Party, Picture, Quality, RecentFilm, Settings, SubtitleLook, SubtitleSlot } from './contract'
import { fileName } from './files'
import {
  audioName, clock, delayName, errorText, folderName, nameTracks, percent, pictureFormat, pictureFrames, pictureShown, pictureSize, pictureTags, placeTags,
  soundChanged, soundDelivered, soundFormat, soundTag, speedName, spokenTime, subtitleName, wallClock,
} from './format'
import { evenings } from './history'
import { introAt } from './intro'
import { awayNote, awayPlace, folderNote, inOrder, searchLibrary, trailTo, upNext } from './library'
import { isBelow, isUrdu, myLook, pictureScale, sampleCue, spacing, textSize } from './looks'
import { barInset, type Box, leftInWindow, placePictures, type Size, textInset, videoBox } from './placement'
import type { Session } from './session'
import { asking, lineSpeed } from './sharing'
import { type PlayerState, useStore } from './store'
import type { CardFilm, Menu, Sleep, Ui } from './ui'

const SessionContext = createContext<Session | null>(null)
export const SessionProvider = SessionContext.Provider

export function useSession(): Session {
  const session = useContext(SessionContext)
  if (!session) throw new Error('This needs a SessionProvider above it.')
  return session
}
export const useActions = (): Actions => useSession().actions
export const useUi = <S,>(select: (ui: Ui) => S): S => useStore(useSession().ui, select)
/** While `active` is false the component keeps still, so a hidden control costs nothing. */
export const usePlayer = <S,>(select: (player: PlayerState) => S, active = true): S => useStore(useSession().player, select, active)

// The page

export type Screen = 'starting' | 'start' | 'film' | 'error'

export function useScreen(): Screen {
  const ready = useUi((ui) => ui.ready)
  const state = usePlayer((player) => player.state)
  if (state === 'error') return 'error'
  if (state !== 'idle') return 'film'
  return ready ? 'start' : 'starting'
}

function useWindowButtonsShown(): boolean {
  const film = useScreen() === 'film'
  const controls = useUi((ui) => ui.controls)
  const small = useUi((ui) => ui.small)
  return !small && (!film || controls)
}

/** Whatever needs more room than the small window has brings the big one back. */
export function useSmall(): boolean {
  const { setSmall } = useActions()
  const screen = useScreen()
  const small = useUi((ui) => ui.small)
  const menu = useUi((ui) => ui.menu !== null)
  const dialog = useDialog() !== null
  const needsRoom = screen !== 'film' || menu || dialog
  useEffect(() => {
    if (small && needsRoom) void setSmall(false)
  }, [small, needsRoom, setSmall])
  return small && screen === 'film'
}

/** The system's window buttons come and go with the controls over a film. */
export function useWindowButtons() {
  const { showWindowButtons } = useActions()
  const shown = useWindowButtonsShown()
  useEffect(() => showWindowButtons(shown), [showWindowButtons, shown])
}

/** For the window buttons that the page draws itself. */
export function useWindowButtonsRegion() {
  const { controls } = useSession()
  const shown = useWindowButtonsShown()
  // In fullscreen they go away under the pointer, and cannot report that it left.
  useEffect(() => () => controls.hold('pointer', false), [controls])
  return {
    inert: !shown, 'data-shown': shown,
    onPointerEnter: () => controls.hold('pointer', true),
    onPointerLeave: () => controls.hold('pointer', false),
  }
}

const isEmptySpot = (target: EventTarget) =>
  target instanceof Element && !target.closest('button, a, input, select, textarea, label, summary, [role], [data-solid]')

/**
 * For the outermost element: press and move an empty spot to move the window, double-click it for fullscreen.
 * A click on the film plays or pauses at once. A double-click does so twice, which leaves the film as it was.
 * Held down, the film runs fast instead.
 */
export function useStage() {
  const { ui, player, actions } = useSession()
  const pressed = useRef<{ x: number; y: number } | null>(null)
  const closesMenu = useRef(false)
  const isOnBar = (target: EventTarget) => target instanceof Element && target.closest('[data-shown]') !== null
  useEffect(() => {
    // On the window, because the open menu closes itself before the press arrives here.
    const onPress = () => void (closesMenu.current = ui.get().menu !== null)
    window.addEventListener('pointerdown', onPress, true)
    return () => window.removeEventListener('pointerdown', onPress, true)
  }, [ui])
  return {
    onPointerDown(event: PointerEvent) {
      pressed.current = event.button === 0 && isEmptySpot(event.target) ? { x: event.clientX, y: event.clientY } : null
      if (pressed.current && !closesMenu.current && !isOnBar(event.target)) actions.press()
    },
    onPointerMove(event: PointerEvent) {
      const from = pressed.current
      // Waits for a real move, because a window drag swallows the double-click.
      if (!from || ui.get().fast || Math.hypot(event.clientX - from.x, event.clientY - from.y) < 4) return
      pressed.current = null
      actions.release()
      actions.startWindowDrag()
    },
    onPointerUp(event: PointerEvent) {
      pressed.current = null
      const isClick = actions.release() && isEmptySpot(event.target) && !isOnBar(event.target)
      if (isClick && ['playing', 'paused', 'waiting', 'seeking'].includes(player.get().state)) actions.toggle()
    },
    onDoubleClick(event: { target: EventTarget }) {
      if (isEmptySpot(event.target)) void actions.toggleFullscreen()
    },
  }
}

/**
 * For the title bar and the control bar. Hidden bars stay in the page, out of reach, so they can fade.
 * Style on `data-shown`. Subtitles keep clear of the measured bar.
 */
export function useControlsRegion(edge: 'top' | 'bottom') {
  const { controls, ui } = useSession()
  const shown = useUi((state) => state.controls)
  const ref = useRef<HTMLDivElement>(null)

  useLayoutEffect(() => {
    const bar = ref.current!
    const name = edge === 'top' ? 'topInset' : 'bottomInset'
    // The layout place, which a sliding animation does not change.
    const measure = () => ui.set({ [name]: edge === 'top' ? bar.offsetTop + bar.offsetHeight : window.innerHeight - bar.offsetTop })
    const observer = new ResizeObserver(measure)
    observer.observe(bar)
    window.addEventListener('resize', measure)
    measure()
    return () => {
      observer.disconnect()
      window.removeEventListener('resize', measure)
      ui.set({ [name]: 0 })
      // A bar that goes away cannot report that the pointer or the focus left it.
      controls.hold('pointer', false)
      controls.hold('focus', false)
    }
  }, [edge, ui, controls])

  return {
    ref,
    inert: !shown,
    'data-shown': shown,
    onPointerEnter: () => controls.hold('pointer', true),
    onPointerLeave: () => controls.hold('pointer', false),
    onFocus: (event: { target: Element }) => controls.hold('focus', event.target.matches(':focus-visible')),
    onBlur: () => controls.hold('focus', false),
  }
}

/** Something to wait for, once it lasts long enough to be worth showing. */
export function useBusy(): 'opening' | 'catchingUp' | null {
  const frozen = useSession().frozen
  const busy = usePlayer(({ state, firstFrame }) =>
    state === 'loading' && !firstFrame ? 'opening' : state === 'loading' || state === 'waiting' || state === 'seeking' ? 'catchingUp' : null)
  const [lasting, setLasting] = useState(frozen)
  useEffect(() => {
    if (!busy || frozen) return
    const timer = setTimeout(() => setLasting(true), 330)
    return () => {
      clearTimeout(timer)
      setLasting(false)
    }
  }, [busy, frozen])
  return lasting ? busy : null
}

// Tooltips

/** Space between a tooltip and its element, and around it at the edge of the window. */
const [tipGap, tipMargin] = [6, 8]

/** The system's own tooltips wait before they show. These do not. */
export function useTooltip() {
  const [target, setTarget] = useState<HTMLElement | null>(null)
  const ref = useRef<HTMLDivElement>(null)

  useEffect(() => {
    const find = (at: EventTarget | null) => {
      const element = at instanceof Element ? at.closest<HTMLElement>('[data-tip]') : null
      // A name that is there in full needs no second one. An open menu says what its button does.
      const isPlain = element?.hasAttribute('data-may-shorten') && element.scrollWidth <= element.clientWidth
      return isPlain || element?.ariaExpanded === 'true' ? null : element
    }
    let under: EventTarget | null = null
    const onOver = (event: globalThis.PointerEvent) => {
      const element = event.target instanceof Element ? event.target.closest('[data-tip]') : null
      // After a press the tooltip stays away until the pointer has left.
      if (element === under) return
      under = element
      setTarget(event.pointerType === 'touch' ? null : find(element))
    }
    const onFocus = ({ target }: FocusEvent) => {
      if (target instanceof Element && target.matches(':focus-visible')) setTarget(find(target))
    }
    const hide = () => setTarget(null)
    const leave = () => ((under = null), hide())
    const stop = new AbortController()
    const on = { signal: stop.signal, capture: true }
    document.addEventListener('pointerover', onOver, on)
    document.documentElement.addEventListener('pointerleave', leave, { signal: stop.signal })
    document.addEventListener('focusin', onFocus, on)
    for (const name of ['pointerdown', 'keydown', 'scroll', 'focusout']) document.addEventListener(name, hide, on)
    window.addEventListener('blur', leave, on)
    return () => stop.abort()
  }, [])

  const controls = useUi((ui) => ui.controls)
  useEffect(() => {
    if (!controls) setTarget(null)
  }, [controls])

  // An element that goes away under a resting pointer says nothing about it.
  useEffect(() => {
    if (!target) return
    const observer = new MutationObserver(() => target.isConnected || setTarget(null))
    observer.observe(document.body, { childList: true, subtree: true })
    return () => observer.disconnect()
  }, [target])

  useLayoutEffect(() => {
    const tip = ref.current
    if (!tip || !target) return
    const box = target.getBoundingClientRect()
    const { offsetWidth: width, offsetHeight: height } = tip
    const left = Math.min(Math.max(box.left + (box.width - width) / 2, tipMargin), window.innerWidth - width - tipMargin)
    const below = box.bottom + tipGap
    const fits = below + height + tipMargin <= window.innerHeight
    tip.style.translate = `${Math.round(left)}px ${Math.round(fits ? below : box.top - tipGap - height)}px`
  }, [target])

  return { text: target?.dataset.tip ?? null, ref }
}

// The library

/** The least width of a card, and the gap between two: the same as `.cards` in design.css. */
const [cardWidth, cardGap] = [248, 16]

export type LibraryView = 'waiting' | 'denied' | 'broken' | 'empty' | 'home' | 'history' | 'folder' | 'emptyFolder' | 'results' | 'nothingFound'

const noFilms: RecentFilm[] = []

/** What the start screen shows now. */
/** A film or folder whose drive is away keeps its card, and cannot be played. */
export const useAway = (path: string) => useUi((ui) => awayPlace(ui.library?.places, path))

const comesBack = ({ state, drive }: LibraryPlace) =>
  state === 'denied' ? 'Allow it in the settings of your computer.' : drive ? 'Your films come back when you connect it.' : 'Your films come back when the folder does.'

export function useLibrary() {
  const answer = useUi((ui) => ui.library)
  const path = useUi((ui) => ui.folder)
  const search = useUi((ui) => ui.search.trim())
  const recent = useUi((ui) => ui.recent) ?? noFilms
  const showsHistory = useUi((ui) => ui.showsHistory)
  const order = useUi((ui) => ui.settings?.libraryOrder) ?? 'name'
  return useMemo(() => {
    const library = answer?.folder
    const nothing = { trail: [], recent, folder: { title: '', note: '' }, folders: [], films: [], results: [], next: null, away: null, scrollKey: '' }
    if (showsHistory) return { ...nothing, view: 'history' as LibraryView, scrollKey: '#history' }
    if (!library) return { ...nothing, view: (!answer ? 'waiting' : answer.problem === 'denied' ? 'denied' : 'broken') as LibraryView }
    const trail = trailTo(library, path)
    const here = trail.at(-1)!
    const isHome = here === library
    const away = awayPlace(answer.places, here.path)
    const results = search ? searchLibrary(library, search) : []
    const isEmpty = !here.folders.length && !here.films.length
    const view: LibraryView = search ? (results.length ? 'results' : 'nothingFound') : isEmpty ? (isHome ? 'empty' : 'emptyFolder') : isHome ? 'home' : 'folder'
    return {
      // Results come from every folder, so no single place is named.
      view, trail: search ? [] : trail, recent, results,
      folder: { title: here.title, note: away ? `${awayNote(away)}. ${comesBack(away)}` : folderNote(here) },
      away: away ?? null,
      folders: inOrder(here.folders, order), films: inOrder(here.films, order),
      next: isHome || away ? null : upNext(here),
      scrollKey: search ? `?${search}` : here.path,
    }
  }, [answer, path, search, recent, order, showsHistory])
}

/** What was watched, evening by evening. Null until the shell has answered. */
export function useHistory() {
  const views = useUi((ui) => ui.history)
  return useMemo(() => views && evenings(views, new Date()), [views])
}

/** Spread on the card of a film, for a right click, and on the button that opens the same menu. */
export function useCardMenu(film: CardFilm) {
  const { ui, actions } = useSession()
  const open = useUi(({ menu, card }) => menu === 'film' && card?.path === film.path)
  return {
    card: {
      onContextMenu(event: { preventDefault(): void }) {
        event.preventDefault()
        actions.openCardMenu(film)
      },
    },
    button: {
      'aria-expanded': open, 'aria-haspopup': 'dialog' as const,
      // Every card has such a button. The menu goes to the one that carries its name.
      'data-menu-button': open ? 'film' : undefined,
      onClick: () => (ui.get().card?.path === film.path ? actions.closeMenu() : actions.openCardMenu(film)),
    },
  }
}

export function useOrderChoices(): Choice[] {
  const { changeSettings, closeMenu } = useActions()
  const order = useUi((ui) => ui.settings?.libraryOrder) ?? 'name'
  const choice = (id: Settings['libraryOrder'], label: string): Choice => ({
    id, label, note: '', chosen: order === id,
    choose() {
      void changeSettings({ libraryOrder: id })
      closeMenu()
    },
  })
  return [choice('name', 'Name'), choice('newest', 'Newest first')]
}

/** How many cards fit in one row of the element. */
export function useRowLength() {
  const ref = useRef<HTMLElement>(null)
  const [length, setLength] = useState(4)
  useLayoutEffect(() => {
    const measure = () => setLength(Math.max(1, Math.floor((ref.current!.clientWidth + cardGap) / (cardWidth + cardGap))))
    const observer = new ResizeObserver(measure)
    observer.observe(ref.current!)
    measure()
    return () => observer.disconnect()
  }, [])
  return { ref, length }
}

const scrolled = new Map<string, number>()

/** Spread on the part that scrolls. Coming back to a folder, or from a film, finds it where it was left. */
export function useKeptScroll(key: string) {
  const { ui, actions } = useSession()
  const ref = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    ref.current!.scrollTop = scrolled.get(key) ?? 0
  }, [key])
  return {
    ref,
    onScroll() {
      scrolled.set(key, ref.current!.scrollTop)
      // The card has moved away from under its menu.
      if (ui.get().menu === 'film') actions.closeMenu()
    },
  }
}

/** Arrow keys go from card to card, and from the search field to the first. Enter in the field opens the first. */
export function useCardKeys() {
  return {
    onKeyDown(event: KeyboardEvent<HTMLElement>) {
      const { key, target } = event
      const cards = [...event.currentTarget.querySelectorAll<HTMLElement>('.card-open:not(:disabled)')]
      if (!cards.length || !(target instanceof HTMLElement)) return
      const inField = target instanceof HTMLInputElement
      const at = cards.indexOf(target)
      if (inField ? key !== 'ArrowDown' && key !== 'Enter' : !key.startsWith('Arrow') ) return
      event.preventDefault()
      if (inField && key === 'Enter') return cards[0]!.click()
      if (at < 0) return cards[0]!.focus()
      const next = key === 'ArrowLeft' ? cards[at - 1] : key === 'ArrowRight' ? cards[at + 1] : nearestRow(cards, target, key === 'ArrowDown' ? 1 : -1)
      next?.focus()
    },
  }
}

/** The card above or below: the closest row, and in it the closest card. */
function nearestRow(cards: HTMLElement[], from: HTMLElement, direction: 1 | -1): HTMLElement | undefined {
  const box = from.getBoundingClientRect()
  const away = (card: HTMLElement) => (card.getBoundingClientRect().top - box.top) * direction
  const aside = (card: HTMLElement) => Math.abs(card.getBoundingClientRect().left - box.left)
  return cards.filter((card) => away(card) > 8).sort((a, b) => away(a) - away(b) || aside(a) - aside(b))[0]
}

// Menus

/** Spread on the button that opens a menu. */
export function useMenuButton(menu: Menu) {
  const actions = useActions()
  const open = useUi((ui) => ui.menu === menu)
  return { 'aria-expanded': open, 'aria-haspopup': 'dialog' as const, 'data-menu-button': menu, onClick: () => actions.toggleMenu(menu) }
}

const buttonOf = (menu: Menu) => document.querySelector<HTMLElement>(`[data-menu-button="${menu}"]`)
const focusables = (ref: RefObject<HTMLElement | null>) => [...(ref.current?.querySelectorAll<HTMLElement>('button:not(:disabled), input:not(:disabled)') ?? [])]

/**
 * Spread on the open menu, which is in the page only while it is open. Any press outside closes it.
 * It is centred on its button and kept inside the window. `--menu-room` is the height there is above the bar.
 * `page` names what the menu shows, for a menu that swaps its content.
 */
export function useMenuPanel(menu: Menu, page?: string) {
  const actions = useActions()
  const ref = useRef<HTMLDivElement>(null)
  /** Opened with the keyboard: the focus moves in, and back to the button afterwards. */
  const byKeyboard = useRef(false)

  useLayoutEffect(() => {
    const panel = ref.current!
    const place = () => {
      const button = buttonOf(menu)?.getBoundingClientRect()
      if (button && menu === 'film') {
        // Below its button, or as low as the window lets it.
        panel.style.left = `${leftInWindow(button.right - panel.offsetWidth / 2, panel.offsetWidth, window.innerWidth)}px`
        panel.style.top = `${Math.max(12, Math.min(button.bottom + 4, window.innerHeight - panel.offsetHeight - 12))}px`
        return
      }
      const parent = panel.offsetParent?.getBoundingClientRect()
      if (!button || !parent) return
      // A button that is hidden in a narrow window has no place. The menu then goes to the right.
      const centre = button.width ? button.left + button.width / 2 : window.innerWidth
      panel.style.left = `${leftInWindow(centre, panel.offsetWidth, window.innerWidth) - parent.left}px`
      panel.style.setProperty('--menu-room', `${parent.top - 24}px`)
    }
    const observer = new ResizeObserver(place)
    observer.observe(panel)
    window.addEventListener('resize', place)
    place()
    return () => {
      observer.disconnect()
      window.removeEventListener('resize', place)
    }
  }, [menu])

  useEffect(() => {
    const button = buttonOf(menu)
    byKeyboard.current = button !== null && document.activeElement === button && button.matches(':focus-visible')
    const onPress = (event: Event) => {
      if (!(event.target instanceof Element) || ref.current?.contains(event.target)) return
      // The button closes its own menu.
      if (event.target.closest(`[data-menu-button="${menu}"]`)) return
      byKeyboard.current = false
      actions.closeMenu()
    }
    document.addEventListener('pointerdown', onPress, true)
    return () => {
      document.removeEventListener('pointerdown', onPress, true)
      if (byKeyboard.current) button?.focus()
    }
  }, [menu, actions])

  useEffect(() => {
    if (byKeyboard.current) focusables(ref)[0]?.focus()
  }, [page])

  return {
    ref,
    role: 'dialog',
    'data-menu': menu,
    onKeyDown(event: KeyboardEvent) {
      const step = event.key === 'ArrowDown' ? 1 : event.key === 'ArrowUp' ? -1 : 0
      const items = focusables(ref)
      const at = items.indexOf(document.activeElement as HTMLElement)
      if (!step || at < 0) return
      // Taken here, so the volume stays as it is.
      event.preventDefault()
      items[(at + step + items.length) % items.length]?.focus()
    },
  }
}

// Time

/** The time to show: the finger's while dragging, the film's otherwise. */
export function useTimes() {
  const shown = useUi((ui) => ui.controls)
  const total = usePlayer((player) => player.duration, shown)
  const scrub = useUi((ui) => ui.scrub)
  // Whole seconds, so this renders once a second and not on every tick.
  const second = usePlayer((player) => Math.floor(player.position), shown)
  const now = Math.floor(scrub ?? second)
  const long = total >= 3600
  return { now: clock(now, long), /** Empty until the length is known. */ left: total ? `-${clock(Math.floor(total) - now, long)}` : '' }
}

/** Whether to offer a way past the opening: when it begins, and later on with the controls. */
export function useSkipIntro(): boolean {
  const isFree = useUi((ui) => !ui.menu && !ui.details && ui.scrub === null)
  const controls = useUi((ui) => ui.controls)
  const intro = usePlayer((player) => {
    const intro = introAt(player.chapters, player.position)
    return intro && (intro.isNew ? 'new' : 'old')
  })
  return isFree && (intro === 'new' || (intro === 'old' && controls))
}

export function useTimeline() {
  const { ui, actions } = useSession()
  const ref = useRef<HTMLDivElement>(null)
  const shown = useUi((state) => state.controls)
  const duration = usePlayer((player) => player.duration, shown)
  const chapters = usePlayer((player) => player.chapters, shown)
  const buffered = usePlayer((player) => player.buffered, shown)
  const playing = usePlayer((player) => player.position, shown)
  const scrub = useUi((state) => state.scrub)
  const hover = useUi((state) => state.hover)
  const position = scrub ?? playing
  const arriving = useArrivingFilm()
  const quality = useUi((ui) => ui.share?.quality)
  const spans = quality && !quality.isFull && quality.id === arriving?.id ? quality.spans : arriving?.spans

  const part = (seconds: number, from = 0, to = duration) => (to > from ? Math.min(Math.max((seconds - from) / (to - from), 0), 1) : 0)
  const timeAt = (event: PointerEvent) => {
    const { left, width } = ref.current!.getBoundingClientRect()
    return part(event.clientX, left, left + width) * duration
  }
  const starts = [0, ...chapters.map(({ start }) => start).filter((start) => start > 0 && start < duration)]
  // A film on its way shows what has arrived, in as many parts as there are.
  const here = spans ? spans.map(([from, to]) => [from * duration, to * duration] as const) : [[0, Math.max(buffered, position)] as const]
  const inside = (parts: (readonly [number, number])[], from: number, to: number) =>
    parts.filter(([start, end]) => end > from && start < to).map(([start, end]) => [part(start, from, to), part(end, from, to)] as const)
  const pointed = scrub ?? hover
  const { previews } = useSession()
  const picture = useStore(previews.shown, (preview) => preview)
  useEffect(() => {
    if (pointed !== null && duration) previews.want(pointed, duration)
  }, [previews, pointed, duration])

  return {
    /** From 0 to 1 along the line. */
    position: part(position),
    dragging: scrub !== null,
    /** One stretch per chapter, or one for the whole film. `played` and the parts that are `here` fill each from 0 to 1. */
    stretches: starts.map((from, i) => {
      const to = starts[i + 1] ?? duration
      return { from: part(from), size: part(to) - part(from), played: part(position, from, to), here: inside(here, from, to) }
    }),
    /** What the pointer is on. */
    pointer: pointed === null ? null : {
      at: part(pointed), time: clock(pointed, duration >= 3600), chapter: chapters.findLast(({ start }) => start <= pointed)?.title ?? null, picture,
    },
    /** Spread on the element whose width is the length of the film. */
    slider: {
      ref,
      role: 'slider',
      tabIndex: 0,
      'aria-label': 'Place in the film',
      'aria-valuemin': 0,
      'aria-valuemax': Math.floor(duration),
      'aria-valuenow': Math.floor(position),
      'aria-valuetext': `${spokenTime(position)} of ${spokenTime(duration)}`,
      onPointerDown(event: PointerEvent) {
        if (event.button !== 0 || !duration) return
        ref.current!.setPointerCapture(event.pointerId)
        actions.scrubTo(timeAt(event))
      },
      onPointerMove(event: PointerEvent) {
        if (!duration) return
        ui.set({ hover: timeAt(event) })
        if (ui.get().scrub !== null) actions.scrubTo(timeAt(event))
      },
      onPointerUp: () => actions.scrubEnd(),
      onPointerCancel: () => actions.scrubCancel(),
      onPointerLeave: () => ui.set({ hover: null }),
    },
  }
}

/** Centres an element on a part of its parent's width (0 to 1), kept inside the window. */
export function useCentredOn(at: number) {
  const ref = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const element = ref.current!
    const parent = element.offsetParent?.getBoundingClientRect()
    if (parent) element.style.left = `${leftInWindow(parent.left + at * parent.width, element.offsetWidth, window.innerWidth) - parent.left}px`
  })
  return ref
}

// Sound, tracks and speed

export function useVolume() {
  const actions = useActions()
  const volume = usePlayer((player) => player.volume)
  const muted = usePlayer((player) => player.muted)
  return {
    /** What is heard, 0 to 1. It is 0 while the sound is off. */
    level: muted ? 0 : volume,
    label: muted ? 'Sound off' : percent(volume),
    set: actions.setVolume,
    toggleMute: actions.toggleMute,
  }
}

export interface Choice { id: number | string | null; label: string; note: string; chosen: boolean; choose(): void; disabled?: boolean }
export interface Delay { text: string; changed: boolean; earlier(): void; later(): void; reset(): void }

const delay = (seconds: number, set: (seconds: number) => void): Delay => ({
  text: seconds ? delayName(seconds) : '0.0 s', changed: seconds !== 0, earlier: () => set(seconds - 0.1), later: () => set(seconds + 0.1), reset: () => set(0),
})

export function useAudioTracks(): { choices: Choice[]; delay: Delay } {
  const actions = useActions()
  const tracks = usePlayer((player) => player.audio)
  const chosen = usePlayer((player) => player.audioId)
  const seconds = usePlayer((player) => player.audioDelay)
  const names = nameTracks(tracks, audioName)
  return {
    choices: tracks.map(({ id }, i) => ({ id, ...names[i]!, chosen: id === chosen, choose: () => actions.setAudio(id) })),
    delay: delay(seconds, actions.setAudioDelay),
  }
}

/** The list opens with the chosen row in sight. */
export function useChosenInSight() {
  const ref = useRef<HTMLUListElement>(null)
  useLayoutEffect(() => {
    const list = ref.current!
    const row = list.querySelector<HTMLElement>('[aria-pressed="true"]')?.parentElement
    if (row) list.scrollTop = row.offsetTop - (list.clientHeight - row.offsetHeight) / 2
  }, [])
  return ref
}

export function useSubtitleTracks() {
  const actions = useActions()
  const tracks = usePlayer((player) => player.subtitles)
  const mainId = usePlayer((player) => player.subtitleId)
  const secondId = usePlayer((player) => player.secondSubtitleId)
  const seconds = usePlayer((player) => player.subtitleDelay)

  const names = nameTracks(tracks, subtitleName)
  const list = (slot: SubtitleSlot, chosen: number | null): Choice[] => [
    { id: null, label: 'Off', note: '', chosen: chosen === null, choose: () => actions.setSubtitle(null, slot) },
    ...tracks.map(({ id }, i) => ({ id, ...names[i]!, chosen: id === chosen, choose: () => actions.setSubtitle(id, slot) })),
  ]
  const second = list('second', secondId).filter(({ id }) => id === null || id !== mainId)
  return {
    main: list('main', mainId),
    /** Without the track the first language shows already. */
    second,
    /** The current second language, for the row that leads to its list. */
    secondLabel: second.find(({ chosen }) => chosen)?.label ?? 'Off',
    /** A second language needs a first one, and another track to choose. */
    canHaveSecond: mainId !== null && second.length > 1,
    delay: delay(seconds, actions.setSubtitleDelay),
    addFile: actions.pickSubtitle,
  }
}

export function useSpeed(): { label: string; choices: Choice[] } {
  const actions = useActions()
  const speed = usePlayer((player) => player.speed)
  return {
    label: speedName(speed),
    choices: speeds.map((value) => ({ id: value, label: speedName(value), note: value === 1 ? 'Normal' : '', chosen: value === speed, choose: () => actions.setSpeed(value) })),
  }
}

/** The look of the subtitles, and how to change it. */
export function useLook(): [look: SubtitleLook, change: (patch: Partial<SubtitleLook>) => void] {
  return [useUi((ui) => ui.settings?.subtitleLook) ?? myLook, useActions().changeLook]
}

/** When the film should stop by itself. Every choice says what time that would be. */
export function useSleepChoices(): { choices: Choice[]; now: string } {
  const { setSleep, sleepLater, closeMenu } = useActions()
  const { frozen } = useSession()
  const sleep = useUi((ui) => ui.sleep)
  const isSeries = useUi((ui) => (ui.next ?? ui.previous)?.isSeries ?? false)
  // Asked for while the menu is open, so whole minutes are enough.
  const left = usePlayer((player) => Math.round((player.duration - player.position) / player.speed / 60))
  const at = (minutes: number) => wallClock((frozen ? new Date(2026, 11, 25, 22, 27).getTime() : Date.now()) + minutes * 60_000)
  const choice = (id: string, label: string, note: string, chosen: boolean, set: () => void, disabled = false): Choice => ({
    id, label, note, chosen, disabled,
    choose() {
      set()
      closeMenu()
    },
  })
  const timed = (minutes: number, label: string) => {
    const chosen = sleep?.kind === 'time' && sleep.minutes === minutes
    return choice(label, label, chosen ? wallClock(sleep.at) : at(minutes), chosen, () => sleepLater(minutes))
  }
  const now = !sleep ? 'Off' : sleep.kind === 'end' ? 'At the end' : sleep.kind === 'time' ? wallClock(sleep.at) : sleep.left > 1 ? 'After the next one' : 'After this one'
  const is = (kind: Sleep['kind'] | undefined) => sleep?.kind === kind
  return {
    now,
    choices: [
      choice('off', 'Off', '', !sleep, () => setSleep(null)),
      choice('end', isSeries ? 'At the end of this episode' : 'At the end of this film', at(left), is('end'), () => setSleep({ kind: 'end' })),
      timed(30, 'In 30 minutes'), timed(45, 'In 45 minutes'), timed(60, 'In 1 hour'),
      choice('episodes', 'After 2 episodes', isSeries ? '' : 'For series', is('episodes'), () => setSleep({ kind: 'episodes', left: 2 }), !isSeries),
    ],
  }
}

export function useSettings(): [settings: Settings | null, change: (patch: Partial<Settings>) => void] {
  return [useUi((ui) => ui.settings), useActions().changeSettings]
}

// Panels and moments

/** Beside the title: the year or the episode, then picture and sound. The name of an episode stays plain text. */
export function useFilmTags(): { name: string | null; tags: string[] } {
  const film = usePlayer((player) => player.film)
  const picture = usePlayer((player) => player.picture)
  const track = usePlayer((player) => player.audio.find(({ id }) => id === player.audioId))
  const place = placeTags(film?.subtitle ?? null)
  return { name: place.name, tags: [...place.tags, ...(picture ? pictureTags(picture) : []), ...(track ? [soundTag(track)] : [])] }
}

export interface FactGroup { name: string; headline: string; rows: { label: string; value: string }[] }

export function useDetails(): FactGroup[] {
  const film = usePlayer((player) => player.film)
  const picture = usePlayer((player) => player.picture)
  const sound = usePlayer((player) => player.sound)
  const track = usePlayer((player) => player.audio.find(({ id }) => id === player.audioId))
  const changed = useUi((ui) => ui.settings && soundChanged(ui.settings))
  const group = (name: string, headline: string, rows: Record<string, string | null>): FactGroup => ({
    name, headline, rows: Object.entries(rows).flatMap(([label, value]) => (value ? [{ label, value }] : [])),
  })
  const groups: FactGroup[] = []
  if (picture) groups.push(group('Picture', pictureShown(picture), { Size: pictureSize(picture), Frames: pictureFrames(picture), Format: pictureFormat(picture) }))
  if (sound) groups.push(group('Sound', soundDelivered(sound, track), { Track: track ? audioName(track).label : null, Format: track ? soundFormat(track) : null, Changed: changed }))
  if (film) groups.push(group('File', fileName(film.path), { Folder: folderName(film.path) }))
  return groups
}

/** The buttons for the films before and after. Null for a film that is alone in its folder. */
export function useNeighbours() {
  const { playPrevious, playNext } = useActions()
  const previous = useUi((ui) => ui.previous)
  const next = useUi((ui) => ui.next)
  if (!previous && !next) return null
  const kind = (previous ?? next)!.isSeries ? 'episode' : 'video'
  const button = (word: string, film: Neighbour | null, onClick: () => void) =>
    ({ label: `${word} ${film ? (film.isSeries ? 'episode' : 'video') : kind}`, disabled: !film, onClick })
  return { previous: button('Previous', previous, playPrevious), next: button('Next', next, playNext) }
}

/** What to show once the film is over: the next episode, or that this was the end. */
export function useEnding() {
  const actions = useActions()
  const next = useUi((ui) => (ui.next?.isSeries ? ui.next : null))
  const secondsLeft = useUi((ui) => ui.countdown)
  const dismissed = useUi((ui) => ui.nextDismissed)
  const ended = usePlayer((player) => player.state === 'ended')
  return {
    show: !ended ? null : next && !dismissed ? ('next' as const) : ('end' as const),
    next,
    heading: secondsLeft === null ? 'Next episode' : `Next episode in ${secondsLeft} ${secondsLeft === 1 ? 'second' : 'seconds'}`,
    playNext: actions.playNext,
    notNow: actions.cancelNext,
    watchAgain: actions.toggle,
    back: actions.close,
  }
}

export function useError() {
  const actions = useActions()
  const error = usePlayer((player) => player.error)
  const film = usePlayer((player) => player.film)
  const path = useUi((ui) => ui.path)
  const listed = useUi((ui) => ui.recent?.find((film) => film.path === path))
  const missing = error?.kind === 'notFound' ? listed : undefined
  return {
    ...(missing ? { title: `${missing.title} is not where it was`, reason: 'Is its drive connected?' } : errorText(error ?? { kind: 'other', message: '' })),
    /** The film or file it is about. Null when the title names it already, or when it is not known. */
    name: missing ? null : (film?.title ?? (path && fileName(path))),
    retry: path ? actions.retry : null,
    openAnother: actions.pickFilm,
    /** Only for a film from the recent list that is gone. */
    removeFromList: missing
      ? () => {
          void actions.forget(missing.id)
          actions.close()
        }
      : null,
  }
}

// Subtitles

/** The part of the window the video picture covers. */
export function useVideoBox(): { box: Box; window: Size } {
  const picture = usePlayer((player) => player.picture)
  const [size, setSize] = useState({ width: window.innerWidth, height: window.innerHeight })
  useEffect(() => {
    const measure = () => setSize({ width: window.innerWidth, height: window.innerHeight })
    window.addEventListener('resize', measure)
    return () => window.removeEventListener('resize', measure)
  }, [])
  return { box: videoBox(size, picture), window: size }
}

const sample: Cue[] = [sampleCue]

function useIsUrdu(slot: SubtitleSlot): boolean {
  const cues = usePlayer((player) => player.cues[slot])
  const language = usePlayer((player) => player.subtitles.find(({ id }) => id === (slot === 'main' ? player.subtitleId : player.secondSubtitleId))?.language ?? null)
  return useMemo(() => isUrdu(language, cues), [language, cues])
}

/** The cues to draw now, and where. All places are in pixels from the picture's top left corner. */
export function useSubtitles() {
  const visible = useStore(useSession().cues, (cues) => cues)
  const [look] = useLook()
  // While the look is being chosen there is always a line to see it on.
  const isTrying = useUi(({ menu, page }) => menu === 'subtitles' && page !== null && page !== 'second')
  const cues = useMemo(() => (isTrying && !visible.main.length ? { ...visible, main: sample } : visible), [visible, isTrying])
  const mainUrdu = useIsUrdu('main')
  const secondUrdu = useIsUrdu('second')
  const { box, window } = useVideoBox()
  const shown = useUi((ui) => ui.controls)
  const topInset = useUi((ui) => ui.topInset)
  const bottomInset = useUi((ui) => ui.bottomInset)
  const isInParty = useParty() !== null
  const lowText = useRef<HTMLDivElement>(null)
  const [lowTextHeight, setLowTextHeight] = useState(0)

  const top = textInset(box, box.top, shown ? topInset : 0)
  const blackBar = window.height - box.top - box.height
  const inBar = look.inBlackBar ? barInset(blackBar, textSize(look, 'main', box.height) * spacing(look, mainUrdu)) : null
  const bottom = textInset(box, blackBar, shown ? bottomInset : 0, inBar ?? (box.height * look.height) / 100)
  const floor = box.height - bottom
  const mainTextIsLow = cues.main.some(({ body }) => body.type === 'text' && body.align <= 3)
  const secondHasPicture = cues.second.some(({ body }) => body.type === 'picture')

  // Only a second picture above the main text needs to know how tall that text came out.
  useLayoutEffect(() => {
    if (mainTextIsLow && secondHasPicture) setLowTextHeight(lowText.current?.offsetHeight ?? 0)
  }, [mainTextIsLow, secondHasPicture, cues, box.height, bottom])

  // A picture keeps its place on the disc and only moves up when the controls would cover it.
  const pictures = placePictures(cues.main, cues.second, box, shown ? floor : box.height, mainTextIsLow ? floor - lowTextHeight : null,
    { scale: pictureScale(look), lift: (box.height * (look.height - myLook.height)) / 100 })
  const lowPictures = pictures.main.filter(({ top, height }) => top + height / 2 > box.height / 2)
  return {
    box,
    pictures: [...pictures.main, ...pictures.second],
    text: cues,
    look,
    isUrdu: { main: mainUrdu, second: secondUrdu },
    /** The second language comes under the first. */
    secondBelow: isBelow(look),
    /** What stands at the right edge, and the text steps out from under it. */
    beside: useUi(({ menu, chat }) => (menu === 'subtitles' ? 'menu' : chat && isInParty ? 'chat' : undefined)),
    /** Space to keep free above and below the text. */
    top,
    bottom: Math.max(bottom, ...lowPictures.map(({ top }) => box.height - top + box.height * 0.01)),
    /** For the element that holds the text at the bottom. */
    lowText,
  }
}

// Friends

/** The party whose film is open here, once the viewer is in it. */
export function useParty(): Party | null {
  const party = useUi((ui) => ui.share?.party) ?? null
  const film = usePlayer((player) => player.film?.id)
  return party && party.film?.id === film && ['in', 'hostAway', 'opening'].includes(party.stage) ? party : null
}

/** The open film, while it is still on its way here. */
export function useArrivingFilm(): Arriving | undefined {
  const film = usePlayer((player) => player.film)
  return useUi((ui) => (film?.path.startsWith('http:') ? ui.share?.arriving.find(({ id, state }) => id === film.id && state !== 'inLibrary') : undefined))
}

/** The quality of a film on its way, and what else it can be. Null when there is nothing to choose. */
export function useQuality(): { label: string; choices: Choice[] } | null {
  const { setQuality } = useActions()
  const arriving = useArrivingFilm()
  const quality = useUi((ui) => ui.share?.quality) ?? null
  const duration = usePlayer((player) => player.duration)
  if (!arriving || quality?.id !== arriving.id) return null
  const { id, chosen, lines, isFull, best } = quality
  const choice = (name: Quality, label: string, note: string): Choice => ({ id: name, label, note, chosen: name === chosen, choose: () => setQuality(id, name) })
  return {
    label: isFull ? 'Full' : lines ? `${lines}` : 'Auto',
    choices: [
      choice('automatic', 'Automatic', chosen !== 'automatic' ? '' : isFull ? 'Full film now' : lines ? `${lines} now` : ''),
      choice('full', 'Full film', duration ? `Needs ${lineSpeed(arriving.size, duration)}` : ''),
      choice('saveData', 'Save data', `${Math.min(best, 480)} at most`),
    ],
  }
}

export type ShownDialog =
  | { kind: 'start'; path: string; title: string } | { kind: 'join'; invite: string; copied: boolean } | { kind: 'closing' }
  | { kind: 'looking' | 'over' | 'ask' | 'room'; party: Party }
  | { kind: 'choose'; party: Party; mine: boolean }
  | { kind: 'keep'; film: Arriving }
  | { kind: 'link'; link: string } | { kind: 'torrents'; from: { link: string } | { path: string } | null }
  | { kind: 'reading'; torrent: boolean; seconds: number } | { kind: 'found'; found: Found; picture: Picture | null } | { kind: 'linkFailed'; why: LinkTrouble }
  | { kind: 'starting'; id: string; film: Arriving | undefined }
  | { kind: 'folders' }
  | { kind: 'which' }

/** One question at a time. What friends wait for goes first. */
export function useDialog(): ShownDialog | null {
  const dialog = useUi((ui) => ui.dialog)
  const share = useUi((ui) => ui.share)
  const aside = useUi((ui) => ui.roomAside)
  const linkAside = useUi((ui) => ui.linkAside)
  const knowsTorrents = useUi((ui) => ui.settings?.knowsTorrents)
  const film = usePlayer((player) => player.film?.id)
  const ended = usePlayer((player) => player.state === 'ended')
  const party = share?.party
  if (dialog?.kind === 'closing') return dialog
  if (party) {
    if (['refused', 'ended', 'failed'].includes(party.stage)) return { kind: 'over', party }
    if (!party.isHost && (party.stage === 'opening' || party.stage === 'asked')) return { kind: 'looking', party }
    if (party.stage === 'choosing') return { kind: 'choose', party, mine: share.mine !== null }
    // Once the film runs, a line at the edge asks instead.
    if (!party.order.started && asking(party).length) return { kind: 'ask', party }
    if (dialog?.kind === 'room' || (!party.order.started && !aside && party.stage !== 'hostAway')) return { kind: 'room', party }
  }
  const link = share?.link
  // Read in the background, it only comes back with an answer, and never in the middle of a film.
  if (link && !(linkAside && (link.stage === 'looking' || film))) {
    if (link.stage === 'looking') return { kind: 'reading', ...link }
    if (link.stage === 'failed') return { kind: 'linkFailed', why: link.why }
    return !link.from && !knowsTorrents ? { kind: 'torrents', from: null } : { kind: 'found', found: link, picture: share.linkPicture }
  }
  if (dialog?.kind === 'starting') return { ...dialog, film: share?.arriving.find(({ id }) => id === dialog.id) }
  if (dialog && dialog.kind !== 'room') return dialog
  const whole = ended && share?.arriving.find(({ id, state, keep }) => id === film && state === 'whole' && !keep)
  return whole ? { kind: 'keep', film: whole } : null
}

/** For a dialog: the focus goes to its first field, and stays inside while it is open. */
export function useDialogFocus() {
  const ref = useRef<HTMLFormElement>(null)
  useLayoutEffect(() => {
    const dialog = ref.current!
    const before = document.activeElement
    const first = dialog.querySelector<HTMLElement>('[data-first="true"]')
    if (first) first.focus()
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.key !== 'Tab') return
      const all = [...dialog.querySelectorAll<HTMLElement>('button:not(:disabled), input:not(:disabled)')]
      const at = all.indexOf(document.activeElement as HTMLElement)
      const next = event.shiftKey ? (at <= 0 ? all.at(-1) : null) : at < 0 || at === all.length - 1 ? all[0] : null
      if (!next) return
      event.preventDefault()
      next.focus()
    }
    window.addEventListener('keydown', onKey)
    return () => {
      window.removeEventListener('keydown', onKey)
      if (before instanceof HTMLElement && before.isConnected) before.focus()
    }
  }, [])
  return ref
}

/** The newest line stays in sight, unless the viewer is reading further up. */
export function useChatScroll(length: number) {
  const ref = useRef<HTMLUListElement>(null)
  const before = useRef(0)
  useLayoutEffect(() => {
    const list = ref.current
    if (!list) return void (before.current = 0)
    const wasAtEnd = before.current === 0 || list.scrollTop + list.clientHeight > before.current - 24
    if (wasAtEnd) list.scrollTop = list.scrollHeight
    before.current = list.scrollHeight
  }, [length])
  return ref
}

/** What somebody else is doing that needs saying for longer than a moment. */
export function usePartyLine(): { text: string; buttons: { label: string; press(): void }[] } | null {
  const { letIn, leaveParty, backToParty } = useActions()
  const party = useUi((ui) => ui.share?.party)
  const isHere = useParty() !== null
  const aside = useUi((ui) => ui.roomAside)
  const isBusy = usePlayer((player) => player.state !== 'idle')
  // Somebody went back to the library, and the party goes on without them.
  if (party?.stage === 'in' && !isHere && !isBusy && (party.order.started || aside)) {
    return { text: `The party is watching ${party.film?.title}`, buttons: [{ label: 'Back to the film', press: backToParty }, { label: party.isHost ? 'End the party' : 'Leave', press: leaveParty }] }
  }
  if (!party?.order.started) return null
  if (party.stage === 'hostAway') return { text: `${party.hostName} lost the connection. The film goes on.`, buttons: [{ label: 'Leave the party', press: leaveParty }] }
  if (party.stage !== 'in') return null
  const [guest] = asking(party)
  if (guest) return { text: `${guest.name} would like to join`, buttons: [{ label: guest.wants === 'nothing' ? 'Let in' : 'Let in and send', press: () => letIn(guest.id, true) }, { label: 'Not now', press: () => letIn(guest.id, false) }] }
  const late = party.people.find(({ id }) => id === party.order.waiting)
  if (late) return { text: late.id === party.myId ? 'The others wait until your film catches up' : `Waiting for ${late.name}`, buttons: [] }
  return null
}

// The page of a film

export function useAbout() {
  const about = useUi((ui) => ui.about)
  return useMemo(() => {
    if (!about) return null
    const { path, title, page, details, broken } = about
    const story = details?.state === 'found' ? details : null
    const words = page ? aboutHead(page, details, Date.now()) : { title: story?.title ?? title, line: '' }
    return {
      ...words, path, cover: page?.cover ?? null, story: story?.story ?? null, source: story?.source ?? null,
      tags: page ? aboutTags(page) : [], facts: page ? aboutFacts(page, details) : [], missing: missingStory(details, page?.isEpisode ?? false),
      isEpisode: page?.isEpisode ?? false, carriesOn: !!page?.position, isBroken: broken,
      /** What the file calls it, to search for. */
      name: page?.title ?? title,
    }
  }, [about])
}

/** Looks for `first` at once, and for other words when told. */
export function useFilmSearch(first: string, isSeries: boolean) {
  const { searchFilms } = useActions()
  const [answer, setAnswer] = useState<{ found: FilmChoice[] | null; error: string | null; isLooking: boolean }>({ found: null, error: null, isLooking: true })
  const latest = useRef(0)
  const search = (words: string) => {
    const mine = ++latest.current
    const tell = (news: Partial<typeof answer>) => mine === latest.current && setAnswer({ found: null, error: null, isLooking: false, ...news })
    setAnswer({ found: null, error: null, isLooking: true })
    searchFilms(words, isSeries).then((found) => tell({ found }), (error) => tell({ error: String(error) }))
  }
  useEffect(() => {
    search(first)
    return () => void latest.current++
    // Only once. Afterwards the viewer says when.
  }, [])
  return { ...answer, search }
}

/** The viewer's own key for TMDB. The key itself never comes back to the page. */
export function useDetailsKey() {
  const { hasDetailsKey, setDetailsKey } = useActions()
  const [state, setState] = useState<{ hasKey: boolean; isTrying: boolean; error: string | null }>({ hasKey: false, isTrying: false, error: null })
  useEffect(() => {
    let isHere = true
    void hasDetailsKey().then((hasKey) => isHere && setState((state) => ({ ...state, hasKey })))
    return () => { isHere = false }
  }, [hasDetailsKey])
  return {
    ...state,
    /** True when it was kept, or taken away. */
    async save(key: string): Promise<boolean> {
      setState((state) => ({ ...state, isTrying: true, error: null }))
      const error = await setDetailsKey(key)
      setState((state) => ({ hasKey: error ? state.hasKey : !!key.trim(), isTrying: false, error }))
      return !error
    },
  }
}
