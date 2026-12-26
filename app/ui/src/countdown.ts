// Counts whole seconds down to zero, then acts once.
export interface Countdown { start(seconds: number): void; cancel(): void }

export function createCountdown(show: (left: number | null) => void, act: () => void): Countdown {
  let timer: ReturnType<typeof setInterval> | undefined
  const cancel = () => {
    clearInterval(timer)
    show(null)
  }
  return {
    cancel,
    start(seconds) {
      clearInterval(timer)
      let left = seconds
      show(left)
      timer = setInterval(() => {
        left -= 1
        if (left > 0) return show(left)
        cancel()
        act()
      }, 1000)
    },
  }
}
