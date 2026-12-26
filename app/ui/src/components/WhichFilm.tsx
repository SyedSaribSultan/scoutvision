import { useState } from 'react'
import { useActions, useFilmSearch } from '../hooks'
import { Dialog, Field, Main, Other } from './Dialog'

/** Puts a wrong film right. The words can be changed, and "None of these" brings back a frame from the film. */
export function WhichFilm({ words: first, isSeries, hasStory }: { words: string; isSeries: boolean; hasStory: boolean }) {
  const { closeDialog, chooseFilm } = useActions()
  const [words, setWords] = useState(first)
  const { found, error, isLooking, search } = useFilmSearch(first, isSeries)
  const [chosen, setChosen] = useState(false)
  const choose = (id: string | null) => {
    setChosen(true)
    void chooseFilm(id).finally(() => setChosen(false))
  }
  return (
    <Dialog title={isSeries ? 'Which series is it?' : 'Which film is it?'} submit={() => search(words)} leave={closeDialog}
      buttons={<>
        <Main disabled={!words.trim() || isLooking || chosen}>Search</Main>
        {hasStory && <Other onClick={() => choose(null)}>None of these</Other>}
        <Other onClick={closeDialog}>Cancel</Other>
      </>}>
      <Field label="Title" value={words} change={setWords} autoFocus />
      <div className="which" aria-live="polite">
        {isLooking && <p>Looking …</p>}
        {error && <p className="dialog-error" role="alert">{error}</p>}
        {found && !found.length && <p>Nothing found. Try fewer words, or the title in English.</p>}
        {!!found?.length && (
          <ul className="which-list">
            {found.map(({ id, title, note }) => (
              <li key={id}>
                <button type="button" className="which-film" disabled={chosen} onClick={() => choose(id)}>
                  <span className="card-title" data-tip={title} data-may-shorten>{title}</span>
                  <span className="which-note">{note}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>
    </Dialog>
  )
}
