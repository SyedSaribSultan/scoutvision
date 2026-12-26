import { useTooltip } from '../hooks'

/** One for the whole page. It belongs to whatever lies under the pointer and carries `data-tip`. */
export function Tooltip() {
  const { text, ref } = useTooltip()
  // Screen readers have the same words from the element itself.
  return text ? <div ref={ref} className="tooltip" aria-hidden>{text}</div> : null
}
