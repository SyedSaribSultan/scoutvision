import { useActions, useCardMenu, useUi } from '../hooks'
import { fileManager } from '../platform'
import { IconButton } from './IconButton'
import { Menu } from './Menu'

/** Stands once in the page. It goes to the card it was opened from. */
export function CardMenu() {
  const { playFromStart, markWatched, showFilm, askToStart, openAbout } = useActions()
  const film = useUi((ui) => (ui.menu === 'film' ? ui.card : null))
  if (!film) return null
  const row = (label: string, onClick: () => void) => <button type="button" className="menu-row" onClick={onClick}>{label}</button>
  return (
    <Menu name="film" label={film.title}>
      {row('Play from the start', () => playFromStart(film.path))}
      {row('About this film', () => openAbout(film.path, film.title))}
      {row('Watch together', () => askToStart(film.path, film.title))}
      {row(film.watched ? 'Mark as not watched' : 'Mark as watched', () => markWatched(film.path, !film.watched))}
      {row(`Show in ${fileManager}`, () => showFilm(film.path))}
    </Menu>
  )
}

export function CardMenuButton({ button, film }: { button: ReturnType<typeof useCardMenu>['button']; film: { title: string } }) {
  return <IconButton icon="ellipsis" label={`More for ${film.title}`} {...button} />
}
