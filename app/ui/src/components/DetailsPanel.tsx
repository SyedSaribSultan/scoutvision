import { useActions, useDetails } from '../hooks'
import { IconButton } from './IconButton'

export function DetailsPanel() {
  const { toggleDetails } = useActions()
  return (
    <aside className="details" data-solid aria-label="Details">
      <header className="details-header">
        <h1>Details</h1>
        <IconButton icon="x" label="Close" onClick={toggleDetails} />
      </header>
      {useDetails().map(({ name, headline, rows }) => (
        <section key={name} className="details-group">
          <h2 className="details-name">{name}</h2>
          <p className="details-headline">{headline}</p>
          <dl className="details-rows">
            {rows.map(({ label, value }) => <div key={label} className="details-row"><dt>{label}</dt><dd>{value}</dd></div>)}
          </dl>
        </section>
      ))}
    </aside>
  )
}
