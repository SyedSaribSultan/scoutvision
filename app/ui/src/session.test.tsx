// The whole page on the pretend player: what people do, and what then reaches the shell.
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { App } from './App'
import type { Client, FileDrag } from './client'
import type { Command, PlayerEvent, Share } from './contract'
import { SessionProvider } from './hooks'
import { films } from './pretend/films'
import { createPretendClient } from './pretend/player'
import { readScene } from './pretend/query'
import { shares } from './pretend/sharing'
import { createSession, type Session } from './session'
import { shortcuts } from './shortcuts'

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
let session: Session
let root: Root
let client: Client
let sent: Command[]
let drag: (event: FileDrag) => void
let tell: (event: PlayerEvent) => void
let tellShare: (share: Share) => void

async function open(query: string) {
  const scene = readScene(query)
  const pretend = createPretendClient(scene)
  sent = []
  client = {
    ...pretend,
    send: (command) => (sent.push(command), pretend.send(command)),
    openFilm: vi.fn(pretend.openFilm),
    setFullscreen: vi.fn(pretend.setFullscreen),
    onEvent: (listener) => ((tell = listener), pretend.onEvent(listener)),
    onFileDrag: async (listener) => ((drag = listener), () => {}),
    onShare: (listener) => ((tellShare = listener), pretend.onShare(listener)),
  }
  session = createSession({ client, ui: scene.ui, frozen: scene.frozen })
  await session.start()
  root = createRoot(document.body.appendChild(document.createElement('div')))
  await act(async () => root.render(<SessionProvider value={session}><App /></SessionProvider>))
}
const wait = (time: number) => act(async () => void (await vi.advanceTimersByTimeAsync(time)))
const strike = (type: 'keydown' | 'keyup', key: string, more: KeyboardEventInit = {}, target: Element = document.body) =>
  act(async () => void target.dispatchEvent(new KeyboardEvent(type, { key, bubbles: true, cancelable: true, ...more })))
/** Down and up again. A key that repeats stays down. */
const press = async (key: string, more: KeyboardEventInit = {}, target?: Element) => {
  await strike('keydown', key, more, target)
  if (!more.repeat) await strike('keyup', key, more, target)
}
const find = (selector: string) => document.querySelector<HTMLElement>(selector)
const shownText = () => document.body.textContent ?? ''
const lastSeek = () => sent.findLast((command) => command.type === 'seek')

beforeEach(() => void vi.useFakeTimers())
afterEach(async () => {
  await act(async () => root.unmount())
  session.stop()
  document.body.replaceChildren()
  vi.useRealTimers()
})

test('every state in the address opens without an error', async () => {
  const failed = vi.spyOn(console, 'error')
  for (const query of ['', '?state=idle-empty', '?state=loading', '?state=waiting', '?state=seeking', '?state=paused&open=audio,details', '?state=paused&open=second&subs=text',
    '?state=ended', '?state=ended-last', '?state=error&error=notFound', '?drop=film', '?state=playing&subs=corners', '?open=help']) {
    await open(`${query}${query ? '&' : '?'}freeze=1`)
    expect(find('.app'), query).not.toBeNull()
    await act(async () => root.unmount())
    session.stop()
    document.body.replaceChildren()
  }
  expect(failed).not.toHaveBeenCalled()
  failed.mockRestore()
  await open('')
})

test('a mistyped state is refused, so it cannot pass for a checked one', () => {
  expect(() => readScene('?state=payling')).toThrow('not known')
})

test('controls hide after 2.5 seconds without a mouse move, and a move brings them back', async () => {
  await open('?state=playing')
  await wait(2400)
  expect(session.ui.get().controls).toBe(true)
  await wait(200)
  expect(find('.app')!.dataset.controls).toBe('hidden')
  expect(find('.bar')!.hasAttribute('inert')).toBe(true)
  await act(async () => void window.dispatchEvent(new MouseEvent('mousemove', { screenX: 5, screenY: 5 })))
  expect(session.ui.get().controls).toBe(true)
  // A "move" to the same place is the page changing under a resting mouse.
  await wait(2400)
  await act(async () => void window.dispatchEvent(new MouseEvent('mousemove', { screenX: 5, screenY: 5 })))
  await wait(200)
  expect(session.ui.get().controls).toBe(false)
})

test('controls stay while paused, while a menu is open and while the pointer is on them', async () => {
  await open('?state=playing')
  session.controls.hold('pointer', true)
  await wait(5000)
  expect(session.ui.get().controls).toBe(true)
  session.controls.hold('pointer', false)
  await act(async () => session.actions.toggleMenu('audio'))
  await wait(5000)
  expect(session.ui.get().controls).toBe(true)
  await press('Escape')
  await press(' ')
  await wait(5000)
  expect(session.player.get().state).toBe('paused')
  expect(session.ui.get().controls).toBe(true)
})

