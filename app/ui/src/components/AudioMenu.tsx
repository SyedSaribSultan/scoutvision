import { useAudioTracks, useSettings } from '../hooks'
import { Menu, MenuChoices, MenuDelay, MenuLine, MenuOptions, MenuSwitch } from './Menu'

export function AudioMenu() {
  const { choices, delay } = useAudioTracks()
  const [settings, change] = useSettings()
  return (
    <Menu name="audio" label="Audio">
      <MenuChoices label="Audio tracks" choices={choices} />
      <MenuLine />
      <MenuDelay delay={delay} />
      {settings && (
        <>
          <MenuOptions label="Clear voices" options={{ off: 'Off', some: 'Some', more: 'More' }} chosen={settings.clearVoices} choose={(clearVoices) => change({ clearVoices })} />
          <MenuSwitch label="Night sound" help="Loud parts quieter, quiet parts louder" on={settings.nightSound} change={(nightSound) => change({ nightSound })} />
          <MenuSwitch label="Height sound" help="Trial. Sends Atmos and DTS:X heights to your speakers." on={settings.heights} change={(heights) => change({ heights })} />
        </>
      )}
    </Menu>
  )
}
