// Stops the film by itself: at its end, after two episodes, or at a time, with the sound fading over the last minute.
import type { Command } from './contract'
import { filmOpen, type Player, type Store } from './store'
import type { Sleep, Ui } from './ui'

/** Seconds over which the sound fades. */
export const fadeFrom = 60

export interface SleepTimer {
  set(sleep: Sleep | null): void
  /** The film is over. True when nothing should follow it. */
  filmEnded(): boolean
  stop(): void
}

export function createSleep(player: Player, ui: Store<Ui>, send: (command: Command) => void): SleepTimer {
  let timer: ReturnType<typeof setInterval> | undefined
  let isFaded = false

  const loud = () => {
    if (isFaded) send({ type: 'fade', level: 1 })
    isFaded = false
  }
  const clear = () => {
    clearInterval(timer)
    ui.set({ sleep: null, sleepLeft: null })
  }

  function tick() {
    const { sleep } = ui.get()
    if (sleep?.kind !== 'time') return
    // By the clock, so a computer that slept meanwhile does not count on from where it was.
    const left = Math.ceil((sleep.at - Date.now()) / 1000)
    const { state } = player.get()
    if (left <= 0) {
      clear()
      if (filmOpen(player.get()) && state !== 'paused' && state !== 'ended') send({ type: 'pause' })
      return loud()
    }
    const isLast = left <= fadeFrom && filmOpen(player.get()) && state !== 'ended'
    ui.set({ sleepLeft: isLast ? left : null })
    if (!isLast) return
    isFaded = true
    send({ type: 'fade', level: left / fadeFrom })
  }

  return {
    set(sleep) {
      clear()
      loud()
      ui.set({ sleep })
      if (sleep?.kind === 'time') timer = setInterval(tick, 1000)
    },
    filmEnded() {
      const { sleep } = ui.get()
      if (sleep?.kind === 'episodes' && sleep.left > 1) {
        ui.set({ sleep: { ...sleep, left: sleep.left - 1 } })
        return false
      }
      if (!sleep || sleep.kind === 'time') return false
      clear()
      return true
    },
    stop: () => clearInterval(timer),
  }
}