test('while the controls are hidden, playing on changes nothing in the page', async () => {
  await open('?state=playing&subs=off')
  await wait(3000)
  expect(session.ui.get().controls).toBe(false)
  const changes = vi.fn()
  const observer = new MutationObserver(changes)
  observer.observe(document.body, { attributes: true, childList: true, characterData: true, subtree: true })
  const from = session.player.get().position
  await wait(20_000)
  expect(session.player.get().position).toBeGreaterThan(from + 15)
  expect(changes).not.toHaveBeenCalled()
  observer.disconnect()
})

test('keys do what the help sheet says', async () => {
  await open('?state=paused&at=1000')
  await press('ArrowRight')
  expect(lastSeek()).toEqual({ type: 'seek', position: 1010, exact: true })
  await press('ArrowLeft', { shiftKey: true })
  expect(lastSeek()).toEqual({ type: 'seek', position: 950, exact: true })
  await press('5')
  expect(lastSeek()).toMatchObject({ position: films.salt.duration / 2 })
  await press('ArrowUp')
  expect(sent.at(-1)).toEqual({ type: 'volume', volume: 0.85 })
  await press('m')
  expect(sent.at(-1)).toEqual({ type: 'mute', muted: true })
  await press('M')
  expect(sent.at(-1)).toEqual({ type: 'mute', muted: false })
  await press(']')
  expect(sent.at(-1)).toEqual({ type: 'speed', speed: 1.25 })
  await press('[')
  expect(sent.at(-1)).toEqual({ type: 'speed', speed: 1 })
  await press('h')
  expect(sent.at(-1)).toEqual({ type: 'subtitleDelay', seconds: 0.1 })
  await press('g')
  await press('g')
  expect(sent.at(-1)).toEqual({ type: 'subtitleDelay', seconds: -0.1 })
  await press('c')
  expect(sent.at(-1)).toEqual({ type: 'subtitleTrack', slot: 'main', id: films.salt.subtitles[0]!.id })
  expect(session.ui.get().notice).toBe('Subtitles: English')
  await press('a')
  expect(sent.at(-1)).toEqual({ type: 'audioTrack', id: films.salt.audio[1]!.id })
  await press('f')
  expect(client.setFullscreen).toHaveBeenCalledWith(true)
  await press('i')
  expect(find('.details')).not.toBeNull()
  await press('?', { shiftKey: true })
  for (const { label } of shortcuts) expect(find('.help')!.textContent).toContain(label)
  // Another alphabet on the same keyboard.
  await press('Escape')
  await press('ن', { code: 'KeyK' })
  expect(sent.at(-1)).toEqual({ type: 'toggle' })
})

test('no two shortcuts share a key', () => {
  const keys = shortcuts.flatMap(({ keys }) => keys.map(({ key, shift, command }) => `${shift ?? ''}${command ?? ''}${key}`))
  expect(new Set(keys).size).toBe(keys.length)
})

test('keys are left alone while typing, with other modifiers, and without a film', async () => {
  await open('?state=paused')
  const field = document.body.appendChild(document.createElement('input'))
  await press('k', {}, field)
  await press('k', { metaKey: true })
  await press('k', { ctrlKey: true })
  await press('ArrowLeft', {}, find('.volume')!)
  expect(sent).toEqual([])
  await act(async () => session.actions.close())
  sent.length = 0
  await press('k')
  expect(sent).toEqual([])
})

test('Escape undoes one thing at a time', async () => {
  await open('?state=paused&open=audio,details&fullscreen=1')
  const { ui } = session
  await press('Escape')
  expect(ui.get()).toMatchObject({ menu: null, details: true, fullscreen: true })
  await press('Escape')
  expect(ui.get()).toMatchObject({ details: false, fullscreen: true })
  await press('Escape')
  expect(ui.get().fullscreen).toBe(false)
  await press('Escape')
  expect(sent.at(-1)).toEqual({ type: 'stop' })
  expect(session.player.get().state).toBe('idle')
})

test('Escape leads from the second language back to the first list, and then out', async () => {
  await open('?state=paused&open=second')
  await press('Escape')
  expect(session.ui.get()).toMatchObject({ menu: 'subtitles', page: null })
  await press('Escape')
  expect(session.ui.get().menu).toBeNull()
})

test('Escape on the first page: the search, then the folder; and out of the history', async () => {
  await open('')
  const { ui, actions } = session
  const season = ui.get().library!.folder!.folders.flatMap((show) => show.folders.map((inside) => ({ show, inside })))[0]!
  await act(async () => (actions.openFolder(season.inside.path), actions.search('salt')))
  await press('Escape')
  expect(ui.get()).toMatchObject({ search: '', folder: season.inside.path })
  await press('Escape')
  expect(ui.get().folder).toBe(season.show.path)
  await press('Escape')
  expect(ui.get()).toMatchObject({ folder: null })
  await act(async () => actions.showHistory(true))
  await press('Escape')
  expect(ui.get().showsHistory).toBe(false)
})

