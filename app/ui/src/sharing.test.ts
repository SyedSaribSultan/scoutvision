import { expect, test } from 'vitest'
import type { Arriving, Party, Person } from './contract'
import { shares } from './pretend/sharing'
import { about, arrivingState, asking, lineSpeed, notReady, onItsWay, orderNews, personState, sizeName, together } from './sharing'

test('sizes and times are said the way a person says them', () => {
  expect([8.5e9, 8e9, 640e6, 120.4e9, 3].map(sizeName)).toEqual(['8.5 GB', '8 GB', '640 MB', '120 GB', '1 MB'])
  expect([0, 18, 54, 60, 720, 3570, 3600, 8700, 7190].map(about))
    .toEqual(['5 seconds', '20 seconds', '55 seconds', '1 minute', '12 minutes', '1 hour', '1 hour', '2 hours 25 minutes', '2 hours'])
  expect([[], ['Ali'], ['Ali', 'Sara'], ['Ali', 'Sara', 'Omar']].map(together)).toEqual(['', 'Ali', 'Ali and Sara', 'Ali, Sara and Omar'])
})

test('a film says how fast a line it needs, with room to spare', () => {
  expect([lineSpeed(8.5e9, 7200), lineSpeed(52e9, 9960), lineSpeed(1e6, 7200)]).toEqual(['14 Mbps', '59 Mbps', '1 Mbps'])
})

test('a friend who still chooses or waits for a yes is not ready', () => {
  expect(notReady(shares.invite.party!).map(({ name }) => name)).toEqual(['Ali'])
  expect(notReady(shares.ask.party!)).toHaveLength(3)
  expect(notReady(shares.party.party!)).toHaveLength(0)
})

test('only the host is asked', () => {
  expect(asking(shares.ask.party!)).toHaveLength(3)
  expect(asking({ ...shares.ask.party!, isHost: false })).toHaveLength(0)
})

test('a share never rounds up to a whole film', () => {
  const person: Person = { id: 'a', name: 'Ali', state: 'getting', wants: 'watch', have: 0.999 }
  expect(personState(person)).toBe('Getting the film, 99 %')
  expect(arrivingState({ ...shares['on-its-way'].arriving[2], have: 0.999 } as Arriving)).toBe('Paused at 99 %')
})

test('what is finished leaves the row "On its way"', () => {
  const film = shares['guest-room'].arriving[0]!
  const share = { ...shares.none, arriving: [film, { ...film, state: 'inLibrary' } as Arriving], sending: [{ id: 'a', title: 'A', state: 'done' as const }] }
  expect(onItsWay(share)).toEqual({ arriving: [film], sending: [] })
  expect(onItsWay(null)).toEqual({ arriving: [], sending: [] })
})

test('news about what somebody else did, and none about oneself', () => {
  const clock = (seconds: number) => `${seconds} s`
  const now = shares['guest-party'].party!
  const then = (order: Partial<Party['order']>): Party => ({ ...now, order: { ...now.order, at: now.order.at + 1, ...order } })
  expect(orderNews(now, then({ playing: false, position: 1 }), clock)).toBe('Sarib paused')
  expect(orderNews(then({ playing: false }), now, clock)).toBe('Sarib went on')
  expect(orderNews(now, then({ position: 900 }), clock)).toBe('Sarib went to 900 s')
  expect(orderNews(now, then({ playing: false, by: 'Ali' }), clock)).toBeNull()
  expect(orderNews(now, then({ playing: false, waiting: 'sara' }), clock)).toBeNull()
  expect(orderNews(null, now, clock)).toBeNull()
})
