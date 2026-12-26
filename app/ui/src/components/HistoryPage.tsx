import { useEffect, useState } from 'react'
import { useActions, useHistory } from '../hooks'
import { Icon } from './Icon'

/** Every evening, newest first. Kept on this computer only. */
export function HistoryPage() {
  const { open } = useActions()
  const history = useHistory()
  if (!history) return null
  return (
    <section className="shelf">
      <header className="shelf-header">
        <h1 className="shelf-title">History</h1>
        {history.length > 0 && <ClearButton />}
      </header>
      {!history.length && <p className="history-note">Nothing yet. What you watch shows up here, on this computer only.</p>}
      {history.map(({ name, films }) => (
        <section key={films[0]!.key} className="evening">
          <h2 className="evening-name">{name}</h2>
          <ul>
            {films.map(({ key, film, still, note }) => (
              <li key={key}>
                <button type="button" className="history-row card-open" onClick={() => open(film.path)}>
                  <span className="history-still">{still ? <img src={still} alt="" draggable={false} loading="lazy" /> : <Icon name="film" />}</span>
                  <span className="history-text">
                    <span className="card-title" data-tip={film.title} data-may-shorten>{film.title}</span>
                    <span className="history-note">{note}</span>
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </section>
      ))}
    </section>
  )
}

/** Clearing cannot be undone, so it takes a second press. */
function ClearButton() {
  const { clearHistory } = useActions()
  const [asked, setAsked] = useState(false)
  useEffect(() => {
    if (!asked) return
    const timer = setTimeout(() => setAsked(false), 4000)
    return () => clearTimeout(timer)
  }, [asked])
  return <button type="button" className="button" onClick={() => (asked ? void clearHistory() : setAsked(true))}>{asked ? 'Press again to clear' : 'Clear all'}</button>
}
