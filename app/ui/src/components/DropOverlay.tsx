import type { DropKind } from '../files'
import { useUi } from '../hooks'

const words: Record<DropKind, string> = {
  film: 'Let go to play',
  subtitle: 'Let go to add these subtitles',
  subtitleWithoutFilm: 'Open a film first, then drop its subtitles',
  torrent: 'Let go to see what is in this torrent',
  other: 'This is not a film or a subtitle file',
}

export function DropOverlay() {
  const drop = useUi((ui) => ui.drop)
  if (!drop) return null
  return (
    <div className="moment moment-drop" role="status" data-kind={drop.kind}>
      <p className="moment-title">{words[drop.kind]}</p>
      <p className="moment-name">{drop.name}</p>
    </div>
  )
}
