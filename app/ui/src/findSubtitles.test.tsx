// Looking for subtitles online, from the row in the menu to the track on the film.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, expect, test, vi } from 'vitest'
import { App } from './App'
import type { Client } from './client'
import { foundName, foundNote, languageList } from './findSubtitles'
import { SessionProvider } from './hooks'
import { finds } from './pretend/finds'
import { createPretendClient } from './pretend/player'
import { readScene } from './pretend/query'
import { createSession, type Session } from './session'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
let session: Session
let root: Root
let client: Client

async function open(query: string) {
  const scene = readScene(query)
  const pretend = createPretendClient(scene)
  client = { ...pretend, findSubtitles: vi.fn(pretend.findSubtitles), takeSubtitle: vi.fn(pretend.takeSubtitle), openSubtitleKey: vi.fn(pretend.openSubtitleKey), openSubtitleSource: vi.fn(pretend.openSubtitleSource) }
  session = createSession({ client, ui: scene.ui, frozen: scene.frozen })
  await session.start()
  root = createRoot(document.body.appendChild(document.createElement('div')))
  await act(async () => root.render(<SessionProvider value={session}><App /></SessionProvider>))
}
const menu = () => document.querySelector('.menu')?.textContent ?? ''
const press = (text: string) => act(async () => {
  const button = [...document.querySelectorAll<HTMLButtonElement>('.menu button')].find((button) => button.textContent?.includes(text))
  if (!button) throw new Error(`No button says "${text}".`)
  button.click()
})

afterEach(async () => {
  await act(async () => root.unmount())
  session.stop()
  document.body.replaceChildren()
})

test('nobody is asked before the row is pressed, and one press puts subtitles on the film', async () => {
  await open('?state=paused&open=subtitles')
  expect(client.findSubtitles).not.toHaveBeenCalled()
  await press('Find subtitles online')
  expect(client.findSubtitles).toHaveBeenCalledTimes(1)
  expect(menu()).toContain('Subtitles provided by OpenSubtitles.com')
  await press('Fits this file exactly')
  expect(client.takeSubtitle).toHaveBeenCalledWith('os1')
  const { subtitles, subtitleId } = session.player.get()
  expect(subtitles.find(({ id }) => id === subtitleId)).toMatchObject({ language: 'eng', isExternal: true })
  // Back in the list of the film's subtitles, where it is ticked.
  expect(session.ui.get()).toMatchObject({ menu: 'subtitles', page: null })
  expect(document.querySelector('.menu [aria-pressed="true"]')?.textContent).toContain('English')
})

test('a switch that is off asks nobody until it is on', async () => {
  await open('?state=paused&open=find&find=off')
  expect(menu()).toContain('Looking online is switched off')
  await press('Switch it on')
  expect(session.ui.get().settings?.onlineSubtitles).toBe(true)
  expect(menu()).toContain('Fits this file exactly')
})

test('trouble is said in plain words, with a way on', async () => {
  await open('?state=paused&open=find&find=no-key')
  expect(menu()).toContain('Films need a key from OpenSubtitles')
  await press('Open the file')
  expect(client.openSubtitleKey).toHaveBeenCalled()
})

test('a failed download keeps the list', async () => {
  await open('?state=paused&open=find')
  vi.mocked(client.takeSubtitle).mockResolvedValueOnce('unusable')
  await press('Same release as your file')
  expect(menu()).toContain('This subtitle file is damaged')
  await press('Back to the list')
  expect(menu()).toContain('Same release as your file')
})

test('a shell that fails counts as no answer', async () => {
  const logged = vi.spyOn(console, 'error').mockImplementation(() => {})
  await open('?state=paused&open=subtitles')
  vi.mocked(client.findSubtitles).mockRejectedValueOnce('broken')
  await press('Find subtitles online')
  expect(menu()).toContain('The subtitle service did not answer')
  await press('Try again')
  expect(menu()).toContain('Fits this file exactly')
  logged.mockRestore()
})

test('names and notes', () => {
  const [exact, same, described, other] = finds.found.found
  expect([exact, same, described, other].map((one) => foundNote(one!))).toEqual(['Fits this file exactly', 'Same release as your file', 'BluRay.2160p.FraMeSToR', 'WEB-DL.1080p'])
  expect(foundName(described!)).toBe('English, sounds described')
  expect([languageList(['eng', 'urd'], 'and'), languageList(['eng'], 'or'), languageList([], 'and')]).toEqual(['English and Urdu', 'English', 'your languages'])
})
