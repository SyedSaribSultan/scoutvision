// Small pictures for the timeline. One is made at a time, and only for where the pointer is by then.
import type { Client } from './client'
import { createStore, type Store } from './store'

export interface Preview { src: string | null; /** A picture is on its way, and the last one is too old to stand in. */ waiting: boolean }
export interface Previews {
  shown: Store<Preview>
  want(seconds: number, duration: number): void
  /** For a new film, and at the end. */
  clear(): void
}

/** How long the last picture may stand in for the next, in milliseconds. */
const standIn = 200
/** After this many failures in a row the film has no pictures to give. */
const enough = 3

export function createPreviews(client: Pick<Client, 'preview'>): Previews {
  const shown = createStore<Preview>({ src: null, waiting: false })
  let made = new Map<number, string>()
  let wanted: number | null = null
  let step = 2
  let busy = false
  let failures = 0
  let timer: ReturnType<typeof setTimeout> | undefined

  const show = (src: string | null, waiting = false) => {
    clearTimeout(timer)
    shown.set({ src, waiting })
  }

  async function make() {
    if (busy || wanted === null) return
    busy = true
    const [place, mine] = [wanted, made]
    try {
      const src = await client.preview(place * step)
      if (mine === made) mine.set(place, src)
      else URL.revokeObjectURL(src)
      failures = 0
    } catch (error) {
      if (mine === made) failures += 1
      console.error('No picture for the timeline', error)
    }
    busy = false
    if (wanted === null) return
    const ready = made.get(wanted)
    if (ready) return show(ready)
    if (failures >= enough || (mine === made && wanted === place)) return show(null)
    void make()
  }

  return {
    shown,
    want(seconds, duration) {
      // Neighbouring pixels share a picture, so a long film needs no more of them than a short one.
      step = Math.max(2, duration / 300)
      const place = Math.floor(seconds / step)
      if (place === wanted) return
      wanted = place
      const ready = made.get(place)
      if (ready) return show(ready)
      if (failures >= enough) return show(null)
      if (!shown.get().src) show(null, true)
      else {
        clearTimeout(timer)
        timer = setTimeout(() => show(null, true), standIn)
      }
      void make()
    },
    clear() {
      for (const src of made.values()) URL.revokeObjectURL(src)
      made = new Map()
      wanted = null
      failures = 0
      show(null)
    },
  }
}
