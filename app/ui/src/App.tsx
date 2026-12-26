import { BusyView } from './components/BusyView'
import { ControlBar } from './components/ControlBar'
import { DetailsPanel } from './components/DetailsPanel'
import { DropOverlay } from './components/DropOverlay'
import { Ending } from './components/Ending'
import { ErrorView } from './components/ErrorView'
import { FilmPage } from './components/FilmPage'
import { HelpSheet } from './components/HelpSheet'
import { Notice } from './components/Notice'
import { OnlinePage } from './components/OnlinePage'
import { Chat, PartyCountdown, PartyPill } from './components/PartyBits'
import { PartyDialogs } from './components/PartyDialogs'
import { PlacesDialog } from './components/PlacesDialog'
import { BriefPill, LastMinute } from './components/Pills'
import { SkipIntro } from './components/SkipIntro'
import { SmallPlayer } from './components/SmallPlayer'
import { StartScreen } from './components/StartScreen'
import { SubtitleLayer } from './components/SubtitleLayer'
import { TitleBar } from './components/TitleBar'
import { Tooltip } from './components/Tooltip'
import { WindowButtons } from './components/WindowButtons'
import { useScreen, useSmall, useStage, useUi, useWindowButtons } from './hooks'
import { isWindows } from './platform'

export function App() {
  const screen = useScreen()
  const controls = useUi((ui) => ui.controls)
  const fullscreen = useUi((ui) => ui.fullscreen)
  const small = useSmall()
  useWindowButtons()
  const help = useUi((ui) => ui.menu === 'help')
  return (
    <div className="app" data-screen={screen} data-controls={controls ? 'shown' : 'hidden'} data-fullscreen={fullscreen} data-small={small} {...useStage()}>
      {screen === 'start' && <Start />}
      {screen === 'error' && <ErrorView />}
      {screen === 'film' && (small ? <SmallPlayer /> : <FilmScreen />)}
      {help && <HelpSheet />}
      {!small && <PartyPill />}
      <PartyDialogs />
      <PlacesDialog />
      <Notice />
      <DropOverlay />
      {isWindows && !fullscreen && !small && <WindowButtons />}
      <Tooltip />
    </div>
  )
}

function Start() {
  const hasAbout = useUi((ui) => ui.about !== null)
  const showsOnline = useUi((ui) => ui.showsOnline)
  return hasAbout ? <FilmPage /> : showsOnline ? <OnlinePage /> : <StartScreen />
}

function FilmScreen() {
  const details = useUi((ui) => ui.details)
  return (
    <>
      <LastMinute />
      <SubtitleLayer />
      <BriefPill />
      <SkipIntro />
      <BusyView />
      <Ending />
      <PartyCountdown />
      <TitleBar />
      {details && <DetailsPanel />}
      <Chat />
      <ControlBar />
    </>
  )
}
