// The messages of docs/CONTRACT.md, as they leave the page inside Tauri.
import { clearMocks, mockConvertFileSrc, mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { connect } from './client'

let calls: [string, unknown][]
beforeEach(() => {
  calls = []
  vi.stubGlobal('isTauri', true)
  mockWindows('main')
  mockConvertFileSrc('macos')
  mockIPC((command, args) => {
    calls.push([command, args])
    if (command === 'recent') return [{ id: 'a', still: '/data/stills/a.jpg', watchedAt: '2026-12-22T10:00:00Z' }, { id: 'b', still: null, watchedAt: '' }]
    if (command === 'plugin:window|is_fullscreen') return true
  })
})
afterEach(() => {
  clearMocks()
  vi.unstubAllGlobals()
})

test('commands carry the names and arguments of the contract', async () => {
  const { client, frozen, ui } = await connect()
  expect({ frozen, ui }).toEqual({ frozen: false, ui: {} })
  await client.openFilm('/a.mkv')
  await client.send({ type: 'seek', position: 5, exact: true })
  await client.openFilm('/a.mkv', true)
  await client.forget('a')
  await client.setOffList('a', true)
  await client.markWatched('/a.mkv', false)
  await client.clearHistory()
  await client.fonts()
  await client.showFilm('/a.mkv')
  await client.setSettings({ heights: true })
  await client.neighbours()
  await client.pickFilm()
  await client.pickSubtitle()
  await client.startWindowDrag()
  await client.showWindowButtons(false)
  await client.setFullscreen(true)
  for (const button of ['minimize', 'maximize', 'close'] as const) await client.pressWindowButton(button)
  expect(calls).toEqual([
    ['open_film', { path: '/a.mkv', fromStart: false }],
    ['player', { command: { type: 'seek', position: 5, exact: true } }],
    ['open_film', { path: '/a.mkv', fromStart: true }],
    ['forget', { id: 'a' }],
    ['set_off_list', { id: 'a', off: true }],
    ['mark_watched', { path: '/a.mkv', watched: false }],
    ['clear_history', {}],
    ['fonts', {}],
    ['show_film', { path: '/a.mkv' }],
    ['set_settings', { patch: { heights: true } }],
    ['neighbours', {}],
    ['pick_film', {}],
    ['pick_subtitle', {}],
    ['plugin:window|start_dragging', { label: 'main' }],
    ['window_buttons', { shown: false }],
    ['plugin:window|set_fullscreen', { label: 'main', value: true }],
    ['plugin:window|minimize', { label: 'main' }],
    ['plugin:window|toggle_maximize', { label: 'main' }],
    ['plugin:window|close', { label: 'main' }],
  ])
})

test('a still becomes an address that changes with the picture', async () => {
  const { client } = await connect()
  const [first, second] = await client.recent()
  expect(first!.still).toBe('asset://localhost/%2Fdata%2Fstills%2Fa.jpg?v=2026-12-22T10%3A00%3A00Z')
  expect(second!.still).toBeNull()
})

test('listens to the player channel, dropped files and the size of the window', async () => {
  const { client } = await connect()
  const onFullscreen = vi.fn()
  await client.onEvent(() => {})
  await client.onFileDrag(() => {})
  await client.onFullscreen(onFullscreen)
  const events = calls.filter(([command]) => command === 'plugin:event|listen').map(([, args]) => (args as { event: string }).event)
  expect(events).toEqual(['player', 'tauri://drag-enter', 'tauri://drag-over', 'tauri://drag-drop', 'tauri://drag-leave', 'tauri://resize'])
  expect(onFullscreen).toHaveBeenCalledWith(true)
})
