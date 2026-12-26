import { beforeEach, expect, test, vi } from 'vitest'
import { createPlayer, createStore, filmTime, noFilm, type Player } from './store'

let now = 0
let player: Player
beforeEach(() => {
  now = 0
  player = createPlayer(() => now)
  player.apply({ type: 'opened', film: { id: 'a', path: '/a.mkv', title: 'A', subtitle: null } })
  player.apply({ type: 'duration', duration: 1000 })
})
const position = (position: number) => player.apply({ type: 'position', position, buffered: position + 50 })

test('a store tells its listeners only about real changes', () => {
  const store = createStore({ a: 1, b: 2 })
  const listener = vi.fn()
  const stop = store.subscribe(listener)
  store.set({ a: 1 })
  expect(listener).not.toHaveBeenCalled()
  store.set({ a: 2 })
  expect(listener).toHaveBeenCalledOnce()
  stop()
  store.set({ a: 3 })
  expect(listener).toHaveBeenCalledOnce()
})

test('opening a film forgets the last one but keeps volume and speed', () => {
  player.apply({ type: 'volume', volume: 0.4, muted: true })
  player.apply({ type: 'chapters', chapters: [{ title: 'One', start: 0 }] })
  position(500)
  player.apply({ type: 'opened', film: { id: 'b', path: '/b.mkv', title: 'B', subtitle: null } })
  expect(player.get()).toMatchObject({ film: { id: 'b' }, position: 0, chapters: [], volume: 0.4, muted: true, state: 'loading' })
})

test('the film clock runs between ticks, at the film’s speed, and stops when it hears nothing', () => {
  player.apply({ type: 'state', state: 'playing' })
  position(100)
  now = 500
  expect(player.time()).toBeCloseTo(100.5)
  player.apply({ type: 'speed', speed: 2 })
  now = 700
  expect(player.time()).toBeCloseTo(100.9)
  now = 60_000
  expect(player.time()).toBeCloseTo(102.5)
})

test('the film clock stands still while paused and never passes the end', () => {
  player.apply({ type: 'state', state: 'playing' })
  position(100)
  now = 400
  player.apply({ type: 'state', state: 'paused' })
  now = 5000
  expect(player.time()).toBeCloseTo(100.4)
  expect(filmTime({ ...noFilm, state: 'playing', position: 9.9, duration: 10 }, 900)).toBe(10)
})

test('after a seek, ticks from before it are ignored', () => {
  position(100)
  player.predict({ type: 'seek', position: 700, exact: true })
  expect(player.get().position).toBe(700)
  position(100.25)
  expect(player.get().position).toBe(700)
  position(699)
  expect(player.get().position).toBe(699)
})

test('a seek that never happened is given up after a moment', () => {
  position(100)
  player.predict({ type: 'seek', position: 700, exact: true })
  now = 2000
  position(102)
  expect(player.get().position).toBe(102)
})

test('late echoes do not fight a volume drag', () => {
  player.predict({ type: 'volume', volume: 0.2 })
  player.predict({ type: 'volume', volume: 0.6 })
  player.apply({ type: 'volume', volume: 0.2, muted: false })
  expect(player.get().volume).toBe(0.6)
  now = 1000
  player.apply({ type: 'volume', volume: 0.5, muted: false })
  expect(player.get().volume).toBe(0.5)
})

test('an error is cleared by the next good state', () => {
  player.apply({ type: 'error', error: { kind: 'interrupted', message: 'x' } })
  player.apply({ type: 'state', state: 'error' })
  expect(player.get().error?.kind).toBe('interrupted')
  player.apply({ type: 'state', state: 'loading' })
  expect(player.get().error).toBeNull()
})

test('choosing other subtitles takes the old lines away at once', () => {
  player.apply({ type: 'cues', slot: 'main', cues: [{ id: 1, start: 0, end: 5, body: { type: 'text', runs: [], align: 2 } }] })
  player.predict({ type: 'subtitleTrack', slot: 'main', id: 4 })
  expect(player.get()).toMatchObject({ subtitleId: 4, cues: { main: [] } })
})