test('the media keys open the films around this one', async () => {
  for (const key of ['next', 'previous'] as const) {
    await open('?state=paused&film=north')
    await wait(0)
    const goal = session.ui.get()[key]
    expect(goal, key).not.toBeNull()
    await act(async () => tell({ type: 'mediaKey', key }))
    expect(client.openFilm, key).toHaveBeenCalledWith(goal!.path)
    if (key === 'next') {
      await act(async () => root.unmount())
      session.stop()
    }
  }
})

test('a tooltip is there at once, and gone after a press until the pointer comes back', async () => {
  await open('?state=paused')
  const button = find('[aria-label="Audio"]')!
  const over = (target: Element) => act(async () => void target.dispatchEvent(new PointerEvent('pointerover', { bubbles: true, pointerType: 'mouse' })))
  await over(button)
  expect(find('.tooltip')?.textContent).toBe('Audio')
  await act(async () => void button.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })))
  await over(button.firstElementChild!)
  expect(find('.tooltip')).toBeNull()
  await over(document.body)
  await over(button)
  expect(find('.tooltip')).not.toBeNull()
  await over(document.body)
  expect(find('.tooltip')).toBeNull()
})

test('a held arrow glides with quick seeks and lands with an exact one', async () => {
  await open('?state=paused&at=1000')
  await press('ArrowRight')
  for (let i = 0; i < 10; i++) {
    await press('ArrowRight', { repeat: true })
    await wait(30)
  }
  await wait(500)
  const seeks = sent.filter((command) => command.type === 'seek')
  expect(seeks.length).toBeLessThan(8)
  expect(seeks.at(-1)).toEqual({ type: 'seek', position: 1110, exact: true })
})

test('chapters: forward, back to the start of this one, then the one before', async () => {
  await open('?state=paused&at=0')
  const [first, second, third] = films.salt.chapters
  await press('PageDown')
  expect(lastSeek()).toMatchObject({ position: second!.start })
  await press('PageDown')
  expect(lastSeek()).toMatchObject({ position: third!.start })
  await press('ArrowRight')
  await press('PageUp')
  expect(lastSeek()).toMatchObject({ position: third!.start })
  await press('PageUp')
  await press('PageUp')
  expect(lastSeek()).toMatchObject({ position: first!.start })
})

test('Skip intro leads to the end of the opening, and back', async () => {
  await open('?state=paused&film=north-named&at=65')
  await act(async () => find('.skip-intro')!.click())
  expect(lastSeek()).toEqual({ type: 'seek', position: 141, exact: true })
  expect(find('.skip-intro')).toBeNull()
  await act(async () => find('.jump-back')!.click())
  expect(lastSeek()).toEqual({ type: 'seek', position: 65, exact: true })
})

test('volume: dragged to nothing, the sound button brings back what was heard before', async () => {
  await open('?state=paused&volume=0.6')
  for (const volume of [0.4, 0.2, 0.05, 0.01, 0]) session.actions.setVolume(volume)
  session.actions.toggleMute()
  expect(sent.at(-1)).toEqual({ type: 'volume', volume: 0.2 })
  session.actions.toggleMute()
  session.actions.setVolume(0.5)
  expect(session.player.get()).toMatchObject({ muted: false, volume: 0.5 })
})

test('Escape during a drag goes back to where it began', async () => {
  await open('?state=paused&at=1000')
  session.actions.scrubTo(3000)
  session.actions.scrubTo(4000)
  await press('Escape')
  expect(lastSeek()).toEqual({ type: 'seek', position: 1000, exact: true })
  expect(session.ui.get().scrub).toBeNull()
})

test('a menu closes on a press outside, not inside', async () => {
  await open('?state=paused')
  await act(async () => find('[data-menu-button="subtitles"]')!.click())
  await act(async () => void find('.menu')!.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })))
  expect(find('.menu')).not.toBeNull()
  await act(async () => void find('.app')!.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })))
  expect(find('.menu')).toBeNull()
})

test('a second language is offered once there is a first, and never the same one', async () => {
  await open('?state=paused')
  await act(async () => session.actions.toggleMenu('subtitles'))
  const row = () => [...document.querySelectorAll<HTMLButtonElement>('.menu-row')].find(({ textContent }) => textContent?.startsWith('Second language'))!
  expect(row().disabled).toBe(true)
  const [first, , , italian] = films.salt.subtitles
  await act(async () => session.actions.setSubtitle(first!.id))
  await act(async () => row().click())
  expect(document.querySelectorAll('.menu-list .menu-row')).toHaveLength(films.salt.subtitles.length)
  await act(async () => session.actions.setSubtitle(italian!.id, 'second'))
  await act(async () => session.actions.setSubtitle(italian!.id))
  expect(session.player.get()).toMatchObject({ subtitleId: italian!.id, secondSubtitleId: null })
})

