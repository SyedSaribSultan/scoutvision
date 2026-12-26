import type { ReactNode } from 'react'
import type { RecentFilm } from '../contract'
import { timeLeft } from '../format'
import { useActions, useCardKeys, useCardMenu, useKeptScroll, useLibrary, useRowLength, useUi } from '../hooks'
import { isMac, isWindows } from '../platform'
import { CardMenu, CardMenuButton } from './CardMenu'
import { FilmCard, FolderCard } from './Cards'
import { HistoryPage } from './HistoryPage'
import { Icon, type IconName, Mark } from './Icon'
import { IconButton } from './IconButton'
import { OnItsWay } from './OnItsWay'
import { TakenOffPill } from './Pills'
import { TopBar } from './TopBar'
import { onItsWay } from '../sharing'

/** What was being watched, and the library: the folder "Movies & TV" with everything in it. */
export function StartScreen() {
  const { view, trail, recent, scrollKey } = useLibrary()
  const scroll = useKeptScroll(scrollKey)
  const keys = useCardKeys()
  const isBusy = useUi((ui) => { const { arriving, sending } = onItsWay(ui.share); return arriving.length + sending.length > 0 })
  const bare = !isBusy && !recent.length && (view === 'empty' || view === 'denied' || view === 'broken')
  return (
    <main className="start" {...keys}>
      {!bare && <TopBar trail={trail} />}
      <div className="start-page" {...scroll}>
        {['home', 'empty', 'denied', 'broken', 'waiting'].includes(view) && <OnItsWay />}
        {['home', 'empty', 'denied', 'broken', 'waiting'].includes(view) && recent.length > 0 && <CarryOn films={recent} />}
        <LibraryPart first={bare} />
      </div>
      <CardMenu />
      <TakenOffPill />
    </main>
  )
}

function LibraryPart({ first }: { first: boolean }) {
  const { view, folder, folders, films, results, next, away } = useLibrary()
  const { showFolder, pickFilm, search, refreshLibrary, openPrivacySettings, open, showHistory, askForLink, askToJoin, showPlaces } = useActions()
  const searched = useUi((ui) => ui.search.trim())
  // With nothing to carry on with, this is the only way to it.
  const needsHistory = useUi((ui) => !ui.recent?.length && !!ui.history?.length)
  const openFolder = <button type="button" className={`button ${first ? 'button-main' : ''}`} onClick={showFolder}>Open the folder</button>

  switch (view) {
    case 'waiting': return null
    case 'history': return <HistoryPage />
    case 'denied': return !isMac ? (
      <Message icon="circle-alert" title="ScoutVision cannot see your Downloads" text={`${isWindows ? 'Windows does not let it' : 'It is not allowed to'} read the folder Movies & TV. Check who may open it, in the folder’s Properties under ${isWindows ? 'Security' : 'Permissions'}.`}>
        <button type="button" className="button button-main" onClick={refreshLibrary}>Try again</button>
      </Message>
    ) : (
      <Message icon="circle-alert" title="ScoutVision cannot see your Downloads" text="Allow it in System Settings, under Privacy & Security, Files and Folders.">
        <button type="button" className="button button-main" onClick={openPrivacySettings}>Open System Settings</button>
        <button type="button" className="button" onClick={refreshLibrary}>Try again</button>
      </Message>
    )
    case 'broken': return (
      <Message icon="circle-alert" title="Your library did not open" text="The folder Movies & TV in your Downloads could not be read.">
        <button type="button" className="button button-main" onClick={refreshLibrary}>Try again</button>
        <button type="button" className="button" onClick={pickFilm}>Open a film</button>
      </Message>
    )
    case 'empty': return (
      <Message icon={null} title="Your library is ready" text="Put videos and folders into Movies & TV in your Downloads. They show up here by themselves.">
        {openFolder}
        {first && <>
          <button type="button" className="button" onClick={pickFilm}>Open a film</button>
          <button type="button" className="button" onClick={showPlaces}>Add a folder</button>
          <button type="button" className="button" onClick={askForLink}>Add a link</button>
          <button type="button" className="button" onClick={askToJoin}>Join a party</button>
        </>}
      </Message>
    )
    case 'emptyFolder': return away ? <Message icon="hard-drive" title={folder.title} text={folder.note} /> : <Message icon="folder" title="Nothing in here yet" text="Videos you put into this folder show up here by themselves.">{openFolder}</Message>
    case 'nothingFound': return (
      <Message title="Nothing found" text={`No folder or video in your library is called “${searched}”.`}>
        <button type="button" className="button" onClick={() => search('')}>Clear the search</button>
      </Message>
    )
    case 'results': return (
      <Shelf title="Results" note={`${results.length} found`}>
        {results.map((found) => ('folder' in found
          ? <FolderCard key={found.folder.path} folder={found.folder} />
          : <FilmCard key={found.film.path} film={found.film} where={found.where} />))}
      </Shelf>
    )
    default: return (
      <Shelf
        title={folder.title} note={view === 'folder' ? folder.note : null}
        action={next
          ? <button type="button" className="button button-main" data-tip={next.film.title} onClick={() => open(next.film.path)}>{next.label}</button>
          : view === 'home' && needsHistory && <button type="button" className="button" onClick={() => showHistory(true)}>History</button>}
      >
        {folders.map((folder) => <FolderCard key={folder.path} folder={folder} />)}
        {films.map((film) => <FilmCard key={film.path} film={film} />)}
      </Shelf>
    )
  }
}

