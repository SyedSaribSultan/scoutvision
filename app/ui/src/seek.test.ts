import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { createCountdown } from './countdown'
import { createSeeker } from './seek'

beforeEach(() => vi.useFakeTimers())
afterEach(() => vi.useRealTimers())

test('dragging sends quick seeks now and then, and one exact seek at the end', () => {
  const seek = vi.fn()
  const seeker = createSeeker(seek, 120)
  for (let i = 0; i < 40; i++) {
    seeker.move(i)
    vi.advanceTimersByTime(10)
  }
  const quick = seek.mock.calls.length
  expect(quick).toBeGreaterThanOrEqual(3)
  expect(quick).toBeLessThanOrEqual(5)
  expect(seek.mock.calls.every(([, exact]) => exact === false)).toBe(true)
  seeker.move(50)
  seeker.finish(51)
  vi.advanceTimersByTime(1000)
  expect(seek).toHaveBeenCalledTimes(quick + 1)
  expect(seek).toHaveBeenLastCalledWith(51, true)
})

test('the last place of a pause in the drag is not lost', () => {
  const seek = vi.fn()
  const seeker = createSeeker(seek, 120)
  seeker.move(1)
  seeker.move(2)
  seeker.move(3)
  vi.advanceTimersByTime(120)
  expect(seek.mock.calls).toEqual([[1, false], [3, false]])
})

test('a key held down arrives exactly once it rests', () => {
  const seek = vi.fn()
  const seeker = createSeeker(seek, 120, 200)
  seeker.glide(10)
  vi.advanceTimersByTime(30)
  seeker.glide(20)
  vi.advanceTimersByTime(1000)
  expect(seek).toHaveBeenLastCalledWith(20, true)
  expect(seek.mock.calls.filter(([, exact]) => exact)).toHaveLength(1)
})

test('the countdown shows every second, then acts once', () => {
  const show = vi.fn()
  const act = vi.fn()
  createCountdown(show, act).start(3)
  vi.advanceTimersByTime(2999)
  expect(act).not.toHaveBeenCalled()
  vi.advanceTimersByTime(5000)
  expect(show.mock.calls.flat()).toEqual([3, 2, 1, null])
  expect(act).toHaveBeenCalledOnce()
})

test('a cancelled countdown never acts', () => {
  const act = vi.fn()
  const countdown = createCountdown(() => {}, act)
  countdown.start(3)
  vi.advanceTimersByTime(1500)
  countdown.cancel()
  vi.advanceTimersByTime(9000)
  expect(act).not.toHaveBeenCalled()
})
