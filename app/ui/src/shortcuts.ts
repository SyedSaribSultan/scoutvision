// Every key, in one table. The help sheet shows the same table.
import type { Actions } from './actions'
import { commandCap, isCommandHeld, isOtherHeld } from './platform'

interface Key {
  /** As in KeyboardEvent.key, letters in lower case. */
  key: string
  shift?: boolean
  command?: boolean
  /** The key cap in the help sheet. Null leaves it out, for keys another cap covers. */
  cap: string | null
  run(actions: Actions, held: boolean): void
  /** When the key comes up again. */
  release?(actions: Actions): void
}
export interface Shortcut {
  group: 'Play' | 'Move through the film' | 'Sound and subtitles' | 'Window'
  label: string
  keys: Key[]
  /** Works without a film. */
  always?: boolean
  /** Keeps going while the key is held down. */
  repeats?: boolean
}

const same = (run: Key['run'], ...keys: [key: string, cap: string | null][]): Key[] => keys.map(([key, cap]) => ({ key, cap, run }))

const tap = (actions: Actions) => {
  if (actions.release()) actions.toggle()
}

export const shortcuts: Shortcut[] = [
  { group: 'Play', label: 'Play or pause. Hold for 2×', keys: same((a) => a.press(), [' ', 'Space'], ['k', 'K']).map((key) => ({ ...key, release: tap })) },
  { group: 'Play', label: 'Previous episode', keys: same((a) => a.playPrevious(), ['p', 'P']) },
  { group: 'Play', label: 'Next episode', keys: same((a) => a.playNext(), ['n', 'N']) },
  {
    group: 'Play', label: 'Slower or faster',
    keys: [{ key: '[', cap: '[', run: (a) => a.stepSpeed(-1) }, { key: ']', cap: ']', run: (a) => a.stepSpeed(1) }],
  },
  {
    group: 'Move through the film', label: 'Back or forward 10 seconds', repeats: true,
    keys: [
      { key: 'ArrowLeft', cap: '←', run: (a, held) => a.seekBy(-10, held) },
      { key: 'ArrowRight', cap: '→', run: (a, held) => a.seekBy(10, held) },
    ],
  },
  {
    group: 'Move through the film', label: 'Back or forward 1 minute', repeats: true,
    keys: [
      { key: 'ArrowLeft', shift: true, cap: 'Shift ←', run: (a, held) => a.seekBy(-60, held) },
      { key: 'ArrowRight', shift: true, cap: 'Shift →', run: (a, held) => a.seekBy(60, held) },
    ],
  },
  {
    group: 'Move through the film', label: 'Previous or next chapter',
    keys: [
      { key: 'PageUp', cap: 'Page Up', run: (a) => a.chapter(-1) },
      { key: 'PageDown', cap: 'Page Down', run: (a) => a.chapter(1) },
    ],
  },
  {
    group: 'Move through the film', label: 'Jump to a tenth of the film',
    keys: Array.from({ length: 10 }, (_, n) => ({ key: String(n), cap: n === 0 ? '0 to 9' : null, run: (a: Actions) => a.seekToFraction(n / 10) })),
  },
  {
    group: 'Sound and subtitles', label: 'Volume', repeats: true,
    keys: [{ key: 'ArrowUp', cap: '↑', run: (a) => a.stepVolume(1) }, { key: 'ArrowDown', cap: '↓', run: (a) => a.stepVolume(-1) }],
  },
  { group: 'Sound and subtitles', label: 'Sound off or on', keys: same((a) => a.toggleMute(), ['m', 'M']) },
  { group: 'Sound and subtitles', label: 'Next audio track', keys: same((a) => a.cycleAudio(), ['a', 'A']) },
  { group: 'Sound and subtitles', label: 'Next subtitles', keys: same((a) => a.cycleSubtitle(), ['c', 'C']) },
  {
    group: 'Sound and subtitles', label: 'Subtitles earlier or later', repeats: true,
    keys: [{ key: 'g', cap: 'G', run: (a) => a.stepSubtitleDelay(-1) }, { key: 'h', cap: 'H', run: (a) => a.stepSubtitleDelay(1) }],
  },
  { group: 'Window', label: 'Open a film', always: true, keys: [{ key: 'o', command: true, cap: commandCap('O'), run: (a) => a.pickFilm() }] },
  { group: 'Window', label: 'Paste a link or an invite', always: true, keys: [{ key: 'v', command: true, cap: commandCap('V'), run: (a) => void a.paste() }] },
  { group: 'Window', label: 'Search the library', always: true, keys: [{ key: 'f', command: true, cap: commandCap('F'), run: (a) => a.focusSearch() }] },
  { group: 'Window', label: 'Fullscreen', always: true, keys: same((a) => a.toggleFullscreen(), ['f', 'F']) },
  { group: 'Window', label: 'Small window', keys: same((a) => a.toggleSmall(), ['s', 'S']) },
  { group: 'Window', label: 'Details', keys: same((a) => a.toggleDetails(), ['i', 'I']) },
  { group: 'Window', label: 'Go back one step', always: true, keys: same((a) => a.escape(), ['Escape', 'Esc']) },
  { group: 'Window', label: 'This list', always: true, keys: same((a) => a.toggleMenu('help'), ['?', '?']) },
]

