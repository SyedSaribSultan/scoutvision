// The page of a film, and what may go online, on the pretend player.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, expect, test, vi } from 'vitest'
import { aboutHead, missingStory, watchedWords } from './about'
import { App } from './App'
import type { Client } from './client'
import { SessionProvider } from './hooks'
import { pretendPage, stories } from './pretend/details'
import { libraryPath } from './pretend/library'
import { createPretendClient } from './pretend/player'
import { readScene } from './pretend/query'
import { createSession, type Session } from './session'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
let session: Session | undefined
let root: Root
let client: Client

async function open(query: string, more: (pretend: Client) => Partial<Client> = () => ({})) {
  const scene = readScene(query)
  const pretend = createPretendClient(scene)
  client = { ...pretend, ...more(pretend) }
  session = createSession({ client, ui: scene.ui, frozen: scene.frozen })
  await session.start()
  root = createRoot(document.body.appendChild(document.createElement('div')))
  await act(async () => root.render(<SessionProvider value={session!}><App /></SessionProvider>))
}
const text = () => document.body.textContent ?? ''
const button = (name: string) => [...document.querySelectorAll<HTMLElement>('button')].find((button) => button.textContent === name || button.getAttribute('aria-label') === name)
const click = (name: string) => act(async () => button(name)!.click())
const press = (key: string) => act(async () => void document.body.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true })))

afterEach(async () => {
  if (!session) return
  await act(async () => root.unmount())
  session.stop()
  session = undefined
  document.body.replaceChildren()
})

const salt = `${libraryPath}/Salt Country.mkv`

test('the menu of a card leads to the page of its film, and Escape back', async () => {
  await open('?card=Salt Country')
  await click('About this film')
  for (const words of ['A mapmaker crosses', 'Marianne Oakenfield', 'Ines Varga', 'Atmos 7.1', 'English, Italian', 'Once, on']) expect(text()).toContain(words)
  await press('Escape')
  expect(document.querySelector('.about')).toBeNull()
  expect(text()).toContain('Movies & TV')
})

test('a video that may be private is only looked up when the viewer asks', async () => {
  const asked = vi.fn()
  await open('?about=First steps', (pretend) => ({ filmDetails: (path, ask) => (asked(ask), pretend.filmDetails(path, ask)) }))
  expect(asked.mock.calls).toEqual([[false]])
  expect(text()).toContain('nobody was asked')
  await click('Look it up')
  expect(asked).toHaveBeenLastCalledWith(true)
})

test('a wrong film can be put right, or taken away for good', async () => {
  const choose = vi.fn(async () => {})
  await open('?about=Salt Country', () => ({ chooseDetails: choose }))
  await click('Not this film?')
  const input = document.querySelector<HTMLInputElement>('.dialog input')!
  expect(input.value).toBe('Salt Country')
  await act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, 'Harbour')
    input.dispatchEvent(new Event('input', { bubbles: true }))
  })
  await click('Search')
  await act(async () => document.querySelector<HTMLElement>('.which-film')!.click())
  expect(choose).toHaveBeenLastCalledWith(salt, 'wikipedia-1')
  expect(document.querySelector('.dialog')).toBeNull()
  await click('Not this film?')
  await click('None of these')
  expect(choose).toHaveBeenLastCalledWith(salt, null)
})

test('without the internet the page still says what the file says', async () => {
  await open('?about=Night Signal', () => ({ filmDetails: async () => { throw new Error('gone') } }))
  expect(text()).toContain('The story could not be looked up just now.')
  expect(button('Carry on')).toBeDefined()
  expect(text()).toContain('English, Italian')
})

test('a film that is gone says so and cannot be played', async () => {
  await open('?about=Salt Country&story=nothing', () => ({ filmPage: async () => { throw new Error('gone') } }))
  expect(text()).toContain('The file could not be read.')
  expect(button('Play')).toBeUndefined()
})

test('the two switches say what they save, and the words about torrents can be read again', async () => {
  const save = vi.fn()
  await open('', (pretend) => ({ setSettings: (patch) => (save(patch), pretend.setSettings(patch)) }))
  await click('What may go online')
  const [details, subtitles] = document.querySelectorAll<HTMLInputElement>('.online .switch')
  expect([details!.checked, subtitles!.checked]).toEqual([true, true])
  await act(async () => details!.click())
  await act(async () => subtitles!.click())
  expect(save.mock.calls).toEqual([[{ onlineDetails: false }], [{ onlineSubtitles: false }]])
  expect([details!.checked, subtitles!.checked]).toEqual([false, false])
  await click('About torrents')
  expect(text()).toContain('you also send parts to them')
  await press('Escape')
  expect(document.querySelector('.dialog')).toBeNull()
  await press('Escape')
  expect(document.querySelector('.online')).toBeNull()
})

test('a key that does not work is not kept', async () => {
  await open('?online=1')
  const input = document.querySelector<HTMLInputElement>('.online-key input')!
  const type = (value: string) => act(async () => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value)
    input.dispatchEvent(new Event('input', { bubbles: true }))
  })
  await type('wrong')
  await click('Use it')
  expect(text()).toContain('TMDB does not know this key')
  await type('right')
  await click('Use it')
  expect(button('Remove')).toBeDefined()
  expect(input.value).toBe('')
})

test('the words on the page', () => {
  const page = pretendPage(salt)
  const now = new Date(2026, 11, 25, 20, 54).getTime()
  expect(aboutHead(page, null, now)).toEqual({ title: 'Salt Country', line: '2021. 2 h 46 min. Ends at 23:40.' })
  expect(aboutHead(page, stories.found, now).line).toBe('2021. 2 h 46 min. Ends at 23:40. Drama, Adventure.')
  const episode = { ...page, isEpisode: true, subtitle: 'Season 1, episode 4', position: page.duration - 600 }
  expect(aboutHead(episode, stories.episode, now)).toEqual({ title: 'Northbound', line: 'Season 1, episode 4: The Long Night. 10 min left. Ends at 21:04. Drama, Mystery.' })
  expect(watchedWords({ times: 0, last: null })).toBe('Not to the end yet')
  expect(watchedWords({ times: 3, last: '2020-11-03T12:00:00Z' })).toBe('3 times, last on 3 November 2020')
  expect(missingStory(null, false)?.button).toBeNull()
  expect(missingStory(stories.unsure, true)?.text).toBe('It is not certain which series this is.')
})
