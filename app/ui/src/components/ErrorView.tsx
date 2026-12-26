import { useError } from '../hooks'
import { Icon } from './Icon'

export function ErrorView() {
  const { title, reason, name, retry, openAnother, removeFromList } = useError()
  return (
    <main className="moment moment-error">
      <Icon name="circle-alert" size={24} />
      <h1 className="moment-title" role="alert">{title}</h1>
      <p className="moment-text">{reason}</p>
      {name && <p className="moment-name">{name}</p>}
      <div className="button-row">
        <button type="button" className="button button-main" onClick={openAnother}>Open another film</button>
        {removeFromList
          ? <button type="button" className="button" onClick={removeFromList}>Remove from list</button>
          : retry && <button type="button" className="button" onClick={retry}>Try again</button>}
      </div>
    </main>
  )
}