test('the next episode starts by itself after ten seconds', async () => {
  await open(`?state=playing&film=north&at=${films.north.duration - 1}`)
  await wait(1500)
  expect(session.player.get().state).toBe('ended')
  expect(shownText()).toContain('Next episode in 10 seconds')
  await wait(9000)
  expect(shownText()).toContain('Next episode in 1 second')
  expect(client.openFilm).not.toHaveBeenCalled()
  await wait(1100)
  expect(client.openFilm).toHaveBeenCalledWith(films['north-5'].film.path)
  await wait(1500)
  expect(session.player.get()).toMatchObject({ state: 'playing', film: films['north-5'].film })
})

test('the buttons before and after play, and their keys', async () => {
  await open('?state=playing&film=north')
  await wait(100)
  const button = (label: string) => document.querySelector<HTMLButtonElement>(`.bar [aria-label="${label}"]`)
  await act(async () => button('Previous episode')!.click())
  expect(client.openFilm).toHaveBeenLastCalledWith(films['north-3'].film.path)
  await wait(1500)
  expect(button('Previous episode')!.disabled).toBe(true)
  await press('p')
  expect(shownText()).toContain('There is nothing before this in the folder')
  await press('n')
  await wait(1500)
  await press('n')
  await wait(1500)
  expect(session.player.get().film).toEqual(films['north-5'].film)
  expect(button('Next episode')!.disabled).toBe(true)
})

test('a film alone in its folder has neither button', async () => {
  await open('?state=playing&film=salt')
  await wait(100)
  expect(document.querySelector('.bar [aria-label^="Previous"], .bar [aria-label^="Next"]')).toBeNull()
})

test('a film that only lies beside this one has a button, but does not play by itself', async () => {
  await open(`?state=playing&film=salt&at=${films.salt.duration - 1}`)
  client.neighbours = async () => ({ previous: null, next: { ...films.harbour.film, isSeries: false } })
  await wait(1500)
  expect(session.player.get().state).toBe('ended')
  expect(document.querySelector('.bar [aria-label="Next video"]')).not.toBeNull()
  expect(shownText()).toContain('The end')
  await wait(15_000)
  expect(client.openFilm).not.toHaveBeenCalled()
})

test('"Not now" stops the countdown and says "The end"', async () => {
  await open(`?state=playing&film=north&at=${films.north.duration - 1}`)
  await wait(3000)
  await act(async () => session.actions.cancelNext())
  await wait(20_000)
  expect(client.openFilm).not.toHaveBeenCalled()
  expect(shownText()).toContain('The end')
})

test('with "play next" off, the next episode is offered without a countdown', async () => {
  await open(`?state=playing&film=north&at=${films.north.duration - 1}`)
  await act(async () => session.actions.changeSettings({ playNext: false }))
  await wait(15_000)
  expect(session.ui.get().countdown).toBeNull()
  expect(shownText()).toContain('Play now')
  expect(client.openFilm).not.toHaveBeenCalled()
})

test('dropped films open, dropped subtitles are added, the rest is refused', async () => {
  await open('')
  await act(async () => drag({ type: 'enter', paths: ['/x/a.srt'] }))
  expect(shownText()).toContain('Open a film first')
  await act(async () => drag({ type: 'drop', paths: ['/x/a.srt'] }))
  expect(sent).toEqual([])
  await act(async () => drag({ type: 'drop', paths: ['/x/a.srt', films.harbour.film.path] }))
  expect(client.openFilm).toHaveBeenCalledWith(films.harbour.film.path)
  expect(sent).toEqual([{ type: 'addSubtitle', path: '/x/a.srt' }])
  await act(async () => drag({ type: 'drop', paths: ['/x/a.pdf'] }))
  expect(session.ui.get()).toMatchObject({ drop: null, notice: 'This is not a film or a subtitle file' })
})

test('a film that does not open says why and can be tried again', async () => {
  await open('')
  vi.mocked(client.openFilm).mockRejectedValueOnce('The file is damaged.')
  await act(async () => session.actions.open('/x/broken.mkv'))
  expect(shownText()).toContain('This film did not open')
  expect(shownText()).toContain('broken.mkv')
  await act(async () => session.actions.retry())
  expect(client.openFilm).toHaveBeenCalledTimes(2)
})

test('a recent film that is gone can be taken off the list', async () => {
  await open('?state=error&error=notFound')
  expect(shownText()).toContain('Salt Country is not where it was')
  await act(async () => [...document.querySelectorAll('button')].find(({ textContent }) => textContent === 'Remove from list')!.click())
  expect(shownText()).toContain('Carry on watching')
  expect(session.ui.get().recent!.map(({ title }) => title)).not.toContain('Salt Country')
})

