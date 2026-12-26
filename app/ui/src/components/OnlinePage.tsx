import { type ReactNode, useState } from 'react'
import type { Settings } from '../contract'
import { useActions, useDetailsKey, useUi } from '../hooks'
import { IconButton } from './IconButton'

/** Each thing the app may ask the internet for, and what is learned about the viewer by that. */
export function OnlinePage() {
  const { showOnline, aboutTorrents } = useActions()
  return (
    <main className="start">
      <header className="top-bar">
        <nav className="path" aria-label="Where you are"><IconButton icon="chevron-left" label="Back to your films" onClick={() => showOnline(false)} /></nav>
      </header>
      <div className="start-page">
        <section className="online">
          <h1 className="shelf-title">What may go online</h1>
          <OnlineSwitch setting="onlineDetails" title="Stories and cast">
            From Wikipedia and TVmaze. They learn the title and year of a film, or the name of a series. A video without a year or an episode number is only looked up when you ask.
          </OnlineSwitch>
          <DetailsKey />
          <OnlineSwitch setting="onlineSubtitles" title="Missing subtitles">
            From Subvault and OpenSubtitles, only when you look for some. They learn which film or episode it is, and OpenSubtitles also a fingerprint of the file.
          </OnlineSwitch>
          <div className="online-row">
            <div>
              <h2>Friends</h2>
              <p>Only when you start or join a party. A free service helps computers find each other. It never sees a film or its name.</p>
            </div>
          </div>
          <div className="online-row">
            <div>
              <h2>Links and torrents</h2>
              <p>Only for links you add yourself. People sharing the same torrent can see your internet address.</p>
            </div>
            <button type="button" className="button" onClick={aboutTorrents}>About torrents</button>
          </div>
          <p>Everything else stays on this computer.</p>
        </section>
      </div>
    </main>
  )
}

function OnlineSwitch({ setting, title, children }: { setting: 'onlineDetails' | 'onlineSubtitles'; title: string; children: ReactNode }) {
  const { changeSettings } = useActions()
  const on = useUi((ui) => ui.settings?.[setting]) ?? false
  return (
    <label className="online-row online-switch">
      <div>
        <h2>{title}</h2>
        <p>{children}</p>
      </div>
      <input type="checkbox" role="switch" className="switch" aria-label={title} checked={on} onChange={(event) => changeSettings({ [setting]: event.target.checked } as Partial<Settings>)} />
    </label>
  )
}

/** Nobody needs one. It is for people who have a key already. */
function DetailsKey() {
  const { hasKey, isTrying, error, save } = useDetailsKey()
  const [key, setKey] = useState('')
  return (
    <form className="online-key" onSubmit={(event) => { event.preventDefault(); void save(key).then((worked) => worked && setKey('')) }}>
      <label className="field">
        <span className="field-label">Your own key for TMDB</span>
        <span className="online-field">
          <input className="field-input" type="password" autoComplete="off" spellCheck={false} disabled={hasKey} value={key} placeholder={hasKey ? 'In use' : 'Not needed'} onChange={(event) => setKey(event.target.value)} />
          {hasKey
            ? <button type="button" className="button" onClick={() => save('')}>Remove</button>
            : <button type="submit" className="button" disabled={!key.trim() || isTrying}>Use it</button>}
        </span>
      </label>
      {error && <p className="dialog-error" role="alert">{error}</p>}
      <p className="about-small">With one, stories come from TMDB instead. This product uses the TMDB API but is not endorsed or certified by TMDB.</p>
    </form>
  )
}
