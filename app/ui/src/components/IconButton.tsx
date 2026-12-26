import type { ButtonHTMLAttributes } from 'react'
import { Icon, type IconName } from './Icon'

interface Props extends ButtonHTMLAttributes<HTMLButtonElement> { icon: IconName; label: string }

export function IconButton({ icon, label, ...props }: Props) {
  return <button type="button" className="icon-button" aria-label={label} data-tip={label} {...props}><Icon name={icon} /></button>
}