test('the library: into a folder, back up, and playing from it', async () => {
  await open('')
  const card = (title: string) => [...document.querySelectorAll<HTMLElement>('.card-open')].find((one) => one.querySelector('.card-title')?.textContent === title)
  const heading = () => [...document.querySelectorAll('.shelf-title')].map((one) => one.textContent)
  const click = (element: Element | null | undefined) => act(async () => (element as HTMLElement).click())
  expect(heading()).toEqual(['Carry on watching', 'Movies & TV'])

  await click([...document.querySelectorAll('.card-folder .card-open')].at(-1))
  expect(heading()).toEqual(['Northbound'])
  await click(card('Season 1'))
  expect(heading()).toEqual(['Season 1'])
  await press('Escape')
  expect(heading()).toEqual(['Northbound'])
  await press('Escape')
  expect(heading()).toEqual(['Carry on watching', 'Movies & TV'])

  await click([...document.querySelectorAll('.card-folder .card-open')].at(-1))
  await click(card('Season 1'))
  await click(find('.shelf .button-main'))
  expect(client.openFilm).toHaveBeenCalledWith('/Users/you/Downloads/Movies & TV/Northbound/Season 1/4. The Long Night.mkv')
  await wait(1000)
  // Closing the film comes back to the folder it was opened from.
  await act(async () => session.actions.close())
  expect(heading()).toEqual(['Season 1'])
})

test('the library: search, order and a file still on its way', async () => {
  await open('')
  await press('f', { metaKey: true })
  expect(document.activeElement).toBe(find('.search-input'))
  await act(async () => session.actions.search('north'))
  expect(shownText()).toContain('Results')
  await press('Enter', {}, find('.search-input')!)
  expect(find('.shelf-title')?.textContent).toBe('Northbound')
  expect(session.ui.get().search).toBe('')

  await act(async () => session.actions.openFolder(null))
  const films = () => [...document.querySelectorAll('.shelf:last-child .card:not(.card-folder) .card-title')].map((one) => one.textContent)
  expect(films()[0]).toBe('Night Signal')
  await act(async () => find('[data-menu-button="order"]')!.click())
  await act(async () => [...document.querySelectorAll<HTMLElement>('.menu-row')].find((row) => row.textContent?.includes('Newest'))!.click())
  expect(session.ui.get().settings?.libraryOrder).toBe('newest')
  expect(find('.menu')).toBeNull()
  expect(document.querySelectorAll('.card-open:disabled')).toHaveLength(1)
})

test('a click on the film plays or pauses, but not one that closes a menu, moves the window or lands on a bar', async () => {
  await open('?state=playing')
  const point = (type: string, target: Element, clientX = 100) =>
    act(async () => void target.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, clientX, clientY: 100 })))
  const click = async (target: Element) => { await point('pointerdown', target); await point('pointerup', target) }
  const toggles = () => sent.filter(({ type }) => type === 'toggle').length
  const film = find('.app')!
  await click(film)
  expect(toggles()).toBe(1)
  await click(find('.title-bar')!)
  await click(find('.bar')!)
  await point('pointerdown', film)
  await point('pointermove', film, 140)
  await point('pointerup', film, 140)
  expect(toggles()).toBe(1)
  await act(async () => session.actions.toggleMenu('audio'))
  expect(find('.menu')).not.toBeNull()
  await click(film)
  expect(find('.menu')).toBeNull()
  expect(toggles()).toBe(1)
  await click(film)
  expect(toggles()).toBe(2)
})

test('held down, the film runs at 2x, and then as before', async () => {
  await open('?state=playing&speed=1.25')
  const film = find('.app')!
  const point = (type: string, clientX = 100, target: EventTarget = film) =>
    act(async () => void target.dispatchEvent(new PointerEvent(type, { bubbles: true, button: 0, clientX, clientY: 100 })))
  const fast = [{ type: 'speed', speed: 2 }], slow = [{ type: 'speed', speed: 1.25 }]
  const begins = [() => strike('keydown', ' '), () => point('pointerdown')]
  const ends = [() => strike('keyup', ' '), () => point('pointerup')]
  for (const way of [0, 1]) {
    sent.length = 0
    await begins[way]!()
    await wait(300)
    expect(sent).toEqual([])
    await wait(200)
    expect(sent).toEqual(fast)
    expect(find('.notice')?.textContent).toBe('2× speed')
    await ends[way]!()
    expect(sent).toEqual([...fast, ...slow])
    expect(find('.notice')).toBeNull()
  }
  // A shaky hand does not move the window once it runs. Letting go outside the window counts too.
  sent.length = 0
  await point('pointerdown')
  await wait(500)
  await point('pointermove', 160)
  await point('pointerup', 160, window)
  expect(sent).toEqual([...fast, ...slow])
  // A drag that begins at once moves the window, however long it takes.
  sent.length = 0
  await point('pointerdown')
  await point('pointermove', 160)
  await wait(500)
  await point('pointerup', 160)
  expect(sent).toEqual([])
  await strike('keydown', ' ')
  await wait(500)
  await act(async () => void window.dispatchEvent(new Event('blur')))
  expect(sent).toEqual([...fast, ...slow])
})

