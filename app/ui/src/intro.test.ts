import { expect, test } from 'vitest'
import { introAt } from './intro'

const at = (title: string, time = 40, start = 30, end = 100) =>
  introAt([{ title: 'Recap', start: 0 }, { title, start }, { title: 'Main Episode', start: end }, { title: 'Credits', start: 2000 }], time)

test('an opening is known by the name of its chapter', () => {
  for (const title of ['Intro', 'opening', ' Intro/Opening ', 'Opening Credits', 'Title Sequence', 'Main Titles', 'Theme Song']) expect(at(title), title).toMatchObject({ end: 100 })
  for (const title of ['', 'Chapter 2', 'Introduction', 'The Opening Night', 'Opening the Door', 'Untitled', 'Credits']) expect(at(title), title).toBeNull()
})

test('only while it runs, and new for its first ten seconds', () => {
  expect(at('Intro', 29.9)).toBeNull()
  expect(at('Intro', 30)).toEqual({ end: 100, isNew: true })
  expect(at('Intro', 39.9)).toEqual({ end: 100, isNew: true })
  expect(at('Intro', 40)).toEqual({ end: 100, isNew: false })
  expect(at('Intro', 100)).toBeNull()
})

test('a first scene called "Opening" is no intro, and neither is a last chapter', () => {
  expect(at('Opening', 40, 30, 700)).toBeNull()
  expect(at('Intro', 31, 30, 33)).toBeNull()
  expect(introAt([{ title: 'Intro', start: 0 }], 3)).toBeNull()
  expect(introAt([], 3)).toBeNull()
})
