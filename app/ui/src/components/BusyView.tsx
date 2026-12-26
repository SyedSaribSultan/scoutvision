import { useArrivingFilm, useBusy } from '../hooks'
import { Icon } from './Icon'

/** While a film opens, and a spinner alone over the last picture while the disk is slow. */
export function BusyView() {
  const busy = useBusy()
  const arrives = useArrivingFilm() !== undefined
  if (!busy) return null
  return (
    <div className="moment moment-busy" role="status" data-busy={busy} aria-label={busy === 'opening' ? undefined : 'Catching up'}>
      <span className="spinner"><Icon name="loader-circle" size={28} /></span>
      {busy === 'opening' && <p className="moment-text">Opening</p>}
      {busy === 'catchingUp' && arrives && <p className="moment-text">Getting this part</p>}
    </div>
  )
}
