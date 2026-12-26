import { useActions, useControlsRegion, useUi } from '../hooks'
import { BusyView } from './BusyView'
import { PlayButton, TimeRow } from './ControlBar'
import { Ending } from './Ending'
import { IconButton } from './IconButton'
import { PartyCountdown } from './PartyBits'
import { LastMinute } from './Pills'
import { SkipIntro } from './SkipIntro'
import { SubtitleLayer } from './SubtitleLayer'

/** The film in its small window. Everything else is one press away, in the big one. */
export function SmallPlayer() {
  const { toggleSmall } = useActions()
  const shown = useUi((ui) => ui.controls)
  return (
    <>
      <LastMinute />
      <SubtitleLayer />
      <BusyView />
      <div className="small-play" inert={!shown} data-shown={shown}><PlayButton /></div>
      <div className="small-back" inert={!shown} data-shown={shown}><IconButton icon="maximize-2" label="Back to the big window" onClick={toggleSmall} /></div>
      <div className="small-time" data-solid {...useControlsRegion('bottom')}><TimeRow /></div>
      <SkipIntro />
      <Ending />
      <PartyCountdown />
    </>
  )
}
