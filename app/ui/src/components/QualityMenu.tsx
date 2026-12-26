import { useQuality } from '../hooks'
import { Menu, MenuChoices } from './Menu'

export function QualityMenu() {
  const quality = useQuality()
  return quality && <Menu name="quality" label="Quality"><MenuChoices label="Quality" choices={quality.choices} /></Menu>
}
