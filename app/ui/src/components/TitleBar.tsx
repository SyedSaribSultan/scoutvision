import { useActions, useControlsRegion, useFilmTags, usePlayer } from '../hooks'
import { IconButton } from './IconButton'
import { PartyPeople } from './PartyBits'

/** To the right of the window's own buttons. Pressing and moving it moves the window. */
export function TitleBar() {
  const { close } = useActions()
  const film = usePlayer((player) => player.film)
  const { name, tags } = useFilmTags()
  return (
    <header className="title-bar" {...useControlsRegion('top')}>
      <IconButton icon="chevron-left" label="Back to your films" onClick={close} />
      {film && <h1 className="title" data-tip={film.title} data-may-shorten>{film.title}</h1>}
      {name && <p className="subtitle" data-tip={name} data-may-shorten>{name}</p>}
      {tags.length > 0 && <ul className="tags" aria-label="About this film" data-may-shorten>{tags.map((tag) => <li key={tag} className="tag">{tag}</li>)}</ul>}
      <PartyPeople />
    </header>
  )
}
