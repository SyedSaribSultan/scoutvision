// The opening of an episode, for files whose chapters name it. Nothing is guessed: without a name there is no opening.
import type { Chapter } from './contract'

const name = '(?:intro|opening|opening (?:credits|titles?|theme|song|sequence)|(?:main )?titles?|main title theme|title (?:sequence|song)|theme(?: song)?)'
/** One name, or several with a stroke between them, as in "Intro/Opening". */
const names = new RegExp(`^${name}(?:\\s*/\\s*${name})*$`, 'i')
/** Longer than this, "Opening" is the first scene of a film and not its titles. */
const longest = 240
const shortest = 5
/** How long the button shows by itself. After that it comes and goes with the controls. */
const offer = 10

/** The opening that runs at this moment. It ends where the next chapter starts. */
export function introAt(chapters: Chapter[], time: number): { end: number; isNew: boolean } | null {
  const now = chapters.findLastIndex(({ start }) => start <= time)
  const [chapter, next] = [chapters[now], chapters[now + 1]]
  if (!chapter || !next || !names.test(chapter.title.trim())) return null
  const length = next.start - chapter.start
  return length >= shortest && length <= longest ? { end: next.start, isNew: time < chapter.start + offer } : null
}
