import type { LibraryFilm, LibraryFolder } from '../contract'
import { useActions, useAway, useCardMenu } from '../hooks'
import { awayNote, coverOf, filmNote, folderNote } from '../library'
import { CardMenuButton } from './CardMenu'
import { Icon } from './Icon'

/** Looks like a stack, so that it is told from a single film at a glance. */
export function FolderCard({ folder }: { folder: LibraryFolder }) {
  const { openFolder } = useActions()
  const cover = coverOf(folder)
  const away = useAway(folder.path)
  const note = away ? awayNote(away) : folderNote(folder)
  return (
    <li className="card card-folder" data-away={!!away}>
      <button type="button" className="card-open" aria-label={`Folder: ${folder.title}, ${note}`} onClick={() => openFolder(folder.path)}>
        <span className="card-stack">
          <span className="card-still">
            {cover ? <img src={cover} alt="" draggable={false} /> : <span className="card-blank"><Icon name="folder" size={28} /></span>}
            {cover && <span className="card-badge"><Icon name="folder" size={16} /></span>}
          </span>
        </span>
        <span className="card-title" data-tip={folder.title} data-may-shorten>{folder.title}</span>
        <span className="card-note"><span className="card-subtitle" data-tip={note} data-may-shorten>{note}</span></span>
      </button>
    </li>
  )
}

/** `where` says which folder a search found it in. */
export function FilmCard({ film, where }: { film: LibraryFilm; where?: string }) {
  const { open } = useActions()
  const { path, title, cover, watched, position, duration } = film
  const away = useAway(path)
  const ready = film.ready && !away
  const menu = useCardMenu({ path, title, watched })
  const note = [away ? 'Not connected' : filmNote(film), where].filter(Boolean).join(' · ')
  return (
    <li className="card" data-away={!!away} {...(ready && menu.card)}>
      <button type="button" className="card-open" disabled={!ready} onClick={() => open(path)}>
        <span className="card-still">
          {cover ? <img src={cover} alt="" draggable={false} /> : <span className="card-blank"><Icon name={film.ready ? 'film' : 'download'} size={28} /></span>}
          {ready && <span className="card-play"><Icon name="play" /></span>}
          {position > 0 && <span className="card-progress"><span style={{ width: `${(position / duration) * 100}%` }} /></span>}
          {watched && <span className="card-badge card-watched" role="img" aria-label="Watched"><Icon name="check" size={16} /></span>}
        </span>
        <span className="card-title" data-tip={title} data-may-shorten>{title}</span>
        <span className="card-note"><span className="card-subtitle" data-tip={note} data-may-shorten>{note}</span></span>
      </button>
      {ready && <span className="card-tools"><CardMenuButton button={menu.button} film={film} /></span>}
    </li>
  )
}
