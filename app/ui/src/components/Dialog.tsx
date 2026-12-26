import type { FormEvent, ReactNode } from 'react'
import { useDialogFocus } from '../hooks'

/** One question in the middle, over a darkened window. `leave` is what Escape and a press beside it do. */
export function Dialog({ title, submit, leave, children, buttons }: {
  title: string; submit?(): void; leave?: () => void; children?: ReactNode; buttons: ReactNode
}) {
  const ref = useDialogFocus()
  const onSubmit = (event: FormEvent) => {
    event.preventDefault()
    submit?.()
  }
  return (
    <div className="dialog-room" data-solid onPointerDown={(event) => event.target === event.currentTarget && leave?.()}>
      <form className="dialog" role="dialog" aria-modal aria-label={title} ref={ref} onSubmit={onSubmit}>
        <h2 className="dialog-title">{title}</h2>
        <div className="dialog-body">{children}</div>
        <div className="button-row">{buttons}</div>
      </form>
    </div>
  )
}

export function Field({ label, value, change, placeholder, help, autoFocus }: { label: string; value: string; change(text: string): void; placeholder?: string; help?: string; autoFocus?: boolean }) {
  return (
    <label className="field">
      <span className="field-label">{label}</span>
      <input className="field-input" type="text" spellCheck={false} value={value} placeholder={placeholder} data-first={autoFocus} onChange={(event) => change(event.target.value)} />
      {help && <span className="field-help">{help}</span>}
    </label>
  )
}

/** Presses the main button with Enter as well. */
export const Main = ({ children, disabled, onClick }: { children: ReactNode; disabled?: boolean; onClick?: () => void }) => (
  <button type={onClick ? 'button' : 'submit'} className="button button-main" disabled={disabled} onClick={onClick}>{children}</button>
)
export const Other = ({ children, onClick }: { children: ReactNode; onClick(): void }) => <button type="button" className="button" onClick={onClick}>{children}</button>
