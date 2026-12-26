// Parties and films on their way that are not there, for looking at every state in a browser.
import type { Arriving, FilmCard, Found, Link, Party, Person, Sending, Share } from '../contract'
import { films } from './films'

const { film: salt, duration } = films.salt
const card: FilmCard = { id: salt.id, title: salt.title, subtitle: salt.subtitle, file: 'Salt.Country.2021.2160p.mkv', size: 8.5e9, duration }
const invite = 'scoutvision party B3ZR NF40 PJZ7 8S23 NZZ5 HDCW WZA5 F65F JT2J 2BR9 M417 3HNS E67Y 7R16 86FP VE8A XYY2 MN6G G39A WE0'

const person = (name: string, state: Person['state'], wants: Person['wants'], have = 0): Person => ({ id: name.toLowerCase(), name, state, wants, have })
const sarib = person('Sarib', 'ready', 'nothing', 1)
const ali = (state: Person['state'], have = 0) => person('Ali', state, 'watch', have)
const sara = (state: Person['state'], have = 0) => person('Sara', state, 'watch', have)
const omar = (state: Person['state']) => person('Omar', state, 'nothing', 1)

const waiting: Party['order'] = { started: false, playing: false, position: 0, at: 0, by: '', waiting: null }
const running: Party['order'] = { started: true, playing: true, position: 0, at: 0, by: 'Sarib', waiting: null }
const said = [
  { from: 'ali', name: 'Ali', text: 'That sky is unreal' }, { from: 'sara', name: 'Sara', text: 'Wait, is that the same man from the start?' },
  { from: 'sarib', name: 'Sarib', text: 'Yes. Say nothing, Omar' }, { from: 'omar', name: 'Omar', text: 'I said nothing' },
]

const host = (people: Person[], more: Partial<Party> = {}): Party =>
  ({ isHost: true, invite, myId: 'sarib', hostName: 'Sarib', film: card, stage: 'in', people: [sarib, ...people], order: waiting, startsIn: 0, said: [], ...more })
const guest = (more: Partial<Party> = {}): Party => ({ ...host([ali('ready', 0.2), sara('getting', 0.02)]), isHost: false, myId: 'ali', ...more })

const arriving = (more: Partial<Arriving>): Arriving => ({
  id: salt.id, title: salt.title, subtitle: salt.subtitle, kind: 'friend', from: 'Sarib', size: 8.5e9, duration, have: 0.62, keep: true, canStart: true, hasStart: true, startsIn: 0, spans: [[0, 0.58], [0.71, 0.74], [0.99, 1]], state: 'arriving', secondsLeft: 720, ...more,
} as Arriving)
const needed: Sending = { id: salt.id, title: salt.title, state: 'needed', secondsLeft: 1080 }

const share = (party: Party | null, more: Partial<Share> = {}): Share => ({ party, arriving: [], sending: [], mine: null, quality: null, link: null, linkPicture: null, ...more })

const quality = (more: Partial<NonNullable<Share['quality']>> = {}): Share['quality'] =>
  ({ id: salt.id, chosen: 'automatic', lines: 1080, isFull: false, best: 1080, canStart: true, spans: [[0, 0.5]], ...more })
const watching = guest({ order: running, people: [sarib, ali('ready', 0.6)] })

const found = (more: Partial<Found> = {}): Link => ({
  stage: 'found', id: salt.id, title: salt.title, subtitle: salt.subtitle, from: 'archive.org', duration, room: 2.1e11, subtitles: 0, others: 0,
  films: [{ index: 0, name: 'Salt.Country.2021.2160p.mkv', size: 8.4e9, chosen: true }], ...more,
})
const episodes = Array.from({ length: 12 }, (_, at) => ({ index: at, name: `Northbound.S01E${String(at + 1).padStart(2, '0')}.1080p.WEB.mkv`, size: 1.6e9 + at * 4e7, chosen: true }))
const torrent = found({ from: null, duration: 0, subtitles: 1, others: 3 })
const coming = (more: Partial<Arriving>) => share(null, { arriving: [arriving({ kind: 'web', from: 'archive.org', canStart: false, hasStart: false, ...more })] })