test('held down on a paused film, it runs for that long and pauses again', async () => {
  await open('?state=paused')
  await strike('keydown', ' ')
  await wait(500)
  expect(session.player.get()).toMatchObject({ state: 'playing', speed: 2 })
  await strike('keyup', ' ')
  expect(session.player.get()).toMatchObject({ state: 'paused', speed: 1 })
  expect(sent.some(({ type }) => type === 'toggle')).toBe(false)
})

const rowOf = (text: string) => [...document.querySelectorAll<HTMLElement>('.menu .menu-row, .menu .menu-option, .menu .button')].find((row) => row.textContent?.startsWith(text))!
const clickOn = (element: Element | null | undefined) => act(async () => (element as HTMLElement).click())

test('the look: through its pages, on the film at once, saved, and back to my look', async () => {
  await open('?state=paused&film=harbour&subs=off&open=subtitles')
  await clickOn(rowOf('Look'))
  // Nobody speaks, so there is a line to try it on.
  const line = () => find('.subtitles p')!
  expect(line().textContent).toContain('We walked')
  expect(line().style.fontFamily).toContain('Courier Sans')
  await clickOn(find('[aria-label="Larger"]'))
  await clickOn(find('[aria-label="Yellow"]'))
  await clickOn(rowOf('Thick'))
  expect((await client.getSettings()).subtitleLook).toMatchObject({ size: 'medium', color: '#ffe27a', border: 'thick', font: 'Courier Sans' })
  await clickOn(rowOf('Font'))
  await clickOn(rowOf('Atkinson'))
  expect(line().style.fontFamily).toContain('Atkinson')
  await press('Escape')
  await clickOn(rowOf('Place and more'))
  await clickOn(rowOf('Back to my look'))
  expect((await client.getSettings()).subtitleLook).toMatchObject({ size: 'small', color: '#d3d3d3', border: 'black', font: 'Courier Sans' })
  for (const page of ['look', null]) {
    await press('Escape')
    expect(session.ui.get().page).toBe(page)
  }
  expect(find('.subtitles p')).toBeNull()
})

test('a big jump can be taken back, a small one is not offered, and the offer ends', async () => {
  await open('?state=paused&at=1000')
  await press('ArrowRight')
  expect(find('.jump-back')).toBeNull()
  await press('5')
  expect(find('.jump-back')!.textContent).toBe('Back to 16:50')
  await press('7')
  expect(find('.jump-back')!.textContent).toBe('Back to 16:50')
  await clickOn(find('.jump-back'))
  expect(lastSeek()).toEqual({ type: 'seek', position: 1010, exact: true })
  expect(find('.jump-back')).toBeNull()
  await press('5')
  await wait(16_000)
  expect(find('.jump-back')).toBeNull()
})

test('what did they say: subtitles come for a moment, go again, and can stay', async () => {
  await open('?state=playing&film=north&at=100')
  await press('ArrowLeft')
  const [english] = films.north.subtitles
  expect(sent.find(({ type }) => type === 'subtitleTrack')).toEqual({ type: 'subtitleTrack', slot: 'main', id: english!.id, brief: true })
  expect(shownText()).toContain('Subtitles until 1:40')
  await wait(11_500)
  expect(sent.at(-1)).toEqual({ type: 'subtitleTrack', slot: 'main', id: null, brief: true })
  expect(session.ui.get().brief).toBeNull()
  await press('ArrowLeft')
  await clickOn(find('.pill .button'))
  expect(sent.at(-1)).toEqual({ type: 'subtitleTrack', slot: 'main', id: english!.id })
  await wait(15_000)
  expect(session.player.get().subtitleId).toBe(english!.id)
  // With subtitles on, a skip back changes nothing.
  sent.length = 0
  await press('ArrowLeft')
  expect(sent.some(({ type }) => type === 'subtitleTrack')).toBe(false)
})

test('the last minute: any key keeps the film going and does nothing else', async () => {
  await open('?state=playing')
  await act(async () => session.actions.sleepLater(1))
  await wait(20_000)
  expect(shownText()).toContain('Stops in 40 seconds')
  await press(' ')
  expect(session.player.get().state).toBe('playing')
  expect(find('.pill')).toBeNull()
  await act(async () => session.actions.sleepLater(1))
  await wait(61_000)
  expect(session.player.get().state).toBe('paused')
})

test('at the end of this film, the next episode does not start by itself', async () => {
  await open(`?state=playing&film=north&at=${films.north.duration - 1}`)
  await act(async () => session.actions.setSleep({ kind: 'end' }))
  await wait(15_000)
  expect(client.openFilm).not.toHaveBeenCalled()
  expect(shownText()).toContain('Play now')
})

