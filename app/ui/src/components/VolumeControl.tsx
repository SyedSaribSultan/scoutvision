import type { CSSProperties } from 'react'
import { useVolume } from '../hooks'
import { IconButton } from './IconButton'

export function VolumeControl() {
  const { level, label, set, toggleMute } = useVolume()
  return (
    <>
      <IconButton icon={level === 0 ? 'volume-x' : level < 0.5 ? 'volume-1' : 'volume-2'} label={level === 0 ? 'Sound on' : 'Sound off'} onClick={toggleMute} />
      <input
        className="volume" type="range" min={0} max={1} step={0.01} value={level} style={{ '--level': level } as CSSProperties}
        aria-label="Volume" aria-valuetext={label} onChange={(event) => set(event.target.valueAsNumber)}
      />
    </>
  )
}
