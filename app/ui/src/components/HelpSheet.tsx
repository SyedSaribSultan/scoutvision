import { useActions, useMenuPanel } from '../hooks'
import { shortcuts } from '../shortcuts'

const groups = [...new Set(shortcuts.map(({ group }) => group))]

/** Every key, in two columns. Any press closes it. */
export function HelpSheet() {
  const { closeMenu } = useActions()
  return (
    <div className="help" aria-label="Keyboard" {...useMenuPanel('help')} onClick={closeMenu}>
      {groups.map((group) => (
        <section key={group} className="help-group">
          <h2 className="help-name">{group}</h2>
          <dl className="help-rows">
            {shortcuts.filter((shortcut) => shortcut.group === group).map(({ label, keys }) => (
              <div key={label} className="help-row">
                <dt>{label}</dt>
                <dd>{keys.flatMap(({ cap }) => (cap ? [<kbd key={cap}>{cap}</kbd>] : []))}</dd>
              </div>
            ))}
          </dl>
        </section>
      ))}
    </div>
  )
}
