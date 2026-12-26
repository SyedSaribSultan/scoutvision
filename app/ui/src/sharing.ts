// Words and small sums for sending films to friends and watching together. Nothing here touches the page.
import type { Arriving, LinkTrouble, Party, Person, Sending, Share } from './contract'

/** "8.5 GB", "640 MB". */
export function sizeName(bytes: number): string {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(bytes >= 1e11 ? 0 : 1).replace(/\.0$/, '')} GB`
  return `${Math.max(1, Math.round(bytes / 1e6))} MB`
}

/** The line a film needs to play while it arrives: "80 Mbps". With room to spare, because no line is steady. */
export const lineSpeed = (bytes: number, seconds: number) => `${Math.max(1, Math.ceil((bytes * 8 * 1.4) / seconds / 1e6))} Mbps`

/** "20 seconds", "12 minutes", "2 hours 25 minutes". Rounded, because it is a guess. */
export function about(seconds: number): string {
  const count = (n: number, word: string) => `${n} ${word}${n === 1 ? '' : 's'}`
  if (seconds < 55) return count(Math.max(5, Math.ceil(seconds / 5) * 5), 'second')
  const minutes = Math.round(seconds / 60)
  if (minutes < 60) return count(Math.max(1, minutes), 'minute')
  const rest = Math.round((minutes % 60) / 5) * 5
  const hours = Math.floor(minutes / 60) + (rest === 60 ? 1 : 0)
  return rest % 60 ? `${count(hours, 'hour')} ${count(rest, 'minute')}` : count(hours, 'hour')
}

/** "Ali", "Ali and Sara", "Ali, Sara and Omar". */
export const together = (names: string[]) =>
  names.length < 2 ? (names[0] ?? '') : `${names.slice(0, -1).join(', ')} and ${names.at(-1)}`

export const nameOf = (person: Person, party: Party) => (person.id === party.myId ? 'You' : person.name)
export const initial = (name: string) => [...name.trim()][0]?.toUpperCase() ?? '?'

export function personState(person: Person): string {
  switch (person.state) {
    case 'choosing': return 'Choosing'
    case 'asking': return person.wants === 'nothing' ? 'Has the same film' : person.wants === 'watch' ? 'Wants to watch now' : 'Wants to get it first'
    case 'getting': return `Getting the film, ${Math.floor(person.have * 100)} %`
    case 'ready': return 'Ready'
    case 'away': return 'Lost the connection'
  }
}

/** Friends the host has not answered yet. */
export const asking = (party: Party) => (party.isHost ? party.people.filter((person) => person.state === 'asking') : [])
export const others = (party: Party) => party.people.filter((person) => person.id !== party.myId)
export const notReady = (party: Party) => others(party).filter((person) => person.state !== 'ready')

export function arrivingState(film: Arriving): string {
  const at = `${Math.floor(film.have * 100)} %`
  switch (film.state) {
    case 'waiting': return film.kind === 'web' ? `${film.from} does not answer. It goes on by itself` : film.kind === 'torrent' ? 'Looking for someone who has this' : 'Nobody who has it is online. It goes on by itself'
    case 'arriving': return film.secondsLeft === null ? 'Looking for the quickest way' : `${about(film.secondsLeft)} left`
    case 'paused': return `Paused at ${at}`
    case 'noSpace': return `Needs ${sizeName(film.needs)}. You have ${sizeName(film.free)} free. It goes on when there is room`
    case 'checking': return 'Checking'
    case 'whole': return 'Here until you clear it away'
    case 'inLibrary': return 'In your library'
    case 'ended': return 'This link has ended. A fresh link to the same video goes on from here'
    case 'failed': return film.message
  }
}

/** Why a link leads nowhere, and what to do about it. */
export const linkTroubles: Record<LinkTrouble, [title: string, text: string]> = {
  notALink: ['This is not a link', 'Copy the whole address. It starts with https or magnet.'],
  webPage: ['This is a web page', 'Copy the link to the video itself. On many sites you find it with a right click on the download button.'],
  noVideo: ['There is no video here', 'The link works, but it does not lead to a video ScoutVision can play.'],
  ended: ['This link has ended', 'The site no longer has the video. Copy a fresh link and try again.'],
  noAnswer: ['Nobody answers', 'Check your internet, or try again a little later.'],
  already: ['It is on its way already', 'You find it at the top of your library.'],
}

export function sendingState(film: Sending): string {
  switch (film.state) {
    case 'needed': return film.secondsLeft === null ? 'Sending' : `Stay online for ${about(film.secondsLeft)}`
    case 'mayLeave': return 'You can close now. They finish together, but slower'
    case 'waiting': return 'Your friends are offline. It goes on when one is back'
    case 'paused': return 'Paused'
    case 'changed': return 'This film was moved or changed, so it cannot be sent'
    case 'done': return 'Everyone has it'
  }
}

/** What stands in the row "On its way": films coming in, and those going out that somebody still needs. */
export function onItsWay(share: Share | null): { arriving: Arriving[]; sending: Sending[] } {
  return {
    arriving: share?.arriving.filter((film) => film.state !== 'inLibrary') ?? [],
    sending: share?.sending.filter((film) => film.state !== 'done') ?? [],
  }
}

/** What friends are told when the room's order changes, or null when there is nothing to say. */
export function orderNews(before: Party | null, now: Party | null, clock: (seconds: number) => string): string | null {
  if (!before?.order.started || !now || before.order === now.order) return null
  const [was, is] = [before.order, now.order]
  if (is.waiting || was.waiting || (was.at === is.at && was.playing === is.playing)) return null
  const me = now.people.find((person) => person.id === now.myId)?.name
  if (!is.by || is.by === me) return null
  if (was.playing && !is.playing) return `${is.by} paused`
  if (!was.playing && is.playing && Math.abs(is.position - was.position) < 2) return `${is.by} went on`
  return `${is.by} went to ${clock(is.position)}`
}

export const refusals = {
  no: ['Not this time', 'Your friend did not let you in.'],
  ended: ['This party is over', 'Ask your friend for a new invite.'],
  full: ['Every seat is taken', 'A party has room for four.'],
  theirVersionIsOld: ['Your friend needs the newest ScoutVision', 'The two versions cannot talk to each other.'],
  myVersionIsOld: ['You need the newest ScoutVision', 'The two versions cannot talk to each other.'],
} satisfies Record<NonNullable<Party['why']>, [string, string]>
