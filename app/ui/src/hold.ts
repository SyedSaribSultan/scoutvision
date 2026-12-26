// Tells a short press from a long one, for the mouse and the keyboard alike.
const long = 400

export interface Hold {
  press(): void
  /** True when it was a short press. */
  release(): boolean
}

/** `start` runs once the press is long, and says whether it did anything. If so, `end` runs when it is let go. */
export function createHold(start: () => boolean, end: () => void): Hold {
  let timer: ReturnType<typeof setTimeout> | undefined
  let state: 'up' | 'down' | 'long' = 'up'
  return {
    press() {
      if (state !== 'up') return
      state = 'down'
      timer = setTimeout(() => { if (start()) state = 'long' }, long)
    },
    release() {
      clearTimeout(timer)
      const was = state
      state = 'up'
      if (was === 'long') end()
      return was === 'down'
    },
  }
}
