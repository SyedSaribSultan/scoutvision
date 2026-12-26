// The parts of the comforts that need no page: the look, brief subtitles, evenings, timeline pictures and the sleep timer.
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { briefTrack } from './brief'
import type { AudioTrack, Command, Cue, Film, SubtitleTrack, View } from './contract'
import { evenings } from './history'
import { isRightToLeft, isUrdu, myLook, pictureScale, textSize, textStyle } from './looks'
import { barInset, placePictures, textInset } from './placement'
import { createPreviews } from './previews'
import { createSleep } from './sleep'
import { createPlayer, createStore } from './store'
import { freshUi } from './ui'

beforeEach(() => void vi.useFakeTimers())
afterEach(() => void vi.useRealTimers())

test('the default look is small light gray Courier Sans with a black border and no background', () => {
  const style = textStyle(myLook, 'main', 1000, false)
  expect(style).toMatchObject({ fontSize: 38, color: '#d3d3d3', fontWeight: 400, lineHeight: 1.3 })
  expect(style.fontFamily).toMatch(/^"Courier Sans"/)
  expect(style.WebkitTextStroke).toContain('0.14em')
  expect(style.background).toBeUndefined()
})

test('the second language is smaller, and nothing gets too small to read', () => {
  expect(textSize(myLook, 'second', 1000)).toBeCloseTo(32.3)
  expect(textSize({ ...myLook, second: 'sameBelow' }, 'second', 1000)).toBe(38)
  expect(textSize({ ...myLook, size: 'tiny' }, 'main', 200)).toBe(14)
})

test('the direction of a line goes by most of its letters', () => {
  expect(isRightToLeft('کیا تم واپس آؤ گے؟')).toBe(true)
  expect(isRightToLeft('؟ Will you come back')).toBe(false)
  expect(isRightToLeft('میں نے John سے کہا تھا')).toBe(true)
  expect(isRightToLeft('- ... ?')).toBe(false)
})

test('Urdu gets its own letters, by the track or by the words', () => {
  const cue = (text: string): Cue => ({ id: 1, start: 0, end: 1, body: { type: 'text', align: 2, runs: [{ text, bold: false, italic: false, underline: false, color: null }] } })
  expect([isUrdu('urd', []), isUrdu('ur', []), isUrdu('ara', [cue('ہے')]), isUrdu(null, [cue('ہے')]), isUrdu(null, [cue('هل')])]).toEqual([true, true, false, true, false])
  expect(textStyle(myLook, 'main', 1000, true).lineHeight).toBeGreaterThan(2)
})

test('text goes into the black bar when a line fits there, and stays clear of the controls', () => {
  expect(barInset(20, 30)).toBeNull()
  expect(barInset(50, 30)).toBe(-44)
  expect(barInset(200, 30)).toBe(-66)
  const box = { left: 0, top: 100, width: 1000, height: 500 }
  expect(textInset(box, 100, 0, -66)).toBe(-66)
  expect(textInset(box, 100, 90, -66)).toBe(0)
})

test('pictures from a disc follow size and height, but whole pictures full of signs do not', () => {
  const box = { left: 0, top: 0, width: 1000, height: 1000 }
  const cue = (y: number, height: number): Cue => ({ id: 1, start: 0, end: 1, body: { type: 'picture', src: 'x', x: 0.25, y, width: 0.5, height } })
  const look = { scale: pictureScale({ ...myLook, size: 'huge' }), lift: 50 }
  const [line] = placePictures([cue(0.85, 0.1)], [], box, 1000, null, look).main
  expect(line!.width).toBeCloseTo(921, 0)
  expect(line!.top + line!.height).toBeCloseTo(900)
  expect(line!.left + line!.width / 2).toBeCloseTo(500)
  expect(placePictures([cue(0.05, 0.9)], [], box, 1000, null, look).main[0]).toMatchObject({ width: 500, height: 900 })
})

const track = (id: number, language: string | null, more: Partial<SubtitleTrack> = {}): SubtitleTrack => ({
  id, title: null, language, codec: 'srt', kind: 'text', isDefault: false, isForced: false, isHearingImpaired: false, isExternal: false, ...more,
})
const spoken = { language: 'jpn' } as AudioTrack

test('brief subtitles: the viewer’s language first, then the spoken one, never foreign parts only', () => {
  const tracks = [track(1, 'eng', { isForced: true }), track(2, 'jpn'), track(3, 'eng', { isHearingImpaired: true }), track(4, 'eng', { kind: 'picture' }), track(5, 'en')]
  expect(briefTrack(tracks, ['eng'], spoken)?.id).toBe(5)
  expect(briefTrack(tracks, ['ger'], spoken)?.id).toBe(2)
  expect(briefTrack([track(1, 'ita')], ['eng'], spoken)).toBeNull()
  expect(briefTrack([track(1, null)], ['eng'], spoken)?.id).toBe(1)
  expect(briefTrack([], ['eng'], undefined)).toBeNull()
})

const film = (id: string, title: string, subtitle: string | null = null): Film => ({ id, path: `/${id}.mkv`, title, subtitle })
const view = (film: Film, at: Date, minutes: number, time = 0): View => ({ film, still: null, startedAt: at.toISOString(), seen: minutes * 60, finished: time > 0, time })

