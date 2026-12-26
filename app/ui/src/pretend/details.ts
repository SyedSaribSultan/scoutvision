// Invented stories for the pretend player.
import type { FilmChoice, FilmDetails, FilmPage, LibraryFilm } from '../contract'
import { filmsIn } from '../library'
import { films } from './films'
import { libraries } from './library'

const everything = filmsIn(libraries.full.folder)
const isEpisode = ({ path }: LibraryFilm) => path.includes('/Northbound/')
/** The films a source knows. */
const known = [/\/Northbound\//, /Harbour Lights\/Harbour Lights\.mkv$/, /Salt Country/, /Glass Orchard/]
export const hasStory = (path: string) => known.some((pattern) => pattern.test(path))

const story: FilmDetails = {
  state: 'found', source: 'Wikipedia', link: 'https://en.wikipedia.org/wiki/Salt', title: 'Salt Country', year: 2021, genres: ['Drama', 'Adventure'],
  story: 'A mapmaker crosses a dried-up sea on foot to find the town she was born in. The people she meets on the way each remember a different version of it.',
  directors: ['Marianne Oakenfield'], cast: ['Ines Varga', 'Tom Aldous', 'Safia Rahmani', 'Peter Lund', 'Hana Okafor', 'Ilya Brandt'], episode: null,
}
const episode: FilmDetails = {
  ...story, source: 'TVmaze', link: 'https://www.tvmaze.com/shows/0', title: 'Northbound', year: 2019, directors: [], genres: ['Drama', 'Mystery'],
  story: 'The plough is stuck below the pass, and the radio only works at night. Somebody on the train knows more about the lanterns than they say.', episode: 'The Long Night',
}
/** Longer than anything real, to see that the page takes it. */
const long: FilmDetails = {
  ...story, source: 'TMDB', title: 'Our summer holiday by the lake, second week, or How everybody learned to row a boat', year: null, story: `${story.story} `.repeat(4).trim(),
  cast: Array.from({ length: 6 }, (_, at) => `Maximiliana Featherstonehaugh the ${at + 1}th`),
}
const bare = Object.fromEntries((['unsure', 'nothing', 'removed', 'unknown', 'off', 'offline'] as const).map((state) => [state, { state }])) as Record<Exclude<FilmDetails['state'], 'found'>, FilmDetails>
/** `looking` never gets an answer. */
export const stories = { found: story, episode, long, ...bare, looking: null }
export type StoryName = keyof typeof stories

export function pretendPage(path: string): FilmPage {
  const film = everything.find((film) => film.path === path)
  if (!film) throw new Error('The file is gone')
  const { picture, audio, subtitles } = films.salt
  return {
    path, title: isEpisode(film) ? 'Northbound' : film.title, subtitle: isEpisode(film) ? `Season 1, episode ${film.title.replace('. ', ': ')}` : film.detail, isEpisode: isEpisode(film),
    cover: film.cover, size: 58e9, duration: film.duration, position: film.position, picture, audio, subtitles: subtitles.map(({ language }) => language), times: film.watched ? 2 : film.position ? 0 : 1, last: '2026-11-03T20:15:00Z',
  }
}

export const choices: FilmChoice[] = [
  { id: 'wikipedia-1', title: 'Harbour Lights', note: '2019 British drama film' }, { id: 'wikipedia-2', title: 'Harbour Lights', note: '1987 Canadian film' },
  { id: 'wikipedia-3', title: 'Harbour Lights Returns', note: '2021 film by Tom Aldous' }, { id: 'wikipedia-4', title: 'The Light in the Harbour', note: '1954 film' },
  { id: 'wikipedia-5', title: 'Harbour of Lights and Other Things Nobody Should Ever Have to Remember', note: '2003 documentary film about a town at the end of a long road by the sea' },
  { id: 'wikipedia-6', title: 'Harbour', note: '2011 short film' }, { id: 'wikipedia-7', title: 'Lights', note: '1998 film' }, { id: 'wikipedia-8', title: 'The Harbour', note: '1976 film' },
]
