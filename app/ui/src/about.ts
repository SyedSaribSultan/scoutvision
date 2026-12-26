// What the page of a film says, in words.
import type { FilmDetails, FilmPage } from './contract'
import { folderName, languageName, lengthName, pictureTags, soundTag, timeLeft, wallClock } from './format'
import { sizeName } from './sharing'

type Story = Extract<FilmDetails, { state: 'found' }>
const storyOf = (details: FilmDetails | null): Story | null => (details?.state === 'found' ? details : null)

/** A film goes by the name people know. An episode keeps the line that says which one it is. */
export function aboutHead(page: FilmPage, details: FilmDetails | null, now: number): { title: string; line: string } {
  const story = storyOf(details)
  const { subtitle, isEpisode, duration, position } = page
  const left = duration - position
  const which = isEpisode ? (story?.episode && subtitle && !subtitle.includes(':') ? `${subtitle}: ${story.episode}` : subtitle) : (story?.year ?? subtitle)
  const length = position > 0 ? timeLeft(left) : lengthName(duration)
  const parts = [which, duration > 0 && length, duration > 0 && `Ends at ${wallClock(now + left * 1000)}`, story?.genres.join(', ')]
  return { title: story?.title ?? page.title, line: parts.filter(Boolean).map((part) => `${part}.`).join(' ') }
}

export function aboutTags({ picture, audio, size }: FilmPage): string[] {
  const track = audio.find(({ isDefault }) => isDefault) ?? audio[0]
  return [...(picture ? pictureTags(picture) : []), track ? soundTag(track) : '', size > 0 ? sizeName(size) : ''].filter(Boolean)
}

const languagesOf = (codes: (string | null)[]) => [...new Set(codes.map(languageName).filter((name) => name !== null))].join(', ')

const times = (count: number) => (count === 1 ? 'Once' : count === 2 ? 'Twice' : `${count} times`)
export function watchedWords({ times: count, last }: Pick<FilmPage, 'times' | 'last'>): string {
  if (!count || !last) return 'Not to the end yet'
  const day = new Date(last).toLocaleDateString('en-GB', { day: 'numeric', month: 'long', ...(new Date(last).getFullYear() !== new Date().getFullYear() && { year: 'numeric' }) })
  return count === 1 ? `Once, on ${day}` : `${times(count)}, last on ${day}`
}

/** Rows without anything to say are left out. */
export function aboutFacts(page: FilmPage, details: FilmDetails | null): { label: string; value: string }[] {
  const story = storyOf(details)
  const rows = {
    Director: story?.directors.join(', '),
    Cast: story?.cast.join(', '),
    Sound: languagesOf(page.audio.map(({ language }) => language)),
    Subtitles: languagesOf(page.subtitles),
    Watched: watchedWords(page),
    Where: folderName(page.path),
  }
  return Object.entries(rows).flatMap(([label, value]) => (value ? [{ label, value }] : []))
}

/** What is said in place of a story. `button` leads on from there. */
export function missingStory(details: FilmDetails | null, isEpisode: boolean): { text: string; button: 'find' | 'which' | 'online' | 'again' | null } | null {
  const what = isEpisode ? 'series' : 'film'
  switch (details?.state) {
    case undefined: return { text: 'Looking for the story …', button: null }
    case 'found': return null
    case 'unknown': return { text: 'This may be a video of your own, so nobody was asked about it.', button: 'find' }
    case 'unsure': return { text: `It is not certain which ${what} this is.`, button: 'which' }
    case 'nothing': return { text: `No ${what} with this name was found.`, button: 'which' }
    case 'removed': return { text: 'You chose no story for this one.', button: 'which' }
    case 'off': return { text: 'Stories and cast are switched off.', button: 'online' }
    case 'offline': return { text: 'The story could not be looked up just now.', button: 'again' }
  }
}