function Shelf({ title, note, action, children }: { title: string; note: string | null; action?: ReactNode; children: ReactNode }) {
  return (
    <section className="shelf">
      <header className="shelf-header">
        <div className="shelf-name">
          <h1 className="shelf-title" data-tip={title} data-may-shorten>{title}</h1>
          {note && <p className="shelf-note">{note}</p>}
        </div>
        {action}
      </header>
      <ul className="cards">{children}</ul>
    </section>
  )
}

/** Without an icon it shows the app's mark when `icon` is null, and nothing when it is left out. */
function Message({ icon, title, text, children }: { icon?: IconName | null; title: string; text: string; children?: ReactNode }) {
  return (
    <section className="start-message">
      {icon === null ? <Mark /> : icon && <Icon name={icon} size={32} />}
      <h1 className="moment-title">{title}</h1>
      <p className="moment-text">{text}</p>
      {children && <div className="button-row">{children}</div>}
    </section>
  )
}

/** One row, so that the library is in sight. The button shows everything there ever was. */
function CarryOn({ films }: { films: RecentFilm[] }) {
  const { showHistory } = useActions()
  const { ref, length } = useRowLength()
  return (
    <section className="shelf" ref={ref}>
      <header className="shelf-header">
        <h1 className="shelf-title">Carry on watching</h1>
        <button type="button" className="button" onClick={() => showHistory(true)}>Show all</button>
      </header>
      <ul className="cards">{films.slice(0, length).map((film) => <RecentCard key={film.id} film={film} />)}</ul>
    </section>
  )
}

/** The small buttons stand beside the card's own button, because buttons cannot hold buttons. */
function RecentCard({ film }: { film: RecentFilm }) {
  const { open, takeOff } = useActions()
  const { path, title, subtitle, still, position, duration } = film
  const menu = useCardMenu({ path, title, watched: false })
  return (
    <li className="card" {...menu.card}>
      <button type="button" className="card-open" onClick={() => open(film.path)}>
        <span className="card-still">
          {still && <img src={still} alt="" draggable={false} />}
          <span className="card-play"><Icon name="play" /></span>
          <span className="card-progress"><span style={{ width: `${duration ? (position / duration) * 100 : 0}%` }} /></span>
        </span>
        <span className="card-title" data-tip={title} data-may-shorten>{title}</span>
        <span className="card-note">
          {subtitle && <span className="card-subtitle" data-tip={subtitle} data-may-shorten>{subtitle}</span>}
          <span className="card-left">{timeLeft(duration - position)}</span>
        </span>
      </button>
      <span className="card-tools">
        <CardMenuButton button={menu.button} film={film} />
        <IconButton icon="x" label={`Take ${title} off this row`} onClick={() => takeOff(film)} />
      </span>
    </li>
  )
}
