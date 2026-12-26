// Picks the subtitle cues to show, and wakes up only when that choice is due to change.
import type { Cue, SubtitleSlot } from './contract'
import { createStore, longestGuess, type Player, type Store } from './store'

export type VisibleCues = Record<SubtitleSlot, Cue[]>

export interface CueIndex { cues: Cue[]; /** The latest end among this cue and all before it. */ latestEnd: number[] }

export function indexCues(cues: Cue[]): CueIndex {
  const sorted = [...cues].sort((a, b) => a.start - b.start)
  let latest = -Infinity
  return { cues: sorted, latestEnd: sorted.map((cue) => (latest = Math.max(latest, cue.end))) }
}

/** The cues showing at `time`, in order of their start, and the next time that changes. */
export function cuesAt({ cues, latestEnd }: CueIndex, time: number): { visible: Cue[]; changesAt: number } {
  let low = 0
  let high = cues.length
  while (low < high) {
    const middle = (low + high) >> 1
    if (cues[middle]!.start <= time) low = middle + 1
    else high = middle
  }
  const visible: Cue[] = []
  let changesAt = cues[low]?.start ?? Infinity
  for (let i = low - 1; i >= 0 && latestEnd[i]! > time; i--) {
    const cue = cues[i]!
    if (cue.end <= time) continue
    visible.unshift(cue)
    changesAt = Math.min(changesAt, cue.end)
  }
  return { visible, changesAt }
}

const sameCue = (a: Cue, b: Cue) =>
  a === b || (a.id === b.id && a.start === b.start && a.end === b.end && JSON.stringify(a.body) === JSON.stringify(b.body))
const sameCues = (a: Cue[], b: Cue[]) => a.length === b.length && a.every((cue, i) => sameCue(cue, b[i]!))

/** Follows the film clock. The store changes only when the set of visible cues does. */
export function watchCues(player: Player): { visible: Store<VisibleCues>; stop(): void } {
  const visible = createStore<VisibleCues>({ main: [], second: [] })
  const slots: SubtitleSlot[] = ['main', 'second']
  const index = { main: indexCues([]), second: indexCues([]) }
  let known = player.get().cues
  let timer: ReturnType<typeof setTimeout> | undefined

  const update = () => {
    clearTimeout(timer)
    const state = player.get()
    for (const slot of slots) if (state.cues[slot] !== known[slot]) index[slot] = indexCues(state.cues[slot])
    known = state.cues

    // The engine has already put the subtitle delay into the cue times.
    const time = player.time()
    let changesAt = Infinity
    for (const slot of slots) {
      const found = cuesAt(index[slot], time)
      changesAt = Math.min(changesAt, found.changesAt)
      if (!sameCues(visible.get()[slot], found.visible)) visible.set({ [slot]: found.visible })
    }
    // Anything further away than the clock can guess is caught by the next position event.
    const surelyKnown = state.position + longestGuess * state.speed
    if (state.state === 'playing' && changesAt <= surelyKnown) {
      timer = setTimeout(update, Math.ceil(((changesAt - time) / state.speed) * 1000) + 1)
    }
  }
  const unsubscribe = player.subscribe(update)
  update()
  return {
    visible,
    stop() {
      clearTimeout(timer)
      unsubscribe()
    },
  }
}

