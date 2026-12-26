// Small panels with one line and what can be done about it. Each goes away by itself.
import type { ReactNode } from 'react'
import { clock } from '../format'
import { useActions, useUi } from '../hooks'
import { fadeFrom } from '../sleep'

function Pill({ kind, text, children }: { kind: string; text: string; children: ReactNode }) {
  return (
    <div className="pill" data-kind={kind} data-solid role="status">
      <span className="pill-text">{text}</span>
      {children}
    </div>
  )
}

/** After a skip back with subtitles off. */
export function BriefPill() {
  const { keepSubtitles } = useActions()
  const brief = useUi((ui) => (ui.controls && !ui.menu && ui.sleepLeft === null ? ui.brief : null))
  return brief && <Pill kind="brief" text={`Subtitles until ${clock(brief.until)}`}><button type="button" className="button" onClick={keepSubtitles}>Keep them on</button></Pill>
}

/** The last minute before the film stops by itself. The picture darkens as the sound fades. */
export function LastMinute() {
  const { keepWatching, sleepLater } = useActions()
  const left = useUi((ui) => ui.sleepLeft)
  if (left === null) return null
  return (
    <>
      <div className="last-minute" style={{ opacity: (1 - left / fadeFrom) * 0.7 }} />
      <Pill kind="sleep" text={`Stops in ${left} ${left === 1 ? 'second' : 'seconds'}`}>
        <button type="button" className="button" onClick={keepWatching}>Keep watching</button>
        <button type="button" className="button" onClick={() => sleepLater(15)}>15 more minutes</button>
      </Pill>
    </>
  )
}

/** On the start screen, after the cross on a card. */
export function TakenOffPill() {
  const { putBack } = useActions()
  const film = useUi((ui) => ui.takenOff)
  return film && <Pill kind="taken" text={`${film.title} is off this row. Your place is kept.`}><button type="button" className="button" onClick={putBack}>Put it back</button></Pill>
}
