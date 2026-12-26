import type { ReactNode } from 'react'
import { useActions, useLook, useSubtitleTracks, useUi } from '../hooks'
import type { MenuPage } from '../ui'
import { FindSubtitlesPage } from './FindSubtitles'
import { Icon } from './Icon'
import { AllFontsPage, FontPage, LookPage, PlacePage, SecondLookPage } from './LookPages'
import { Menu, MenuBack, MenuChoices, MenuDelay, MenuLine, MenuLink } from './Menu'

const pages: Partial<Record<MenuPage, { label: string; page: () => ReactNode }>> = {
  second: { label: 'Second language', page: SecondPage },
  find: { label: 'Find subtitles online', page: FindSubtitlesPage },
  look: { label: 'Look', page: LookPage },
  font: { label: 'Font', page: FontPage },
  allFonts: { label: 'All fonts', page: AllFontsPage },
  lookMore: { label: 'Place and more', page: PlacePage },
  lookSecond: { label: 'Second language', page: SecondLookPage },
}

/** One menu element for all its pages, so it keeps its place and the focus. */
export function SubtitlesMenu() {
  const name = useUi((ui) => ui.page)
  const inner = name && pages[name]
  return (
    <Menu name="subtitles" label={inner ? inner.label : 'Subtitles'} page={name ?? 'main'}>
      {inner ? <><MenuBack label={inner.label} /><inner.page key={name} /></> : <TracksPage />}
    </Menu>
  )
}

function TracksPage() {
  const { main, secondLabel, canHaveSecond, delay, addFile } = useSubtitleTracks()
  const { showPage } = useActions()
  const [look] = useLook()
  return (
    <>
      <MenuChoices label="Subtitles" choices={main} />
      <MenuLine />
      <MenuLink to="second" label="Second language" note={secondLabel} disabled={!canHaveSecond} />
      <MenuDelay delay={delay} />
      <MenuLink to="look" label="Look" note={`${look.font}, ${look.size}`} />
      <button type="button" className="menu-row" onClick={() => showPage('find')}>
        <Icon name="search" size={16} />
        <span className="menu-label">Find subtitles online</span>
      </button>
      <button type="button" className="menu-row" onClick={addFile}>
        <Icon name="plus" size={16} />
        <span className="menu-label">Add a subtitle file</span>
      </button>
    </>
  )
}

function SecondPage() {
  return <MenuChoices label="Second language" choices={useSubtitleTracks().second} />
}
