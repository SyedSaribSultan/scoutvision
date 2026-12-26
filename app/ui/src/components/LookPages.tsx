// How the subtitles look: the pages behind "Look" in the subtitles menu. Every press shows on the film at once.
import { useEffect } from 'react'
import type { SubtitleLook } from '../contract'
import { type Choice, useActions, useLook, useUi } from '../hooks'
import { colors, myLook, ownFonts, secondNames, sizeNames } from '../looks'
import { Icon } from './Icon'
import { MenuChoices, MenuLink, MenuOptions, MenuStepper, MenuSwitch } from './Menu'

const capital = (word: string) => word.charAt(0).toUpperCase() + word.slice(1)

export function LookPage() {
  const [look, change] = useLook()
  const { stepSubtitleSize } = useActions()
  return (
    <>
      <MenuLink to="font" label="Font" note={look.font} />
      <MenuStepper
        label="Size" value={capital(look.size)}
        less={{ label: 'Smaller', go: () => stepSubtitleSize(-1), disabled: look.size === sizeNames[0] }}
        more={{ label: 'Larger', go: () => stepSubtitleSize(1), disabled: look.size === sizeNames.at(-1) }}
      />
      <Colors chosen={look.color} choose={(color) => change({ color })} />
      <MenuOptions label="Border" options={{ none: 'None', black: 'Black', thick: 'Thick' }} chosen={look.border} choose={(border) => change({ border })} />
      <MenuOptions label="Shadow" options={{ none: 'None', subtle: 'Subtle', strong: 'Strong' }} chosen={look.shadow} choose={(shadow) => change({ shadow })} />
      <MenuOptions label="Background" options={{ none: 'None', soft: 'Soft', solid: 'Solid' }} chosen={look.background} choose={(background) => change({ background })} />
      <MenuLink to="lookMore" label="Place and more" />
    </>
  )
}

function Colors({ chosen, choose }: { chosen: string; choose(color: string): void }) {
  const isOwn = !colors.some(({ value }) => value === chosen)
  return (
    <div className="menu-group" role="group" aria-label="Colour">
      <span className="menu-label">Colour</span>
      <div className="menu-colors">
        {colors.map(({ value, name }) => (
          <button key={value} type="button" className="swatch" aria-label={name} data-tip={name} aria-pressed={value === chosen} style={{ color: value }} onClick={() => choose(value)} />
        ))}
        <label className="swatch swatch-own" data-tip="Another colour" data-chosen={isOwn} style={isOwn ? { color: chosen } : undefined}>
          {!isOwn && <Icon name="plus" size={12} />}
          <input type="color" aria-label="Another colour" value={chosen} onChange={(event) => choose(event.target.value)} />
        </label>
      </div>
    </div>
  )
}

const within = (value: number, low: number, high: number) => Math.min(Math.max(value, low), high)
const [lowest, highest, tightest, widest] = [0, 40, 1, 2]

export function PlacePage() {
  const [look, change] = useLook()
  const raise = (by: number) => change({ height: within(look.height + by, lowest, highest) })
  const widen = (by: number) => change({ lineSpacing: within(Math.round((look.lineSpacing + by) * 10) / 10, tightest, widest) })
  const isMine = (Object.keys(myLook) as (keyof SubtitleLook)[]).every((key) => look[key] === myLook[key])
  return (
    <>
      <MenuStepper
        label="Height" value={`${look.height} %`}
        less={{ label: 'Lower', go: () => raise(-1), disabled: look.height <= lowest }}
        more={{ label: 'Higher', go: () => raise(1), disabled: look.height >= highest }}
      />
      <MenuOptions
        label="Wide films" options={{ picture: 'In the picture', bar: 'In the black bar' }}
        chosen={look.inBlackBar ? 'bar' : 'picture'} choose={(place) => change({ inBlackBar: place === 'bar' })}
      />
      <MenuStepper
        label="Line spacing" value={look.lineSpacing.toFixed(1)}
        less={{ label: 'Closer', go: () => widen(-0.1), disabled: look.lineSpacing <= tightest }}
        more={{ label: 'Wider', go: () => widen(0.1), disabled: look.lineSpacing >= widest }}
      />
      <MenuSwitch label="Bold" on={look.bold} change={(bold) => change({ bold })} />
      <MenuSwitch label="Keep colours a file brings" on={look.fileColors} change={(fileColors) => change({ fileColors })} />
      <MenuLink to="lookSecond" label="Second language" note={secondNames[look.second]} />
      <p className="menu-text">Subtitles that are pictures, as on many discs, can only change size and height.</p>
      <button type="button" className="button menu-button" disabled={isMine} onClick={() => change(myLook)}>Back to my look</button>
    </>
  )
}

export function SecondLookPage() {
  const [look, change] = useLook()
  const choices = (Object.keys(secondNames) as SubtitleLook['second'][]).map((second): Choice =>
    ({ id: second, label: secondNames[second], note: '', chosen: look.second === second, choose: () => change({ second }) }))
  return <MenuChoices label="Second language" choices={choices} />
}

function useFontChoices(names: string[]): Choice[] {
  const [look, change] = useLook()
  return names.map((font) => ({ id: font, label: font, note: '', chosen: look.font === font, choose: () => change({ font }) }))
}

export function FontPage() {
  const [look] = useLook()
  const isOwn = ownFonts.includes(look.font)
  return (
    <>
      <MenuChoices label="Font" choices={useFontChoices(ownFonts)} ownLetters />
      <MenuLink to="allFonts" label="All fonts on this computer" note={isOwn ? '' : look.font} />
    </>
  )
}

export function AllFontsPage() {
  const { loadFonts } = useActions()
  const fonts = useUi((ui) => ui.fonts)
  const choices = useFontChoices(fonts ?? [])
  useEffect(() => void loadFonts(), [loadFonts])
  return fonts ? <MenuChoices label="All fonts" choices={choices} ownLetters /> : <p className="menu-text">Reading the fonts</p>
}
