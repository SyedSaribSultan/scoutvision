import { useAbout, useActions, useDialog } from '../hooks'
import { Icon } from './Icon'
import { IconButton } from './IconButton'
import { WhichFilm } from './WhichFilm'

/** Everything about one film: from its file at once, and its story when a source knows it. */
export function FilmPage() {
  const { closeAbout, open, askToStart, lookUp, askWhichFilm, readMore, showOnline } = useActions()
  const about = useAbout()
  const isAsking = useDialog()?.kind === 'which'
  if (!about) return null
  const { path, cover, title, line, tags, facts, story, source, missing, carriesOn, isBroken } = about
  const helps = { find: ['Look it up', lookUp], which: ['Which one is it?', askWhichFilm], online: ['What may go online', () => showOnline(true)], again: ['Try again', lookUp] } as const
  const help = missing?.button && helps[missing.button]
  return (
    <main className="start about" aria-label={title}>
      {cover && <img className="about-back" src={cover} alt="" draggable={false} />}
      <header className="top-bar">
        <nav className="path" aria-label="Where you are"><IconButton icon="chevron-left" label="Back to your films" onClick={closeAbout} /></nav>
      </header>
      <div className="about-page">
        <div className="about-words">
          <h1 className="about-title">{title}</h1>
          {line && <p>{line}</p>}
          {tags.length > 0 && <ul className="about-tags" aria-label="Picture and sound">{tags.map((tag) => <li key={tag} className="tag">{tag}</li>)}</ul>}
          {isBroken
            ? <p className="about-broken" role="alert"><Icon name="circle-alert" size={16} />The file could not be read. It may have been moved, or its drive is not connected.</p>
            : (
              <div className="button-row">
                <button type="button" className="button button-main" onClick={() => open(path)}>{carriesOn ? 'Carry on' : 'Play'}</button>
                {carriesOn && <button type="button" className="button" onClick={() => open(path, true)}>Play from the start</button>}
                <button type="button" className="button" onClick={() => askToStart(path, title)}>Watch together</button>
              </div>
            )}
          {story && <p className="about-story">{story}</p>}
          {!isBroken && missing && (
            <div className="about-missing">
              <p>{missing.text}</p>
              {help && <button type="button" className="button" onClick={help[1]}>{help[0]}</button>}
            </div>
          )}
          <dl className="about-facts">
            {facts.map(({ label, value }) => <div key={label}><dt>{label}</dt><dd>{value}</dd></div>)}
          </dl>
          {source && (
            <div className="button-row">
              <button type="button" className="button" onClick={readMore}>Read more on {source}</button>
              <button type="button" className="button" onClick={askWhichFilm}>{about.isEpisode ? 'Not this series?' : 'Not this film?'}</button>
            </div>
          )}
          {source === 'TMDB' && <p className="about-small">This product uses the TMDB API but is not endorsed or certified by TMDB.</p>}
        </div>
      </div>
      {isAsking && <WhichFilm words={about.name} isSeries={about.isEpisode} hasStory={!!source} />}
    </main>
  )
}
