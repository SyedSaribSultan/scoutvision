// What the library's page shows, worked out from the folders and films the shell found.
import type { LibraryFilm, LibraryFolder, LibraryPlace, Settings } from './contract'
import { lengthName, timeLeft } from './format'

/** Whether a path is this folder or lies in it. The slash is of either kind, and a whole drive ends with one: "E:\\". */
function isIn(path: string, folder: string): boolean {
  const root = folder.replace(/[/\\]$/, '')
  return path === folder || (path.startsWith(root) && /^[/\\]/.test(path.slice(root.length)))
}

/** The folders from the library down to this one. Ends at the last one that still exists. */
export function trailTo(library: LibraryFolder, path: string | null): LibraryFolder[] {
  const trail = [library]
  while (path && trail.at(-1)!.path !== path) {
    const inner = trail.at(-1)!.folders.find((folder) => isIn(path, folder.path))
    if (!inner) break
    trail.push(inner)
  }
  return trail
}

/** The path of the folder around this one, or null for the library itself. */
export function folderAbove(library: LibraryFolder | null | undefined, path: string): string | null {
  const trail = library ? trailTo(library, path) : []
  // A folder that is gone already shows the one around it.
  const above = trail.length - (trail.at(-1)?.path === path ? 2 : 1)
  return above > 0 ? trail[above]!.path : null
}

/** The added folder a path lies in, while its films cannot be played. */
export const awayPlace = (places: LibraryPlace[] | undefined, path: string): LibraryPlace | undefined =>
  places?.find((place) => place.state !== 'here' && isIn(path, place.path))

/** "Red Drive is not connected" */
export function awayNote({ drive, state }: LibraryPlace): string {
  if (state === 'denied') return 'ScoutVision may not read it'
  return drive ? `${drive} is not connected` : 'Not found on this computer'
}

/** What the list of folders says about one: "On Red Drive, 3 videos" */
export function placeNote(place: LibraryPlace, folder: LibraryFolder | undefined): string {
  const where = place.state === 'here' ? `On ${place.drive ?? 'this computer'}` : awayNote(place)
  const videos = folder ? filmsIn(folder).length : 0
  return videos ? `${where}, ${count(videos, 'video')}` : where
}

/** Every film in a folder, at any depth. */
export const filmsIn = (folder: LibraryFolder): LibraryFilm[] => [...folder.folders.flatMap(filmsIn), ...folder.films]

/** The first picture there is, the folder's own films first. */
export const coverOf = (folder: LibraryFolder): string | null =>
  folder.films.find((film) => film.cover)?.cover ?? folder.folders.map(coverOf).find(Boolean) ?? null

/** The shell sorts by name. */
export const inOrder = <T extends { added: number }>(items: T[], order: Settings['libraryOrder']): T[] =>
  order === 'newest' ? items.toSorted((a, b) => b.added - a.added) : items

const count = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`
const isSeason = ({ title, detail }: LibraryFolder) => /^Season \d+$/.test(detail ?? title)
const join = (...parts: (string | false | null | undefined)[]) => parts.filter(Boolean).join(' · ')

/** "Season 1 · 2 of 6 watched", "2 seasons, 14 videos" */
export function folderNote(folder: LibraryFolder): string {
  const films = filmsIn(folder)
  const watched = films.filter((film) => film.watched).length
  const { length: folders } = folder.folders
  if (!films.length) return join(folder.detail, folders ? count(folders, 'folder') : 'Empty')
  if (watched) return join(folder.detail, watched < films.length ? `${watched} of ${films.length} watched` : 'All watched')
  const inner = folders > 1 && count(folders, folder.folders.every(isSeason) ? 'season' : 'folder')
  return join(folder.detail, [inner, count(films.length, 'video')].filter(Boolean).join(', '))
}

/** "2021 · 2 h 46 min", "12 min left" */
export function filmNote({ detail, ready, duration, position }: LibraryFilm): string {
  if (!ready) return 'Still downloading'
  return join(detail, position ? timeLeft(duration - position) : duration > 0 && lengthName(duration))
}

/** The film to go on with in a folder: one that was started, or the first after the last one watched. */
export function upNext({ films }: LibraryFolder): { film: LibraryFilm; label: string } | null {
  const ready = films.filter((film) => film.ready)
  if (ready.length < 2) return null
  const last = ready.findLastIndex((film) => film.watched)
  const film = ready.findLast((film) => film.position > 0) ?? ready.slice(last + 1).find((film) => !film.watched) ?? ready.find((film) => !film.watched)
  if (!film) return { film: ready[0]!, label: 'Play from the start' }
  // Titles of episodes begin with their number: "4. The Long Night", "Episode 4".
  const episode = /^(?:Episode (\d+)$|(\d+)\. )/.exec(film.title)?.slice(1).find(Boolean)
  const start = film.position > 0 || last >= 0 ? 'Carry on' : 'Play'
  return { film, label: !episode ? start : start === 'Play' ? `Play episode ${episode}` : `Carry on with episode ${episode}` }
}

const simple = (text: string) => text.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase()

export type Found = { folder: LibraryFolder; where: string } | { film: LibraryFilm; where: string }

/** Folders and films whose name has every word in it, however it is written. Folders come first. */
export function searchLibrary(library: LibraryFolder, search: string): Found[] {
  const words = simple(search).split(/\s+/).filter(Boolean)
  const fits = ({ path, title, detail }: LibraryFolder | LibraryFilm) => {
    const name = simple([path.split(/[/\\]/).pop(), title, detail].join(' '))
    return words.every((word) => name.includes(word))
  }
  const folders: Found[] = []
  const films: Found[] = []
  const look = (folder: LibraryFolder, trail: string[]) => {
    const where = trail.length ? `In ${trail.join(', ')}` : ''
    for (const inner of folder.folders) {
      if (fits(inner)) folders.push({ folder: inner, where })
      look(inner, [...trail, inner.title])
    }
    films.push(...folder.films.filter(fits).map((film) => ({ film, where })))
  }
  look(library, [])
  return [...folders, ...films]
}
