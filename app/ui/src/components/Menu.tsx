// The parts every menu is made of.
import type { CSSProperties, ReactNode } from 'react'
import { type Choice, type Delay, useActions, useChosenInSight, useMenuPanel, useUi } from '../hooks'
import { type Menu as MenuName, type MenuPage, pagesAbove } from '../ui'
import { Icon } from './Icon'
import { IconButton } from './IconButton'

/** `page` changes when the menu swaps its content. */
export function Menu({ name, label, page, children }: { name: MenuName; label: string; page?: string; children: ReactNode }) {
  return <div className="menu" aria-label={label} {...useMenuPanel(name, page)}>{children}</div>
}

/** The head of an inner page: its name, and the way back. */
export function MenuBack({ label }: { label: string }) {
  const { showPage } = useActions()
  const page = useUi((ui) => ui.page)
  return (
    <button type="button" className="menu-row menu-back" aria-label={`Back from ${label}`} onClick={() => showPage(page && pagesAbove[page])}>
      <Icon name="chevron-left" size={16} />
      <span className="menu-label">{label}</span>
    </button>
  )
}

/** Leads to an inner page, and says what is chosen there. */
export function MenuLink({ to, label, note = '', disabled }: { to: MenuPage; label: string; note?: string; disabled?: boolean }) {
  const { showPage } = useActions()
  return (
    <button type="button" className="menu-row" disabled={disabled} onClick={() => showPage(to)}>
      <span className="menu-label">{label}</span>
      <span className="menu-note" data-tip={note} data-may-shorten>{note}</span>
      <Icon name="chevron-right" size={16} />
    </button>
  )
}

/** However many there are, the list keeps to a height and scrolls, so what stands under it stays in sight. */
export function MenuChoices({ label, choices, ownLetters }: { label: string; choices: Choice[]; /** Each name in its own font. */ ownLetters?: boolean }) {
  return (
    <ul className="menu-list" aria-label={label} ref={useChosenInSight()} style={{ '--rows': choices.length } as CSSProperties}>
      {choices.map(({ id, label, note, chosen, choose, disabled }) => (
        <li key={id}>
          <button type="button" className="menu-row" aria-pressed={chosen} disabled={disabled} onClick={choose}>
            <span className="menu-label" style={ownLetters ? { fontFamily: `"${label}"` } : undefined} data-tip={label} data-may-shorten>{label}</span>
            {note && <span className="menu-note">{note}</span>}
            <span className="menu-tick">{chosen && <Icon name="check" size={16} />}</span>
          </button>
        </li>
      ))}
    </ul>
  )
}

export const MenuLine = () => <hr className="menu-line" />

interface Step { label: string; go(): void; disabled?: boolean }

/** A value with less and more beside it. With `reset`, pressing the value puts it back. */
export function MenuStepper({ label, value, less, more, reset }: { label: string; value: string; less: Step; more: Step; reset?: Step }) {
  return (
    <div className="menu-row menu-stepper" role="group" aria-label={label}>
      <span className="menu-label">{label}</span>
      <IconButton icon="minus" label={less.label} disabled={less.disabled} onClick={less.go} />
      {reset
        ? <button type="button" className="menu-value" disabled={reset.disabled} data-tip={reset.disabled ? undefined : reset.label} onClick={reset.go}>{value}</button>
        : <span className="menu-value">{value}</span>}
      <IconButton icon="plus" label={more.label} disabled={more.disabled} onClick={more.go} />
    </div>
  )
}

/** Moves sound or subtitles earlier or later. */
export const MenuDelay = ({ delay: { text, changed, earlier, later, reset } }: { delay: Delay }) => (
  <MenuStepper label="Delay" value={text} less={{ label: 'Earlier', go: earlier }} more={{ label: 'Later', go: later }} reset={{ label: 'Back to on time', go: reset, disabled: !changed }} />
)

/** Two or three short choices side by side. */
export function MenuOptions<T extends string>({ label, options, chosen, choose }: { label: string; options: Record<T, string>; chosen: T; choose(option: T): void }) {
  return (
    <div className="menu-group" role="group" aria-label={label}>
      <span className="menu-label">{label}</span>
      <div className="menu-options">
        {(Object.keys(options) as T[]).map((option) => (
          <button key={option} type="button" className="menu-option" aria-pressed={option === chosen} onClick={() => choose(option)}>{options[option]}</button>
        ))}
      </div>
    </div>
  )
}

export function MenuSwitch({ label, help, on, change }: { label: string; help?: string; on: boolean; change(on: boolean): void }) {
  return (
    <label className="menu-row menu-switch">
      <span className="menu-label">{label}</span>
      <input type="checkbox" role="switch" className="switch" checked={on} onChange={(event) => change(event.target.checked)} />
      {help && <span className="menu-help">{help}</span>}
    </label>
  )
}
