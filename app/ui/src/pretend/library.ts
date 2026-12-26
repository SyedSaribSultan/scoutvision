// An invented library for the pretend player.
import type { Library, LibraryFilm, LibraryFolder, LibraryPlace } from '../contract'
import { stillAt } from './films'

export const libraryPath = '/Users/you/Downloads/Movies & TV'
let clock = 1_790_000_000

const film = (title: string, minutes: number, cover: string | null, more: Partial<LibraryFilm> = {}): LibraryFilm => ({
  path: `${title}.mkv`, title, detail: null, added: (clock -= 3600), ready: true, cover: cover && stillAt(cover), duration: minutes * 60, position: 0, watched: false, ...more,
})
const folder = (title: string, folders: LibraryFolder[], films: LibraryFilm[], detail: string | null = null): LibraryFolder => ({
  path: title, title, detail, added: Math.max(0, ...folders.map((folder) => folder.added), ...films.map((film) => film.added)), folders, films,
})
/** Gives everything its full path. */
const placed = (item: LibraryFolder, path = libraryPath): LibraryFolder => ({
  ...item, path,
  folders: item.folders.map((inner) => placed(inner, `${path}/${inner.path}`)),
  films: item.films.map((film) => ({ ...film, path: `${path}/${film.path}` })),
})

const covers = ['north', 'salt', 'harbour', 'night', 'low', 'orchard']
const season = (n: number, titles: string[], more: (at: number) => Partial<LibraryFilm> = () => ({})) =>
  folder(`Season ${n}`, [], titles.map((title, at) => film(`${at + 1}. ${title}`, 33 + (at % 3), covers[at % covers.length]!, more(at))))

const full = placed(folder('Movies & TV', [
  folder('Family videos', [
    folder('New folder', [], []),
    folder('Summer 2024', [], [film('Our summer holiday by the lake, second week, all the clips joined together', 90, null), film('Boat', 3, 'low'), film('Harbour walk', 6, 'harbour')]),
  ], [film('First steps', 2, 'orchard')]),
  folder('Harbour Lights', [], [
    film('Harbour Lights', 132, 'harbour', { detail: '2019', watched: true }), film('Harbour Lights: Last Boat', 118, 'low', { detail: '2023' }),
    film('Harbour Lights Returns', 125, 'salt', { detail: '2021' }),
  ]),
  folder('Northbound', [
    season(1, ['First Snow', 'The Pass', 'Lanterns', 'The Long Night', 'Thaw', 'South'], (at) => (at < 3 ? { watched: true } : at === 3 ? { position: 1320 } : {})),
    season(2, ['Return', 'Ice Road', 'Signals', 'The Bridge', 'Two Fires', 'Home']),
  ], []),
], [
  film('Night Signal', 116, 'night', { position: 1930 }),
  film('Salt Country', 166, 'salt', { detail: '2021' }),
  film('The Glass Orchard', 133, 'orchard', { watched: true }),
  film('The Long Field', 0, null, { ready: false }),
]))

const place = (path: string, drive: string | null, state: LibraryPlace['state'] = 'here'): LibraryPlace => ({ path, title: path.split('/').pop()!, drive, state })
const onDrive = placed(folder('Films', [season(1, ['Low Water', 'The Weir'])], [film('Low Tide', 97, 'low', { detail: '2020', position: 3960 }), film('Night Signal', 116, 'night')]), '/Volumes/Red Drive/Films')
const tapes = placed(folder('Camera tapes', [], [film('First steps', 2, 'orchard'), film('Boat', 3, 'harbour')]), '/Users/you/Camera tapes')
const withPlaces = (places: LibraryPlace[], ...folders: LibraryFolder[]): Library => ({
  folder: { ...full, folders: [...full.folders, ...folders].sort((a, b) => a.title.localeCompare(b.title)) }, problem: null, places,
})
const manyDrives = Array.from({ length: 9 }, (_, at) => place(`/Volumes/Archive ${at + 1}/Holiday films and everything else from the old computer`, `Archive ${at + 1}`))

export const libraries = {
  drives: withPlaces([place(onDrive.path, 'Red Drive'), place(tapes.path, null)], onDrive, tapes),
  away: withPlaces([place(onDrive.path, 'Red Drive', 'away'), place(tapes.path, null)], onDrive, tapes),
  unseen: withPlaces([place(onDrive.path, 'Red Drive', 'denied')], { ...onDrive, folders: [], films: [] }),
  many: withPlaces(manyDrives),
  full: { folder: full, problem: null, places: [] },
  empty: { folder: placed(folder('Movies & TV', [], [])), problem: null, places: [] },
  denied: { folder: null, problem: 'denied', places: [] },
  broken: { folder: null, problem: 'other', places: [] },
} satisfies Record<string, Library>
export type LibraryName = keyof typeof libraries
