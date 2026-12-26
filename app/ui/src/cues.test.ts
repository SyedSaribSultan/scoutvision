import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import type { Cue } from './contract'
import { cuesAt, indexCues, watchCues } from './cues'
import { createPlayer } from './store'

const cue = (id: number, start: number, end: number, words = `${id}`): Cue => ({
  id, start, end, body: { type: 'text', runs: [{ text: words, bold: false, italic: false, underline: false, color: null }], align: 2 },
})
const ids = (cues: Cue[]) => cues.map(({ id }) => id)

test('finds the cues at a time, and when that changes', () => {
  // One long sign over several short lines, given out of order.
  const index = indexCues([cue(3, 20, 22), cue(1, 0, 60), cue(2, 10, 12)])
  expect(cuesAt(index, 5)).toMatchObject({ changesAt: 10 })
  expect(ids(cuesAt(index, 11).visible)).toEqual([1, 2])
  expect(cuesAt(index, 11).changesAt).toBe(12)
  expect(ids(cuesAt(index, 12).visible)).toEqual([1])
  expect(ids(cuesAt(index, 21).visible)).toEqual([1, 3])
  expect(cuesAt(index, 60)).toEqual({ visible: [], changesAt: Infinity })
  expect(cuesAt(indexCues([]), 5)).toEqual({ visible: [], changesAt: Infinity })
})

test('agrees with a plain search on many random cues', () => {
  let seed = 7
  const random = () => (seed = (seed * 16807) % 2147483647) / 2147483647
  const cues = Array.from({ length: 400 }, (_, i) => {
    const start = random() * 1000
    return cue(i, start, start + random() * 30)
  })
  const index = indexCues(cues)
  for (let time = 0; time < 1040; time += 3.7) {
    const expected = cues.filter(({ start, end }) => start <= time && end > time)
    expect(new Set(ids(cuesAt(index, time).visible))).toEqual(new Set(ids(expected)))
  }
})

beforeEach(() => vi.useFakeTimers())
afterEach(() => vi.useRealTimers())

test('changes only when the visible cues do, on time, between position ticks', () => {
  const player = createPlayer()
  const { visible, stop } = watchCues(player)
  const seen: number[][] = []
  visible.subscribe(() => seen.push(ids(visible.get().main)))
  player.apply({ type: 'duration', duration: 100 })
  player.apply({ type: 'cues', slot: 'main', cues: [cue(1, 10.4, 10.7)] })
  player.apply({ type: 'state', state: 'playing' })
  player.apply({ type: 'position', position: 10, buffered: 20 })
  vi.advanceTimersByTime(390)
  expect(seen).toEqual([])
  vi.advanceTimersByTime(15)
  expect(seen).toEqual([[1]])
  player.apply({ type: 'position', position: 10.41, buffered: 20 })
  expect(seen).toHaveLength(1)
  vi.advanceTimersByTime(300)
  expect(seen).toEqual([[1], []])
  stop()
  expect(vi.getTimerCount()).toBe(0)
})

test('the same list sent again changes nothing, another language does', () => {
  const player = createPlayer()
  const { visible } = watchCues(player)
  player.apply({ type: 'position', position: 5, buffered: 20 })
  player.apply({ type: 'cues', slot: 'main', cues: [cue(1, 0, 10, 'Hello')] })
  const listener = vi.fn()
  visible.subscribe(listener)
  player.apply({ type: 'cues', slot: 'main', cues: [cue(1, 0, 10, 'Hello')] })
  expect(listener).not.toHaveBeenCalled()
  player.apply({ type: 'cues', slot: 'main', cues: [cue(1, 0, 10, 'Ciao')] })
  expect(listener).toHaveBeenCalledOnce()
})
