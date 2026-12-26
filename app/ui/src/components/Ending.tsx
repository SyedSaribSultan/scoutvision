import { useActions, useEnding, useParty } from '../hooks'
import { others, together } from '../sharing'

/** What comes after the film: the next episode with its countdown, or "The end". */
export function Ending() {
  const { leaveParty } = useActions()
  const party = useParty()
  const { show, next, heading, playNext, notNow, watchAgain, back } = useEnding()
  if (show === 'next' && next && !party) {
    return (
      <section className="next-episode" data-solid aria-label="Next episode">
        <p className="next-heading">{heading}</p>
        <h2 className="next-title">{next.title}</h2>
        {next.subtitle && <p className="next-subtitle">{next.subtitle}</p>}
        <div className="button-row">
          <button type="button" className="button button-main" onClick={playNext}>Play now</button>
          <button type="button" className="button" onClick={notNow}>Not now</button>
        </div>
      </section>
    )
  }
  if (show && party) {
    const here = others(party).filter(({ state }) => state === 'ready' || state === 'getting')
    return (
      <section className="moment moment-end" aria-label="The end">
        <h2 className="moment-title">That was {party.film?.title}</h2>
        <p className="moment-text">{here.length ? `You${here.length > 1 ? ', ' : ' and '}${together(here.map(({ name }) => name))} are still here.` : 'Everyone else has left.'}</p>
        <div className="button-row">
          <button type="button" className="button button-main" onClick={leaveParty}>{party.isHost ? 'End the party' : 'Leave'}</button>
        </div>
      </section>
    )
  }
  if (show === 'end') {
    return (
      <section className="moment moment-end" aria-label="The end">
        <h2 className="moment-title">The end</h2>
        <div className="button-row">
          <button type="button" className="button button-main" onClick={back}>Back to your films</button>
          <button type="button" className="button" onClick={watchAgain}>Watch again</button>
        </div>
      </section>
    )
  }
  return null
}
