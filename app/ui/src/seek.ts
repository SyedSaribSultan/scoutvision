// Turns a stream of wished-for positions into seeks the engine can keep up with:
// quick ones now and then while moving, one exact one at the end.
export interface Seeker {
  /** Still moving. */
  move(position: number): void
  /** Arrived: one exact seek, and nothing after it. */
  finish(position: number): void
  /** Like `move`, but arrives by itself after a short rest. For a key held down. */
  glide(position: number): void
}

export function createSeeker(seek: (position: number, exact: boolean) => void, every = 120, rest = 200): Seeker {
  let lastAt = -Infinity
  let waiting: number | null = null
  let moveTimer: ReturnType<typeof setTimeout> | undefined
  let restTimer: ReturnType<typeof setTimeout> | undefined

  const quick = (position: number) => {
    lastAt = performance.now()
    waiting = null
    seek(position, false)
  }
  const move = (position: number) => {
    const wait = lastAt + every - performance.now()
    if (waiting === null && wait <= 0) return quick(position)
    if (waiting === null) moveTimer = setTimeout(() => quick(waiting!), wait)
    waiting = position
  }
  const finish = (position: number) => {
    clearTimeout(moveTimer)
    clearTimeout(restTimer)
    waiting = null
    lastAt = -Infinity
    seek(position, true)
  }
  return {
    move,
    finish,
    glide(position) {
      clearTimeout(restTimer)
      move(position)
      restTimer = setTimeout(() => finish(position), rest)
    },
  }
}
