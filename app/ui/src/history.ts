// The history as evenings: what was watched on each, in words.
import type { Film, View } from './contract'

export interface Evening { name: string; films: { key: string; film: Film; still: string | null; note: string }[] }

/** A film begun at two in the night belongs to the evening before. */
const dayEnds = 5
const dayOf = (time: Date) => new Date(time.getFullYear(), time.getMonth(), time.getDate() - (time.getHours() < dayEnds ? 1 : 0))

function dayName(day: Date, now: Date, first: Date): string {
  const today = dayOf(now)
  const ago = Math.round((today.getTime() - day.getTime()) / 86_400_000)
  if (ago === 0) return first.getHours() >= 18 || first.getHours() < dayEnds ? 'Tonight' : 'Today'
  if (ago === 1) return 'Yesterday'
  const parts = new Intl.DateTimeFormat('en-GB', { weekday: 'long', day: 'numeric', month: 'long' }).format(day).replace(/^(\w+) /, '$1, ')
  return day.getFullYear() === today.getFullYear() ? parts : `${parts} ${day.getFullYear()}`
}

const ordinals = ['', '', 'second', 'third', 'fourth', 'fifth']
function lengthOf(seconds: number): string {
  const minutes = Math.max(1, Math.round(seconds / 60))
  const [hours, rest] = [Math.floor(minutes / 60), minutes % 60]
  const unit = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`
  return [hours && unit(hours, 'hour'), (rest || !hours) && unit(rest, 'minute')].filter(Boolean).join(' ')
}

/** "3 and 4", "3 to 6", "3, 5 and 6" */
function listed(numbers: number[]): string {
  const all = [...new Set(numbers)].sort((a, b) => a - b)
  if (all.length > 2 && all.at(-1)! - all[0]! === all.length - 1) return `${all[0]} to ${all.at(-1)}`
  return all.length > 1 ? `${all.slice(0, -1).join(', ')} and ${all.at(-1)}` : String(all[0])
}

const episodeOf = (film: Film) => {
  const [, season, number] = /^(?:(Season \d+), )?episode (\d+)/i.exec(film.subtitle ?? '') ?? []
  return number ? { season: season ?? null, number: Number(number) } : null
}

function noteFor(views: View[]): string {
  const { film, time } = views[0]!
  const finished = views.some((view) => view.finished)
  const seen = `${lengthOf(views.reduce((sum, view) => sum + view.seen, 0))}, not finished`
  const episode = episodeOf(film)
  if (!episode) return finished ? `To the end${time > 1 ? `, ${ordinals[time] ?? `${time}th`} time` : ''}` : seen
  const numbers = views.map((view) => episodeOf(view.film)!.number)
  const several = new Set(numbers).size > 1
  const episodes = [episode.season, `episode${several ? 's' : ''} ${listed(numbers)}`].filter(Boolean).join(', ')
  return `${episodes.charAt(0).toUpperCase()}${episodes.slice(1)}${several || finished ? '' : ` · ${seen}`}`
}

/** `views` come newest first. The same film, or episodes of one season, make one line of an evening. */
export function evenings(views: View[], now: Date): Evening[] {
  const days = new Map<number, Map<string, View[]>>()
  for (const view of views) {
    const day = dayOf(new Date(view.startedAt)).getTime()
    const episode = episodeOf(view.film)
    const key = episode ? `${view.film.title} ${episode.season}` : view.film.id
    const lines = days.get(day) ?? days.set(day, new Map()).get(day)!
    lines.set(key, [...(lines.get(key) ?? []), view])
  }
  return [...days].map(([day, lines]) => {
    const groups = [...lines]
    return {
      name: dayName(new Date(day), now, new Date(groups[0]![1][0]!.startedAt)),
      films: groups.map(([key, views]) => ({
        key: `${day} ${key}`, film: views[0]!.film, still: views.find((view) => view.still)?.still ?? null, note: noteFor(views),
      })),
    }
  })
}
