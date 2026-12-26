import type { CSSProperties } from 'react'
import type { Cue, SubtitleLook, SubtitleSlot } from '../contract'
import { useSubtitles } from '../hooks'
import { isRightToLeft, textStyle } from '../looks'

const rows = { top: [7, 9], middle: [4, 6], bottom: [1, 3] } as const
const inRow = (cues: Cue[], [from, to]: readonly [number, number]) =>
  cues.filter(({ body }) => body.type === 'text' && body.align >= from && body.align <= to)

/** Draws the subtitles on the video picture, in the viewer's own look. */
export function SubtitleLayer() {
  const { box, pictures, text, look, isUrdu, secondBelow, beside, top, bottom, lowText } = useSubtitles()
  const row = (place: readonly [number, number], lowest = false) => {
    // The later of two overlapping lines goes on top, so the one being read stays where it is.
    const cues = (slot: SubtitleSlot) => (lowest ? inRow(text[slot], place).reverse() : inRow(text[slot], place))
    const slots: SubtitleSlot[] = secondBelow ? ['main', 'second'] : ['second', 'main']
    return slots.map((slot) => <Lines key={slot} cues={cues(slot)} slot={slot} look={look} style={textStyle(look, slot, box.height, isUrdu[slot])} />)
  }
  return (
    <div className="subtitles" data-beside={beside} style={{ left: box.left, top: box.top, width: box.width, height: box.height }}>
      {pictures.map(({ cue, src, ...place }, i) => <img key={`${cue.id} ${i}`} src={src} alt="" style={place} />)}
      <div className="subtitles-row" style={{ top }}>{row(rows.top)}</div>
      <div className="subtitles-row subtitles-middle">{row(rows.middle)}</div>
      <div className="subtitles-row" style={{ bottom }} ref={lowText}>{row(rows.bottom, true)}</div>
    </div>
  )
}

function Lines({ cues, slot, look, style: shape }: { cues: Cue[]; slot: SubtitleSlot; look: SubtitleLook; style: CSSProperties }) {
  return cues.map(({ id, body }) =>
    body.type === 'text' && (
      <p key={id} data-slot={slot} data-column={['right', 'left', 'centre'][body.align % 3]} dir={isRightToLeft(body.runs.map(({ text }) => text).join('')) ? 'rtl' : 'ltr'} style={shape}>
        {body.runs.map((run, i) => {
          const style = {
            fontWeight: run.bold ? 700 : undefined, fontStyle: run.italic ? 'italic' : undefined,
            textDecoration: run.underline ? 'underline' : undefined, color: (look.fileColors && run.color) || undefined,
          }
          return <span key={i} style={style}>{run.text}</span>
        })}
      </p>
    ))
}