test('a film taken off the row can be put back', async () => {
  await open('')
  const titles = () => session.ui.get().recent!.map(({ title }) => title)
  await clickOn(find('[aria-label="Take Salt Country off this row"]'))
  expect(titles()).not.toContain('Salt Country')
  expect(shownText()).toContain('Salt Country is off this row. Your place is kept.')
  await clickOn(find('.pill .button'))
  expect(titles()).toContain('Salt Country')
  await clickOn(find('[aria-label="Take Salt Country off this row"]'))
  await wait(9000)
  expect(find('.pill')).toBeNull()
})

test('the menu of a card: by right click and by its button', async () => {
  await open('')
  client.markWatched = vi.fn(async () => {})
  client.showFilm = vi.fn(async () => {})
  const card = () => [...document.querySelectorAll('.card')].findLast((one) => one.querySelector('.card-title')?.textContent === 'The Glass Orchard')!
  await act(async () => void card().dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true })))
  await clickOn(rowOf('Mark as not watched'))
  expect(client.markWatched).toHaveBeenCalledWith(expect.stringContaining('The Glass Orchard.mkv'), false)
  expect(find('.menu')).toBeNull()
  await clickOn(card().querySelector('.card-tools button'))
  await clickOn(rowOf('Show in'))
  expect(client.showFilm).toHaveBeenCalled()
  await clickOn(card().querySelector('.card-tools button'))
  await clickOn(rowOf('Play from the start'))
  expect(client.openFilm).toHaveBeenCalledWith(expect.stringContaining('The Glass Orchard.mkv'), true)
})

test('the history opens from the row, plays a film, and is cleared with a second press', async () => {
  await open('')
  await clickOn([...document.querySelectorAll('.button')].find(({ textContent }) => textContent === 'Show all'))
  expect(find('.shelf-title')!.textContent).toBe('History')
  expect(shownText()).toContain('Season 1, episodes 3 and 4')
  const clear = () => [...document.querySelectorAll('.shelf-header .button')].at(-1)
  await clickOn(clear())
  expect(find('.history-row')).not.toBeNull()
  await clickOn(clear())
  expect(find('.history-row')).toBeNull()
  await clickOn(find('[aria-label="Back to your films"]'))
  expect(shownText()).toContain('Carry on watching')
})

// Watching together

const heard = (share: Share) => act(async () => tellShare(share))
const inParty = (order: Partial<NonNullable<Share['party']>['order']>, more: Partial<NonNullable<Share['party']>> = {}): Share =>
  ({ ...shares.party, party: { ...shares.party.party!, order: { ...shares.party.party!.order, ...order }, ...more } })

test('a party keeps its speed, and a long press leaves the film alone', async () => {
  await open('?state=playing&share=party')
  await strike('keydown', ' ')
  await wait(500)
  expect(shownText()).toContain('Everyone watches at the same speed')
  await strike('keyup', ' ')
  expect(sent).toEqual([])
})

test('before a party starts nobody can start the film alone, and after it anybody can pause it', async () => {
  await open('?state=paused&share=room')
  await act(async () => session.actions.closeRoom())
  sent = []
  await press(' ')
  expect(sent.map(({ type }) => type)).not.toContain('toggle')
  await heard(inParty({}))
  await press(' ')
  expect(sent.some(({ type }) => ['toggle', 'play', 'pause'].includes(type))).toBe(true)
})

test('nobody changes the speed in a party', async () => {
  await open('?state=playing&share=party')
  await act(async () => session.actions.setSpeed(1.5))
  expect(sent.map(({ type }) => type)).not.toContain('speed')
  expect(shownText()).toContain('Everyone watches at the same speed')
})

test('the start of a party is counted down, and later orders are not', async () => {
  await open('?state=paused&share=room')
  await heard(inParty({ at: 1 }, { startsIn: 2600 }))
  expect(session.ui.get().startsIn).toBe(3)
  await wait(1000)
  expect(session.ui.get().startsIn).toBe(2)
  await wait(2000)
  expect(session.ui.get().startsIn).toBeNull()
  await heard(inParty({ at: 2, playing: false }, { startsIn: 2600 }))
  expect(session.ui.get().startsIn).toBeNull()
})

test('a new line is told once while the chat is closed, and is read when it opens', async () => {
  await open('?state=playing&share=party')
  const { said } = shares.party.party!
  await heard(inParty({}, { said: [...said, { from: 'ali', name: 'Ali', text: 'Look behind him' }] }))
  expect(shownText()).toContain('Ali: Look behind him')
  expect(session.ui.get().unread).toBe(1)
  await act(async () => session.actions.toggleChat())
  expect(session.ui.get().unread).toBe(0)
  expect(find('.chat')!.textContent).toContain('Look behind him')
})

test('keys typed into the chat do not reach the player', async () => {
  await open('?state=playing&share=party&chat=1')
  sent = []
  await press(' ', {}, find('[data-chat-input]')!)
  await press('m', {}, find('[data-chat-input]')!)
  expect(sent).toEqual([])
})