test('evenings: names of days, a night that goes past twelve, and episodes in one line', () => {
  const now = new Date(2026, 11, 25, 1, 30)
  const north = (n: number) => film(`n${n}`, 'Northbound', `Season 1, episode ${n}: Name`)
  const shown = evenings([
    view(film('a', 'Salt Country'), new Date(2026, 11, 25, 0, 40), 48),
    view(film('a', 'Salt Country'), new Date(2026, 11, 24, 23, 0), 12),
    view(north(4), new Date(2026, 11, 23, 22, 0), 30, 1), view(north(3), new Date(2026, 11, 23, 21, 0), 30, 1),
    view(film('b', 'Harbour Lights'), new Date(2026, 11, 20, 20, 0), 130, 2),
    view(north(1), new Date(2026, 11, 20, 18, 0), 61),
    view(film('c', 'Old'), new Date(2025, 4, 3, 20, 0), 1),
  ], now)
  expect(shown.map(({ name, films }) => [name, ...films.map(({ film, note }) => `${film.title}: ${note}`)])).toEqual([
    ['Tonight', 'Salt Country: 1 hour, not finished'],
    ['Yesterday', 'Northbound: Season 1, episodes 3 and 4'],
    ['Sunday, 20 December', 'Harbour Lights: To the end, second time', 'Northbound: Season 1, episode 1 · 1 hour 1 minute, not finished'],
    ['Saturday, 3 May 2025', 'Old: 1 minute, not finished'],
  ])
})

test('timeline pictures: one at a time, the latest place wins, and known ones are there at once', async () => {
  const asked: number[] = []
  const answers: ((src: string) => void)[] = []
  const previews = createPreviews({ preview: (seconds) => (asked.push(seconds), new Promise((resolve) => answers.push(resolve))) })
  for (const seconds of [10, 20, 30, 40]) previews.want(seconds, 600)
  expect(asked).toEqual([10])
  expect(previews.shown.get()).toEqual({ src: null, waiting: true })
  answers[0]!('blob:10')
  await vi.advanceTimersByTimeAsync(0)
  expect(asked).toEqual([10, 40])
  answers[1]!('blob:40')
  await vi.advanceTimersByTimeAsync(0)
  expect(previews.shown.get()).toEqual({ src: 'blob:40', waiting: false })
  previews.want(10, 600)
  expect(previews.shown.get().src).toBe('blob:10')
  expect(asked).toHaveLength(2)
  // The last picture stands in for a moment, then the wait is shown.
  previews.want(50, 600)
  expect(previews.shown.get().src).toBe('blob:10')
  await vi.advanceTimersByTimeAsync(250)
  expect(previews.shown.get()).toEqual({ src: null, waiting: true })
  // An answer for the film before is thrown away.
  previews.clear()
  answers[2]!('blob:50')
  await vi.advanceTimersByTimeAsync(0)
  expect(previews.shown.get()).toEqual({ src: null, waiting: false })
})

test('a film that gives no pictures is not asked for ever', async () => {
  const quiet = vi.spyOn(console, 'error').mockImplementation(() => {})
  const preview = vi.fn().mockRejectedValue('no')
  const previews = createPreviews({ preview })
  for (let i = 0; i < 10; i++) {
    previews.want(i * 10, 600)
    await vi.advanceTimersByTimeAsync(0)
  }
  expect(preview).toHaveBeenCalledTimes(3)
  expect(previews.shown.get()).toEqual({ src: null, waiting: false })
  quiet.mockRestore()
})

function sleeper() {
  const sent: Command[] = []
  const player = createPlayer()
  player.set({ state: 'playing', duration: 9000 })
  const ui = createStore({ ...freshUi })
  return { sent, player, ui, sleep: createSleep(player, ui, (command) => void sent.push(command)) }
}

test('the sleep timer fades over the last minute, pauses, and leaves the sound as it was', () => {
  const { sent, ui, sleep } = sleeper()
  sleep.set({ kind: 'time', minutes: 2, at: Date.now() + 120_000 })
  vi.advanceTimersByTime(59_000)
  expect(sent).toEqual([])
  vi.advanceTimersByTime(31_000)
  expect(ui.get().sleepLeft).toBe(30)
  expect(sent.at(-1)).toEqual({ type: 'fade', level: 0.5 })
  vi.advanceTimersByTime(30_000)
  expect(sent.slice(-2)).toEqual([{ type: 'pause' }, { type: 'fade', level: 1 }])
  expect(ui.get()).toMatchObject({ sleep: null, sleepLeft: null })
  vi.advanceTimersByTime(60_000)
  expect(sent.at(-1)).toEqual({ type: 'fade', level: 1 })
})

test('keeping on in the last minute brings the sound back and stops nothing', () => {
  const { sent, sleep } = sleeper()
  sleep.set({ kind: 'time', minutes: 1, at: Date.now() + 60_000 })
  vi.advanceTimersByTime(40_000)
  sleep.set(null)
  expect(sent.at(-1)).toEqual({ type: 'fade', level: 1 })
  vi.advanceTimersByTime(120_000)
  expect(sent.some(({ type }) => type === 'pause')).toBe(false)
})

test('after two episodes, and at the end of the film', () => {
  const { sleep, ui } = sleeper()
  expect(sleep.filmEnded()).toBe(false)
  sleep.set({ kind: 'episodes', left: 2 })
  expect([sleep.filmEnded(), sleep.filmEnded(), sleep.filmEnded()]).toEqual([false, true, false])
  sleep.set({ kind: 'end' })
  expect(sleep.filmEnded()).toBe(true)
  expect(ui.get().sleep).toBeNull()
})
