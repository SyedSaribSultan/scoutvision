import type { Arriving, Sending } from '../contract'
import { useActions, useUi } from '../hooks'
import { arrivingState, onItsWay, sendingState } from '../sharing'

/** A row that is there only while something is. */
export function OnItsWay() {
  const share = useUi((ui) => ui.share)
  const { arriving, sending } = onItsWay(share)
  if (!arriving.length && !sending.length) return null
  return (
    <section className="shelf" aria-label="On its way">
      <header className="shelf-header way-header"><h1 className="way-title">On its way</h1></header>
      <ul className="way">
        {arriving.map((film) => <ArrivingCard key={film.id} film={film} />)}
        {sending.map((film) => <SendingCard key={`out-${film.id}`} film={film} />)}
      </ul>
    </section>
  )
}

function ArrivingCard({ film }: { film: Arriving }) {
  const { watchArriving, askForLink, pauseArriving, keepArriving, clearAway } = useActions()
  const rests = film.state === 'waiting' || film.state === 'paused' || film.state === 'noSpace' || film.state === 'ended'
  const button = (label: string, press: () => void) => <button type="button" className="button" onClick={press}>{label}</button>
  return (
    <li className="way-card">
      <h2 className="way-name" data-tip={film.title} data-may-shorten>{film.title}</h2>
      <span className="line" data-rests={rests}><span style={{ width: `${film.have * 100}%` }} /></span>
      <p className="way-state">{arrivingState(film)}</p>
      <div className="button-row">
        {(film.canStart || film.hasStart || film.state === 'whole') && film.state !== 'failed' && button('Watch now', () => watchArriving(film))}
        {film.state === 'paused' && button('Continue', () => pauseArriving(film.id, false))}
        {film.state === 'arriving' && button('Pause', () => pauseArriving(film.id, true))}
        {film.state === 'ended' && button('Paste another link', askForLink)}
        {film.state === 'whole' && button('Keep it', () => keepArriving(film.id))}
        {film.state !== 'arriving' && film.state !== 'checking' && button(film.state === 'whole' ? 'Clear it away' : 'Remove', () => clearAway(film.id))}
      </div>
    </li>
  )
}

function SendingCard({ film }: { film: Sending }) {
  const { pauseSending, stopSending } = useActions()
  return (
    <li className="way-card">
      <h2 className="way-name" data-tip={film.title} data-may-shorten>{film.title}, to your friends</h2>
      <p className="way-state">{sendingState(film)}</p>
      <div className="button-row">
        {film.state === 'paused' ? <button type="button" className="button" onClick={() => pauseSending(film.id, false)}>Continue</button>
          : film.state !== 'changed' && <button type="button" className="button" onClick={() => pauseSending(film.id, true)}>Pause</button>}
        <button type="button" className="button" onClick={() => stopSending(film.id)}>Stop sending</button>
      </div>
    </li>
  )
}
