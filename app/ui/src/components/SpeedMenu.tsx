import { useSettings, useSleepChoices, useSpeed, useUi } from '../hooks'
import { Menu, MenuBack, MenuChoices, MenuLine, MenuLink, MenuSwitch } from './Menu'

export function SpeedMenu() {
  const isSleep = useUi((ui) => ui.page === 'sleep')
  return (
    <Menu name="speed" label={isSleep ? 'Stop playing' : 'Speed'} page={isSleep ? 'sleep' : 'main'}>
      {isSleep ? <SleepPage /> : <SpeedPage />}
    </Menu>
  )
}

function SpeedPage() {
  const [settings, change] = useSettings()
  const { now } = useSleepChoices()
  return (
    <>
      <MenuChoices label="Speed" choices={useSpeed().choices} />
      <MenuLine />
      <MenuLink to="sleep" label="Stop playing" note={now} />
      {settings && <MenuSwitch label="Play the next episode by itself" on={settings.playNext} change={(playNext) => change({ playNext })} />}
    </>
  )
}

function SleepPage() {
  return (
    <>
      <MenuBack label="Stop playing" />
      <MenuChoices label="Stop playing" choices={useSleepChoices().choices} />
    </>
  )
}
