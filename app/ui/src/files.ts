// Sorts dropped files into films, subtitles and everything else, by their ending.
const films = new Set('mkv mp4 m4v mov avi ts m2ts mts webm wmv flv mpg mpeg vob ogv ogm 3gp divx asf rmvb'.split(' '))
const subtitles = new Set('srt ass ssa vtt sub idx sup'.split(' '))

export type FileKind = 'film' | 'subtitle' | 'torrent' | 'other'
/** `subtitleWithoutFilm`: there is no film to put the subtitles on. */
export type DropKind = FileKind | 'subtitleWithoutFilm'

export const fileName = (path: string) => path.split(/[/\\]/).pop() ?? path

export function fileKind(path: string): FileKind {
  const ending = fileName(path).split('.').pop()?.toLowerCase() ?? ''
  return films.has(ending) ? 'film' : subtitles.has(ending) ? 'subtitle' : ending === 'torrent' ? 'torrent' : 'other'
}

export function sortFiles(paths: string[]) {
  return {
    film: paths.find((path) => fileKind(path) === 'film') ?? null,
    torrent: paths.find((path) => fileKind(path) === 'torrent') ?? null,
    subtitles: paths.filter((path) => fileKind(path) === 'subtitle'),
  }
}

/** What a drop of these files would do, and the file name to show for it. */
export function describeDrop(paths: string[], filmOpen: boolean): { kind: DropKind; name: string } {
  const { film, torrent, subtitles: [subtitle] } = sortFiles(paths)
  if (film) return { kind: 'film', name: fileName(film) }
  if (subtitle) return { kind: filmOpen ? 'subtitle' : 'subtitleWithoutFilm', name: fileName(subtitle) }
  if (torrent) return { kind: 'torrent', name: fileName(torrent) }
  return { kind: 'other', name: fileName(paths[0] ?? '') }
}
