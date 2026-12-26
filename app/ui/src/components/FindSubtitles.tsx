// The page of the subtitles menu that looks for subtitles on the web.
import type { CSSProperties } from 'react'
import { foundName, foundNote, languageList, sourceNames, subtitleTroubles, useFindSubtitles } from '../findSubtitles'
import { useActions } from '../hooks'
import { Icon } from './Icon'

export function FindSubtitlesPage() {
  const { answer, taking, languages, look, take, switchOn } = useFindSubtitles()
  const { openSubtitleKey, openSubtitleSource, pickSubtitle } = useActions()
  if (!answer) return <p className="menu-text find-title" role="status">Looking for subtitles in {languageList(languages, 'and')}</p>

  if (answer.trouble) {
    const [title, text, button] = subtitleTroubles[answer.trouble]
    const [label, press] = button === 'switch' ? ['Switch it on', switchOn] : button === 'key' ? ['Open the file', openSubtitleKey] : [answer.found.length ? 'Back to the list' : 'Try again', look]
    return <Nothing title={title} text={text} label={button && label} press={press} />
  }
  const { found, source } = answer
  if (!found.length) {
    return <Nothing title={`Nothing found in ${languageList(languages, 'or')}.`} text="If you have a subtitle file, you can add it yourself." label="Add a subtitle file" press={pickSubtitle} />
  }
  return (
    <>
      <ul className="menu-list find-list" aria-label="Subtitles found" style={{ '--rows': found.length } as CSSProperties}>
        {found.map((one) => (
          <li key={one.id}>
            <button type="button" className="menu-row find-row" disabled={taking !== null && taking !== one.id} aria-busy={taking === one.id} onClick={() => void (taking ?? take(one))}>
              <span className="find-words">
                <span className="menu-label">{foundName(one)}</span>
                <span className="find-note" data-tip={foundNote(one)} data-may-shorten>{taking === one.id ? 'Getting it' : foundNote(one)}</span>
              </span>
              {taking === one.id && <span className="spinner"><Icon name="loader-circle" size={16} /></span>}
            </button>
          </li>
        ))}
      </ul>
      {source && (
        <p className="menu-text find-source">
          Subtitles provided by <button type="button" className="find-link" onClick={() => openSubtitleSource(source)}>{sourceNames[source]}</button>
        </p>
      )}
    </>
  )
}

function Nothing({ title, text, label, press }: { title: string; text: string; label: string | null; press(): unknown }) {
  return (
    <div role="status">
      <p className="menu-text find-title">{title}</p>
      <p className="menu-text">{text}</p>
      {label && <button type="button" className="button menu-button" onClick={() => void press()}>{label}</button>}
    </div>
  )
}