export const shares = {
  'link-reading': share(null, { link: { stage: 'looking', torrent: false, seconds: 1 } }),
  'link-looking': share(null, { link: { stage: 'looking', torrent: true, seconds: 5 } }),
  'link-still-looking': share(null, { link: { stage: 'looking', torrent: true, seconds: 90 } }),
  'link-found': share(null, { link: found(), linkPicture: films.salt.picture }),
  'link-found-early': share(null, { link: found({ duration: 0 }) }),
  'link-no-room': share(null, { link: found({ room: 4e9 }) }),
  'torrent-one': share(null, { link: torrent }),
  'torrent-several': share(null, { link: found({ from: null, duration: 0, title: 'Northbound', subtitle: '12 films', films: episodes, subtitles: 12, others: 4 }) }),
  'torrent-no-room': share(null, { link: found({ from: null, duration: 0, title: 'Northbound', subtitle: '12 films', films: episodes, room: 9e9 }) }),
  'link-page': share(null, { link: { stage: 'failed', why: 'webPage' } }),
  'link-ended': share(null, { link: { stage: 'failed', why: 'ended' } }),
  'link-starts': coming({ have: 0.01, startsIn: 20, secondsLeft: 900 } as Partial<Arriving>),
  'link-slow': coming({ have: 0.2, hasStart: true, startsIn: 360, secondsLeft: 9000 } as Partial<Arriving>),
  'link-nobody': coming({ kind: 'torrent', from: '', state: 'waiting', have: 0, startsIn: null }),
  'links-on-their-way': share(null, { arriving: [
    arriving({ kind: 'web', from: 'archive.org', hasStart: true, canStart: false }), arriving({ id: 'l', kind: 'web', from: 'archive.org', title: 'Low Tide', state: 'ended', canStart: false, hasStart: false, have: 0.34 }),
    arriving({ id: 't', kind: 'torrent', from: '', title: 'Northbound', state: 'waiting', canStart: false, hasStart: false, have: 0.43 }),
  ] }),
  none: share(null),
  'invite-wait': share(host([], { invite: null, stage: 'opening', done: 0.4 })),
  invite: share(host([person('Ali', 'choosing', 'nothing')])),
  ask: share(host([ali('asking'), sara('asking'), omar('asking')])),
  sending: share(host([ali('ready', 0.46), sara('ready', 0.44), omar('ready')]), { sending: [needed] }),
  room: share(host([ali('ready', 0.2), sara('getting', 0.02), omar('ready')]), { sending: [needed] }),
  party: share(host([ali('ready', 0.6), sara('ready', 0.5), omar('ready')], { order: running, said }), { sending: [needed] }),
  'party-paused': share(host([ali('ready', 0.6), sara('ready', 0.5)], { order: { ...running, playing: false, by: 'Ali' }, said })),
  'party-waiting': share(host([ali('ready', 0.6), sara('ready', 0.5)], { order: { ...running, playing: false, by: 'Sara', waiting: 'sara' } })),
  'party-asks': share(host([ali('ready', 0.6), omar('asking')], { order: running })),
  'guest-looking': share(guest({ stage: 'opening', done: 0, film: null, people: [] })),
  'guest-same': share(guest({ stage: 'choosing', people: [] }), { mine: salt.path }),
  'guest-choose': share(guest({ stage: 'choosing', people: [] })),
  'guest-asked': share(guest({ stage: 'asked', people: [] })),
  'guest-start': share(guest({ people: [sarib, ali('getting', 0.01), sara('ready', 0.2)] }), { arriving: [arriving({ have: 0.01, canStart: false, startsIn: 20, secondsLeft: null, spans: [[0, 0.01]] })] }),
  'guest-start-quality': share(guest({ people: [sarib, ali('getting', 0), sara('ready', 0.2)] }), { arriving: [arriving({ have: 0, canStart: false, startsIn: null, secondsLeft: null, spans: [] })], quality: quality({ lines: null, canStart: false, spans: [] }) }),
  'guest-room': share(guest(), { arriving: [arriving({})] }),
  'guest-party': share(guest({ order: running, said, people: [sarib, ali('ready', 0.6), sara('away', 0.5)] }), { arriving: [arriving({})] }),
  'guest-automatic': share(watching, { arriving: [arriving({})], quality: quality() }),
  'guest-full': share(watching, { arriving: [arriving({})], quality: quality({ isFull: true, lines: null }) }),
  'guest-save-data': share(watching, { arriving: [arriving({ have: 0.02, spans: [[0, 0.02]] })], quality: quality({ chosen: 'saveData', lines: 360 }) }),
  'guest-alone': share(guest({ order: running, stage: 'hostAway' }), { arriving: [arriving({})] }),
  'guest-refused': share(guest({ stage: 'refused', why: 'no', people: [] })),
  'guest-ended': share(guest({ stage: 'ended' })),
  'guest-failed': share(guest({ stage: 'failed', message: 'The film could not be fetched', people: [] })),
  'on-its-way': share(null, {
    arriving: [
      arriving({}), arriving({ id: 'low', title: 'Low Tide', state: 'waiting', canStart: false, have: 0.34 }), arriving({ id: 'n5', title: 'Northbound, episode 5', state: 'paused', canStart: false, have: 0.43 }),
      arriving({ id: 'h', title: 'Harbour Lights', state: 'noSpace', needs: 8.5e9, free: 3e9, canStart: false, have: 0 }),
    ],
    sending: [{ ...needed, id: 'orchard', title: 'The Glass Orchard' }],
  }),
  keep: share(null, { arriving: [arriving({ state: 'whole', keep: false, have: 1, spans: [[0, 1]] })] }),
} satisfies Record<string, Share>
export type ShareName = keyof typeof shares
export const pretendInvite = invite
