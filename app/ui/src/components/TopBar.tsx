import { Fragment } from 'react'
import type { LibraryFolder } from '../contract'
import { useActions, useMenuButton, useOrderChoices, useUi } from '../hooks'
import { Icon } from './Icon'
import { IconButton } from './IconButton'
import { Menu, MenuChoices } from './Menu'

/** Where you are in the library, and what you can do there. Stays while the page scrolls under it. */
export function TopBar({ trail }: { trail: LibraryFolder[] }) {
  const { openFolder, showFolder, pickFilm, showHistory, askToJoin, askForLink, showPlaces, showOnline } = useActions()
  const inHistory = useUi((ui) => ui.showsHistory)
  const ordering = useUi((ui) => ui.menu === 'order')
  const orderButton = useMenuButton('order')
  const above = trail.at(-2)
  const pathOf = (at: number) => (at ? trail[at]!.path : null)
  if (inHistory) {
    return (
      <header className="top-bar">
        <nav className="path" aria-label="Where you are"><IconButton icon="chevron-left" label="Back to your films" onClick={() => showHistory(false)} /></nav>
      </header>
    )
  }
  return (
    <header className="top-bar">
      {above && (
        <nav className="path" aria-label="Where you are">
          <IconButton icon="chevron-left" label={`Back to ${above.title}`} onClick={() => openFolder(pathOf(trail.length - 2))} />
          {trail.map((folder, at) => (
            <Fragment key={folder.path}>
              {at > 0 && <span className="path-line" aria-hidden>/</span>}
              {at < trail.length - 1
                ? <button type="button" className="path-step" data-tip={folder.title} data-may-shorten onClick={() => openFolder(pathOf(at))}>{folder.title}</button>
                : <span className="path-step path-here" data-tip={folder.title} aria-current="page" data-may-shorten>{folder.title}</span>}
            </Fragment>
          ))}
        </nav>
      )}
      <div className="tools">
        <SearchField />
        <IconButton icon="link" label="Add a link" onClick={askForLink} />
        <IconButton icon="users" label="Join a party" onClick={askToJoin} />
        <IconButton icon="arrow-down-up" label="Order" {...orderButton} />
        <IconButton icon="hard-drive" label="Where your films are" onClick={showPlaces} />
        <IconButton icon="globe" label="What may go online" onClick={() => showOnline(true)} />
        <IconButton icon="folder-open" label="Open the folder" onClick={showFolder} />
        <button type="button" className="button" onClick={pickFilm}>Open a film</button>
      </div>
      {ordering && <OrderMenu />}
    </header>
  )
}

function OrderMenu() {
  return <Menu name="order" label="Order"><MenuChoices label="Order" choices={useOrderChoices()} /></Menu>
}

function SearchField() {
  const { search } = useActions()
  const text = useUi((ui) => ui.search)
  return (
    <label className="search">
      <Icon name="search" size={16} />
      <input className="search-input" type="text" placeholder="Search" aria-label="Search the library" spellCheck={false} value={text} onChange={(event) => search(event.target.value)} />
      {text && <button type="button" className="search-clear" aria-label="Clear the search" data-tip="Clear the search" onClick={() => search('')}><Icon name="x" size={16} /></button>}
    </label>
  )
}
