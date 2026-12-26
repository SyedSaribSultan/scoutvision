// What the page knows about the player, fed by the event stream.
// A component picks the part it shows with a selector and re-renders only when that part changes.
import { useSyncExternalStore } from 'react'
import type { Command, Cue, PlayerEvent, Snapshot, SubtitleSlot } from './contract'

export interface Store<T> {
  get(): T
  set(patch: Partial<T>): void
  subscribe(listener: () => void): () => void
}

export function createStore<T extends object>(initial: T): Store<T> {
  let state = initial
  const listeners = new Set<() => void>()
  return {
    get: () => state,
    set(patch) {
      const changed = (Object.keys(patch) as (keyof T)[]).some((key) => !Object.is(state[key], patch[key]))
      if (!changed) return
      state = { ...state, ...patch }
      for (const listener of [...listeners]) listener()
    },
    subscribe(listener) {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
  }
}

const silent = () => () => {}

/** While `active` is false the component stays as it is, whatever the store does. */
export function useStore<T, S>(store: Store<T>, select: (state: T) => S, active = true): S {
  return useSyncExternalStore(active ? store.subscribe : silent, () => select(store.get()))
}

export interface PlayerState extends Snapshot {
  cues: Record<SubtitleSlot, Cue[]>
  /** When `position` was true, in milliseconds on the page's clock. */
  positionAt: number
}

export const noFilm: PlayerState = {
  film: null, state: 'idle', position: 0, buffered: 0, duration: 0,
  audio: [], subtitles: [], audioId: null, subtitleId: null, secondSubtitleId: null,
  chapters: [], picture: null, sound: null, firstFrame: false,
  volume: 1, muted: false, speed: 1, audioDelay: 0, subtitleDelay: 0, error: null,
  cues: { main: [], second: [] }, positionAt: 0,
}

export const filmOpen = ({ state }: PlayerState) => state !== 'idle' && state !== 'error'

/** Past this long without news, in seconds, the film clock stops guessing. */
export const longestGuess = 1

/** Where the film is right now, between two position events. */
export function filmTime(state: PlayerState, now: number): number {
  if (state.state !== 'playing') return state.position
  const passed = Math.min((now - state.positionAt) / 1000, longestGuess) * state.speed
  return Math.min(state.position + passed, state.duration || Infinity)
}

/** What the player says about itself. A media key is a wish, not a state. */
type StateEvent = Exclude<PlayerEvent, { type: 'mediaKey' }>

function reduce(state: PlayerState, event: StateEvent, now: number): Partial<PlayerState> {
  // Taken before the clock changes pace, so it goes on from where the film really is.
  const pinned = () => ({ position: filmTime(state, now), positionAt: now })
  switch (event.type) {
    case 'opened': {
      const { volume, muted, speed } = state
      return { ...noFilm, volume, muted, speed, film: event.film, state: 'loading', positionAt: now }
    }
    // The film stays known while idle: an engine may pass through idle on its way to the next film.
    case 'state': return { ...pinned(), state: event.state, ...(event.state !== 'error' && { error: null }) }
    case 'position': return { position: event.position, buffered: event.buffered, positionAt: now }
    case 'duration': return { duration: event.duration }
    case 'tracks': {
      const { audio, subtitles, audioId, subtitleId, secondSubtitleId } = event
      return { audio, subtitles, audioId, subtitleId, secondSubtitleId }
    }
    case 'chapters': return { chapters: event.chapters }
    case 'picture': return { picture: event.picture }
    case 'sound': return { sound: event.sound }
    case 'firstFrame': return { firstFrame: true }
    case 'cues': return { cues: { ...state.cues, [event.slot]: event.cues } }
    case 'volume': return { volume: event.volume, muted: event.muted }
    case 'speed': return { ...pinned(), speed: event.speed }
    case 'delays': return { audioDelay: event.audio, subtitleDelay: event.subtitles }
    case 'error': return { error: event.error }
  }
}

export interface Player extends Store<PlayerState> {
  apply(event: StateEvent): void
  load(snapshot: Snapshot): void
  /** Shows what a command will do before the engine confirms it. */
  predict(command: Command): void
  time(): number
}

export function createPlayer(now: () => number = () => performance.now()): Player {
  const store = createStore(noFilm)
  let jump: { from: number; to: number; until: number } | null = null
  let volumeSetAt = -Infinity

  return {
    ...store,
    time: () => filmTime(store.get(), now()),
    load: (snapshot) => store.set({ ...snapshot, positionAt: now() }),
    apply(event) {
      if (event.type === 'opened') jump = null
      if (event.type === 'position' && jump) {
        // A tick from before the jump would throw the time back for a moment.
        const stale = Math.abs(event.position - jump.from) < Math.abs(event.position - jump.to)
        if (stale && now() < jump.until) return
        jump = null
      }
      // The engine echoes every step of a volume drag. Late echoes would fight the hand.
      if (event.type === 'volume' && now() - volumeSetAt < 400) return
      store.set(reduce(store.get(), event, now()))
    },
    predict(command) {
      const state = store.get()
      switch (command.type) {
        case 'seek':
          jump = { from: filmTime(state, now()), to: command.position, until: now() + 1500 }
          return store.set({ position: command.position, positionAt: now() })
        case 'speed': return store.set(reduce(state, command, now()))
        case 'volume': volumeSetAt = now(); return store.set({ volume: command.volume })
        case 'mute': volumeSetAt = now(); return store.set({ muted: command.muted })
        case 'audioTrack': return store.set({ audioId: command.id })
        case 'subtitleTrack':
          return store.set({
            [command.slot === 'main' ? 'subtitleId' : 'secondSubtitleId']: command.id,
            cues: { ...state.cues, [command.slot]: [] },
          })
        case 'audioDelay': return store.set({ audioDelay: command.seconds })
        case 'subtitleDelay': return store.set({ subtitleDelay: command.seconds })
        default: return
      }
    },
  }
}
