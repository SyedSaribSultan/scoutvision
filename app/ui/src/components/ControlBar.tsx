import { clock } from '../format'
import { useActions, useControlsRegion, useMenuButton, useNeighbours, useParty, usePlayer, useQuality, useSpeed, useTimes, useUi } from '../hooks'
import { AudioMenu } from './AudioMenu'
import { IconButton } from './IconButton'
import { QualityMenu } from './QualityMenu'
import { SpeedMenu } from './SpeedMenu'
import { SubtitlesMenu } from './SubtitlesMenu'
import { Timeline } from './Timeline'
import { VolumeControl } from './VolumeControl'

export function ControlBar() {
  const actions = useActions()
  const menu = useUi((ui) => ui.menu)
  const details = useUi((ui) => ui.details)
  const fullscreen = useUi((ui) => ui.fullscreen)
  const neighbours = useNeighbours()
  const speed = useSpeed()
  const speedButton = useMenuButton('speed')
  return (
    <div className="bar" data-solid {...useControlsRegion('bottom')}>
      <JumpBack />
      <TimeRow />
      <div className="bar-row bar-buttons">
        {neighbours && <IconButton icon="skip-back" {...neighbours.previous} />}
        <PlayButton />
        {neighbours && <IconButton icon="skip-forward" {...neighbours.next} />}
        <VolumeControl />
        <span className="bar-space" />
        <button type="button" className="speed-button" aria-label={`Speed, ${speed.label}`} data-tip="Speed" {...speedButton}>{speed.label}</button>
        <QualityButton />
        <WatchTogether />
        <IconButton icon="audio-lines" label="Audio" {...useMenuButton('audio')} />
        <IconButton icon="captions" label="Subtitles" {...useMenuButton('subtitles')} />
        <span className="details-button"><IconButton icon="info" label="Details" aria-pressed={details} onClick={actions.toggleDetails} /></span>
        <IconButton icon="picture-in-picture-2" label="Small window" onClick={actions.toggleSmall} />
        <IconButton icon={fullscreen ? 'minimize' : 'maximize'} label={fullscreen ? 'Leave fullscreen' : 'Fullscreen'} onClick={actions.toggleFullscreen} />
      </div>
      {menu === 'audio' && <AudioMenu />}
      {menu === 'subtitles' && <SubtitlesMenu />}
      {menu === 'speed' && <SpeedMenu />}
      {menu === 'quality' && <QualityMenu />}
    </div>
  )
}

/** Only for a film on its way, from a host who can make lighter copies. */
function QualityButton() {
  const quality = useQuality()
  const button = useMenuButton('quality')
  return quality && <button type="button" className="speed-button quality-button" aria-label={`Quality, ${quality.label}`} data-tip="Quality" {...button}>{quality.label}</button>
}

/** In a party the people in the title bar take its place. */
function WatchTogether() {
  const { askToStart } = useActions()
  const film = usePlayer((player) => player.film)
  const party = useParty()
  const arrives = film?.path.startsWith('http:')
  return film && !party && !arrives && <IconButton icon="users" label="Watch together" onClick={() => askToStart(film.path, film.title)} />
}

/** After a big jump, one press goes back. */
function JumpBack() {
  const { jumpBack } = useActions()
  const from = useUi((ui) => (ui.menu ? null : ui.jumpedFrom))
  return from !== null && <button type="button" className="button jump-back" onClick={jumpBack}>Back to {clock(from)}</button>
}

export function TimeRow() {
  const { now, left } = useTimes()
  return (
    <div className="bar-row bar-time">
      <span className="time time-now">{now}</span>
      <Timeline />
      <span className="time time-left">{left}</span>
    </div>
  )
}

export function PlayButton() {
  const { toggle } = useActions()
  const label = usePlayer(({ state }) => (state === 'ended' ? 'Watch again' : state === 'paused' ? 'Play' : 'Pause'))
  return <IconButton icon={label === 'Pause' ? 'pause' : 'play'} label={label} onClick={toggle} />
}
