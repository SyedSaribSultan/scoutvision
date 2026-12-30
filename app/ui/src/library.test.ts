import { expect, test } from 'vitest'
import type { LibraryFilm } from './contract'
import { awayNote, awayPlace, coverOf, filmNote, folderAbove, folderNote, inOrder, placeNote, searchLibrary, trailTo, upNext } from './library'
import { libraries, libraryPath } from './pretend/library'

const library = libraries.full.folder
const at = (path: string) => trailTo(library, `${libraryPath}/${path}`).at(-1)!
const film = (more: Partial<LibraryFilm>): LibraryFilm => ({ path: '/a.mkv', title: 'A', detail: null, added: 0, ready: true, cover: null, duration: 6000, position: 0, watched: false, ...more })
const folder = (...films: Partial<LibraryFilm>[]) => ({ path: '/f', title: 'F', detail: null, added: 0, folders: [], films: films.map(film) })

test('the way to a folder, and back up', () => {
  const titles = (path: string | null) => trailTo(library, path).map(({ title }) => title)
  expect(titles(null)).toEqual(['Movies & TV'])
  expect(titles(`${libraryPath}/Northbound/Season 1`)).toEqual(['Movies & TV', 'Northbound', 'Season 1'])
  // Removed on the disk while it was open: the folder around it shows.
  expect(titles(`${libraryPath}/Northbound/Season 9`)).toEqual(['Movies & TV', 'Northbound'])
  expect(titles(`${libraryPath}/Northbound 2`)).toEqual(['Movies & TV'])
  expect(folderAbove(library, `${libraryPath}/Northbound/Season 1`)).toBe(`${libraryPath}/Northbound`)
  expect(folderAbove(library, `${libraryPath}/Northbound`)).toBeNull()
  expect(folderAbove(null, '/anything')).toBeNull()
})

test('a path on Windows', () => {
  const inner = { ...folder({}), path: 'C:\\Films\\Show', title: 'Show' }
  expect(trailTo({ ...folder(), path: 'C:\\Films', folders: [inner] }, 'C:\\Films\\Show').at(-1)).toBe(inner)
})

test('a whole drive on Windows', () => {
  const show = { ...folder({}), path: 'E:\\Show', title: 'Show' }
  const drive = { ...folder(), path: 'E:\\', title: 'E:', folders: [show] }
  expect(trailTo({ ...folder(), path: 'C:\\Films', folders: [drive] }, 'E:\\Show').at(-1)).toBe(show)
})

test('further folders, and one whose drive is away', () => {
  const { folder: all, places } = libraries.away
  const [films, tapes] = places
  const inside = (path: string) => all!.folders.find((folder) => folder.path === path)
  expect(trailTo(all!, `${films!.path}/Season 1`).map(({ title }) => title)).toEqual(['Movies & TV', 'Films', 'Season 1'])
  expect(awayPlace(places, `${films!.path}/Low Tide.mkv`)).toBe(films)
  expect(awayPlace(places, `${films!.path} 2/Low Tide.mkv`)).toBeUndefined()
  expect(awayPlace(places, `${tapes!.path}/Boat.mkv`)).toBeUndefined()
  expect(placeNote(films!, inside(films!.path))).toBe('Red Drive is not connected, 4 videos')
  expect(placeNote(tapes!, inside(tapes!.path))).toBe('On this computer, 2 videos')
  expect(placeNote(libraries.drives.places[0]!, undefined)).toBe('On Red Drive')
  expect(awayNote({ ...tapes!, state: 'away' })).toBe('Not found on this computer')
  expect(searchLibrary(all!, 'low tide')).toHaveLength(1)
})

test('what a folder says about itself', () => {
  expect(folderNote(at('Northbound'))).toBe('3 of 12 watched')
  expect(folderNote({ ...at('Northbound'), folders: at('Northbound').folders.map((season) => ({ ...season, films: season.films.map((one) => ({ ...one, watched: false })) })) })).toBe('2 seasons, 12 videos')
  expect(folderNote(at('Family videos'))).toBe('2 folders, 4 videos')
  expect(folderNote(at('Family videos/New folder'))).toBe('Empty')
  expect(folderNote({ ...folder({ watched: true }), detail: 'Season 1' })).toBe('Season 1 · All watched')
  expect(folderNote(folder({}))).toBe('1 video')
})

test('what a film says about itself', () => {
  expect(filmNote(film({ detail: '2021' }))).toBe('2021 · 1 h 40 min')
  expect(filmNote(film({ position: 5400 }))).toBe('10 min left')
  expect(filmNote(film({ duration: 0 }))).toBe('')
  expect(filmNote(film({ ready: false }))).toBe('Still downloading')
})

test('the film to go on with', () => {
  const label = (...films: Partial<LibraryFilm>[]) => upNext(folder(...films))?.label
  const [one, two, three] = [{ title: '1. First' }, { title: 'Episode 2' }, { title: '3. Third' }]
  expect(label(one, two, three)).toBe('Play episode 1')
  expect(label({ ...one, watched: true }, { ...two, watched: true }, three)).toBe('Carry on with episode 3')
  expect(label({ ...one, watched: true }, { ...two, position: 900 }, three)).toBe('Carry on with episode 2')
  // The last one was watched, an earlier one was not.
  expect(label(one, { ...two, watched: true })).toBe('Carry on with episode 1')
  expect(label({ ...one, watched: true }, { ...two, watched: true })).toBe('Play from the start')
  expect(label({ title: 'Iron Gate' }, { title: 'Vale' })).toBe('Play')
  expect(label({ title: '1917' }, { title: '2012' })).toBe('Play')
  expect(label(one, { ...two, ready: false })).toBeUndefined()
})

test('search looks everywhere, folders first, however it is written', () => {
  const found = (words: string) => searchLibrary(library, words).map((one) => ('folder' in one ? `${one.folder.title}/` : one.film.title))
  expect(found('HARBOUR lights')).toEqual(['Harbour Lights/', 'Harbour Lights', 'Harbour Lights: Last Boat', 'Harbour Lights Returns'])
  expect(found('hárbour wálk')).toEqual(['Harbour walk'])
  expect(found('nothing like it')).toEqual([])
  expect(searchLibrary(library, 'boat')[0]!.where).toBe('In Family videos, Summer 2024')
  expect(searchLibrary(library, 'salt country')[0]!.where).toBe('')
})

test('order and covers', () => {
  const films = [film({ title: 'Old', added: 1 }), film({ title: 'New', added: 2 })]
  expect(inOrder(films, 'name').map(({ title }) => title)).toEqual(['Old', 'New'])
  expect(inOrder(films, 'newest').map(({ title }) => title)).toEqual(['New', 'Old'])
  expect(coverOf(at('Northbound'))).toContain('north')
  expect(coverOf(at('Family videos/New folder'))).toBeNull()
})