test('a friend who asks to come in is answered from the dialog', async () => {
  await open('?state=paused&share=ask')
  const letIn = vi.spyOn(client, 'letIn')
  await act(async () => find('.dialog .button-main, .dialog button[type=submit]')!.click())
  expect(letIn.mock.calls).toEqual([['ali', true], ['sara', true], ['omar', true]])
})

test('back in the library, the party can be returned to', async () => {
  await open('?state=idle&share=party')
  const back = vi.spyOn(client, 'openPartyFilm')
  expect(shownText()).toContain('The party is watching Salt Country')
  await act(async () => [...document.querySelectorAll('button')].find(({ textContent }) => textContent === 'Back to the film')!.click())
  expect(back).toHaveBeenCalledOnce()
})

test('a friend picks the quality, and the line shows what of it is here', async () => {
  await open('?state=playing&share=guest-automatic')
  const choose = vi.spyOn(client, 'setQuality')
  await act(async () => find('[aria-label="Quality, 1080"]')!.click())
  expect(shownText()).toContain('1080 now')
  await act(async () => [...document.querySelectorAll<HTMLButtonElement>('.menu .menu-row')].find(({ textContent }) => textContent!.startsWith('Save data'))!.click())
  expect(choose).toHaveBeenCalledWith(shares['guest-automatic'].quality!.id, 'saveData')
})

test('the host has no quality to pick', async () => {
  await open('?state=playing&share=party')
  expect(find('.quality-button')).toBeNull()
})

// Links
const button = (text: string) => [...document.querySelectorAll<HTMLButtonElement>('.dialog button')].find((one) => one.textContent === text)
const click = (text: string) => act(async () => button(text)!.click())

test('a pasted link is read, and the film opens by itself once it can start', async () => {
  await open('?state=idle')
  client.copiedInvite = async () => null
  const read = vi.spyOn(client, 'readLink')
  const take = vi.spyOn(client, 'takeLink')
  const watch = vi.spyOn(client, 'openArriving')
  await press('v', { metaKey: true })
  expect(read).toHaveBeenCalledWith(await client.copiedLink())
  await heard(shares['link-reading'])
  expect(shownText()).toContain('Reading the link')
  await heard(shares['link-found'])
  expect(shownText()).toContain('Video from archive.org')
  await click('Watch now')
  expect(take).toHaveBeenCalledWith([0], false)
  await heard(shares['link-starts'])
  expect(shownText()).toContain('Starts in about 20 seconds')
  expect(watch).not.toHaveBeenCalled()
  const [film] = shares['link-starts'].arriving
  await heard({ ...shares['link-starts'], arriving: [{ ...film!, canStart: true }] })
  expect(watch).toHaveBeenCalledWith(film!.id)
  expect(find('.dialog')).toBeNull()
})

test('the first torrent is explained before anybody is asked for it', async () => {
  await open('?state=idle&first-torrent')
  client.copiedInvite = async () => null
  client.copiedLink = async () => 'magnet:?xt=urn:btih:abc'
  const read = vi.spyOn(client, 'readLink')
  await press('v', { metaKey: true })
  expect(shownText()).toContain('They can see your internet address')
  expect(read).not.toHaveBeenCalled()
  await click('Continue')
  expect(read).toHaveBeenCalledWith('magnet:?xt=urn:btih:abc')
})

test('looking for a torrent goes on in the background and comes back with what it found', async () => {
  await open('?state=idle&share=link-looking')
  await press('Escape')
  expect(find('.dialog')).toBeNull()
  await heard(shares['link-still-looking'])
  expect(find('.dialog')).toBeNull()
  await heard(shares['torrent-several'])
  const take = vi.spyOn(client, 'takeLink')
  expect(shownText()).toContain('12 of 12 chosen')
  await act(async () => find('.file-box')!.click())
  await click('Keep them')
  expect(take).toHaveBeenCalledWith([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11], true)
})

// The small window
test('the small window shows only the film, and Escape leads back', async () => {
  await open('?state=playing')
  const setSmall = vi.spyOn(client, 'setSmall')
  await press('s')
  expect(setSmall).toHaveBeenLastCalledWith(true, expect.any(Number))
  expect(find('.small-back')).not.toBeNull()
  expect(find('.bar')).toBeNull()
  await press('Escape')
  expect(setSmall).toHaveBeenLastCalledWith(false, expect.any(Number))
  expect(find('.bar')).not.toBeNull()
})

test('what needs more room brings the big window back', async () => {
  await open('?state=playing')
  const setSmall = vi.spyOn(client, 'setSmall')
  await press('s')
  await press('?')
  expect(setSmall).toHaveBeenLastCalledWith(false, expect.any(Number))
  expect(setSmall).toHaveBeenCalledTimes(2)
  expect(find('.help')).not.toBeNull()
})
