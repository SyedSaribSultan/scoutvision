import type { ReactNode } from 'react'
import { useActions, useWindowButtonsRegion, useUi } from '../hooks'

const glyphs = {
  minimise: <path d="M0 5.5h10" />,
  maximise: <rect x="0.5" y="0.5" width="9" height="9" rx="1" />,
  restore: <><rect x="0.5" y="2.5" width="7" height="7" rx="1" /><path d="M2.5 2.5v-1a1 1 0 0 1 1-1h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1h-1" /></>,
  close: <path d="m0.5 0.5 9 9m0-9-9 9" />,
} satisfies Record<string, ReactNode>

/** Minimise, maximise and close, for Windows and Linux. On a Mac the system draws its own. */
export function WindowButtons() {
  const { pressWindowButton } = useActions()
  const maximized = useUi((ui) => ui.maximized)
  const button = (name: 'minimize' | 'maximize' | 'close', label: string, glyph: keyof typeof glyphs) => (
    <button type="button" className="window-button" data-button={name} aria-label={label} tabIndex={-1} onClick={() => pressWindowButton(name)}>
      <svg width={10} height={10} viewBox="0 0 10 10" fill="none" stroke="currentColor" aria-hidden>{glyphs[glyph]}</svg>
    </button>
  )
  return (
    <div className="window-buttons" {...useWindowButtonsRegion()}>
      {button('minimize', 'Minimise', 'minimise')}
      {maximized ? button('maximize', 'Restore', 'restore') : button('maximize', 'Maximise', 'maximise')}
      {button('close', 'Close', 'close')}
    </div>
  )
}
