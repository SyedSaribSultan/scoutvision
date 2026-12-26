import { fastest } from '../actions'
import { speedName } from '../format'
import { useUi } from '../hooks'

/** Says what a key press did, for a moment. While something is held down, what it does. */
export function Notice() {
  const notice = useUi((ui) => (ui.fast ? `${speedName(fastest)} speed` : ui.notice))
  return notice && <div className="notice" role="status">{notice}</div>
}
