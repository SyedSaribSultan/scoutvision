import { useCentredOn, useTimeline } from '../hooks'
import type { Preview } from '../previews'
import { Icon } from './Icon'

const percent = (fraction: number) => `${fraction * 100}%`

export function Timeline() {
  const { position, dragging, stretches, pointer, slider } = useTimeline()
  return (
    <div className="timeline" data-dragging={dragging} {...slider}>
      {stretches.map(({ from, size, played, here }) => (
        <span key={from} className="stretch" style={{ left: percent(from), width: percent(size) }}>
          <span className="stretch-line">
            {here.map(([from, to]) => <span key={from} className="stretch-buffered" style={{ left: percent(from), width: percent(to - from) }} />)}
            <span className="stretch-played" style={{ width: percent(played) }} />
          </span>
        </span>
      ))}
      <span className="knob" style={{ left: percent(position) }} />
      {pointer && <Tip {...pointer} />}
    </div>
  )
}

function Tip({ at, time, chapter, picture }: { at: number; time: string; chapter: string | null; picture: Preview }) {
  return (
    <div className="tip" ref={useCentredOn(at)}>
      {(picture.src || picture.waiting) && (
        <span className="tip-picture">{picture.src ? <img src={picture.src} alt="" /> : <span className="spinner"><Icon name="loader-circle" /></span>}</span>
      )}
      {chapter && <span className="tip-chapter">{chapter}</span>}
      <span className="tip-time">{time}</span>
    </div>
  )
}
