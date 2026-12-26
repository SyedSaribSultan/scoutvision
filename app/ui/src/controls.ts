// Decides when the controls and the mouse pointer are shown.
import type { PlayerState, Store } from './store'
import type { Ui } from './ui'

/** Reasons that come from the pointer and the keyboard focus. The others are read from the stores. */
export type Hold = 'pointer' | 'focus'

export interface Controls {
  /** The mouse moved, or a key did something worth showing. */
  wake(): void
  hold(reason: Hold, on: boolean): void
  stop(): void
}

export function createControls(player: Store<PlayerState>, ui: Store<Ui>, hideAfter = 2500): Controls {
  const holds = new Set<Hold>()
  let wokenAt = performance.now()
  let wasHeld = true
  let timer: ReturnType<typeof setTimeout> | undefined

  const held = () => {
    const { state } = player.get()
    const { menu, scrub } = ui.get()
    // A short wait for data or a seek is still "playing" to the person watching.
    const running = state === 'playing' || state === 'waiting' || state === 'seeking'
    return !running || holds.size > 0 || menu !== null || scrub !== null
  }

  const update = () => {
    const now = performance.now()
    const isHeld = held()
    // The full time starts when the last reason to stay is gone.
    if (wasHeld && !isHeld) wokenAt = now
    wasHeld = isHeld
    clearTimeout(timer)
    timer = undefined
    const left = wokenAt + hideAfter - now
    if (!isHeld && left > 0) timer = setTimeout(update, left)
    ui.set({ controls: isHeld || left > 0 })
  }

  // Position ticks arrive all the time and change nothing here.
  let seen = held()
  const check = () => {
    if (held() !== seen) {
      seen = held()
      update()
    }
  }
  const stops = [player.subscribe(check), ui.subscribe(check)]
  update()

  return {
    wake() {
      wokenAt = performance.now()
      // A running timer notices the later time by itself, so a mouse move costs nothing.
      if (timer === undefined || !ui.get().controls) update()
    },
    hold(reason, on) {
      if (on === holds.has(reason)) return
      if (on) holds.add(reason)
      else holds.delete(reason)
      check()
    },
    stop() {
      clearTimeout(timer)
      for (const stop of stops) stop()
    },
  }
}
