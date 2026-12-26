import { expect, test } from 'vitest'
import type { Cue } from './contract'
import { leftInWindow, placePictures, textInset, videoBox } from './placement'

const picture = (y: number, height = 0.1): Cue => ({ id: 1, start: 0, end: 1, body: { type: 'picture', src: 'x', x: 0.25, y, width: 0.5, height } })

test('the picture is centred with black bars where it does not fit', () => {
  expect(videoBox({ width: 1000, height: 1000 }, { width: 2000, height: 1000 })).toEqual({ left: 0, top: 250, width: 1000, height: 500 })
  expect(videoBox({ width: 1000, height: 500 }, { width: 1000, height: 1000 })).toEqual({ left: 250, top: 0, width: 500, height: 500 })
  expect(videoBox({ width: 10, height: 20 }, null)).toEqual({ left: 0, top: 0, width: 10, height: 20 })
})

test('text moves up only as far as the controls reach into the picture', () => {
  const box = { left: 0, top: 100, width: 1000, height: 500 }
  expect(textInset(box, 100, 0)).toBe(25)
  expect(textInset(box, 100, 90)).toBe(25)
  expect(textInset(box, 100, 180)).toBe(90)
})

const box = { left: 0, top: 0, width: 1000, height: 1000 }

test('a picture cue keeps its place, and moves up when the controls would cover it', () => {
  expect(placePictures([picture(0.85)], [], box, 1000, null).main[0]).toMatchObject({ left: 250, top: 850, width: 500, height: 100 })
  expect(placePictures([picture(0.85)], [], box, 880, null).main[0]!.top).toBe(780)
  expect(placePictures([picture(0.05)], [], box, 880, null).main[0]!.top).toBe(50)
})

test('the second slot never covers the first', () => {
  expect(placePictures([picture(0.85)], [picture(0.85)], box, 1000, null).second[0]!.top).toBe(740)
  expect(placePictures([], [picture(0.85)], box, 950, 800).second[0]!.top).toBe(690)
  expect(placePictures([picture(0.02)], [picture(0.02)], box, 1000, null).second[0]!.top).toBe(130)
})

test('tips and menus stay inside the window', () => {
  expect([leftInWindow(500, 100, 1000), leftInWindow(5, 100, 1000), leftInWindow(995, 100, 1000)]).toEqual([450, 12, 888])
})