/** The letter on the key, also when the keyboard is set to another alphabet. */
function keyOf(event: KeyboardEvent): string {
  const latin = event.key.length > 1 || /^[\x20-\x7e]$/.test(event.key)
  const letter = latin ? null : /^Key([A-Z])$/.exec(event.code)?.[1]
  return (letter ?? event.key).replace(/^[A-Z]$/, (key) => key.toLowerCase())
}

export function findShortcut(event: KeyboardEvent): { shortcut: Shortcut; key: Key } | null {
  if (isOtherHeld(event)) return null
  const pressed = keyOf(event)
  for (const shortcut of shortcuts) {
    const key = shortcut.keys.find(({ key, shift = false, command = false }) =>
      // Shift only matters for the arrows. "?" already needs it, and Caps Lock should not get in the way.
      key === pressed && command === isCommandHeld(event) && (!key.startsWith('Arrow') || shift === event.shiftKey))
    if (key) return { shortcut, key }
  }
  return null
}

/** True when the focused element needs this key for itself. */
function belongsToElement(event: KeyboardEvent): boolean {
  const { target, key } = event
  if (!(target instanceof HTMLElement) || key === 'Escape') return false
  if (target instanceof HTMLInputElement) {
    if (target.type === 'range') return /^(Arrow|Page|Home|End)/.test(key)
    if (target.type === 'checkbox' || target.type === 'radio') return key === ' ' || (target.type === 'radio' && key.startsWith('Arrow'))
    return !isCommandHeld(event)
  }
  if (target instanceof HTMLTextAreaElement || target instanceof HTMLSelectElement || target.isContentEditable) return !isCommandHeld(event)
  // A button reached with Tab is pressed with Space. One that was clicked is not.
  return key === ' ' && target.matches('button, summary, [role^="menuitem"]') && target.matches(':focus-visible')
}

export function handleKey(event: KeyboardEvent, actions: Actions, filmOpen: boolean): void {
  if (event.defaultPrevented || event.isComposing || belongsToElement(event)) return
  const found = findShortcut(event)
  if (!found || !(filmOpen || found.shortcut.always)) return
  event.preventDefault()
  if (event.repeat && !found.shortcut.repeats) return
  found.key.run(actions, event.repeat)
}

/** Asks for nothing but the key: whatever else is held or focused by now, a press that began has to end. */
export function handleKeyUp(event: KeyboardEvent, actions: Actions): void {
  const up = keyOf(event)
  shortcuts.flatMap(({ keys }) => keys).find(({ key }) => key === up)?.release?.(actions)
}
