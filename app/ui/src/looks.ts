// How text subtitles look: from the viewer's settings to what the page draws.
import type { CSSProperties } from 'react'
import type { Cue, SubtitleLook, SubtitleSize, SubtitleSlot } from './contract'

/** The owner's own look. The same values are the default in app/core/src/contract.rs. */
export const myLook: SubtitleLook = {
  font: 'Courier Sans', size: 'small', color: '#d3d3d3', border: 'black', shadow: 'subtle', background: 'none',
  height: 6, inBlackBar: false, lineSpacing: 1.3, bold: false, fileColors: true, second: 'smallerAbove',
}

/** In percent of the picture's height. */
const sizes: Record<SubtitleSize, number> = { tiny: 3.2, small: 3.8, medium: 4.7, large: 5.8, huge: 7 }
export const sizeNames = Object.keys(sizes) as SubtitleSize[]
export const ownFonts = ['Courier Sans', 'Inter', 'Courier Prime', 'Atkinson Hyperlegible']
export const colors = [
  { value: '#d3d3d3', name: 'Light gray' }, { value: '#ffffff', name: 'White' }, { value: '#ffe27a', name: 'Yellow' },
  { value: '#bfe3ff', name: 'Blue' }, { value: '#c9f2c7', name: 'Green' },
]
export const secondNames: Record<SubtitleLook['second'], string> = {
  smallerAbove: 'Smaller, above', sameAbove: 'Same size, above', smallerBelow: 'Smaller, below', sameBelow: 'Same size, below',
}
export const isSmaller = (look: SubtitleLook) => look.second.startsWith('smaller')
export const isBelow = (look: SubtitleLook) => look.second.endsWith('Below')

const borders = { none: '0', black: '0.14em rgb(0 0 0 / 90%)', thick: '0.28em #000' }
const shadows = { none: 'none', subtle: '0 0.04em 0.14em rgb(0 0 0 / 45%)', strong: '0 0.05em 0.1em rgb(0 0 0 / 90%), 0 0 0.35em rgb(0 0 0 / 80%)' }
const backgrounds = { none: 'none', soft: 'rgb(0 0 0 / 45%)', solid: 'rgb(0 0 0 / 85%)' }

const smallest = { main: 14, second: 12 }
/** In pixels, for a picture this tall. */
export const textSize = (look: SubtitleLook, slot: SubtitleSlot, pictureHeight: number) =>
  Math.max(smallest[slot], (pictureHeight * sizes[look.size] * (slot === 'second' && isSmaller(look) ? 0.85 : 1)) / 100)

/** Pictures from a disc are as large as the disc wants at "small". */
export const pictureScale = (look: SubtitleLook) => sizes[look.size] / sizes.small

// Nastaliq hangs from its line, and needs more room than other letters.
const urduSpacing = 2.1
export const spacing = (look: SubtitleLook, isUrdu: boolean) => (isUrdu ? Math.max(look.lineSpacing, urduSpacing) : look.lineSpacing)

export function textStyle(look: SubtitleLook, slot: SubtitleSlot, pictureHeight: number, isUrdu: boolean): CSSProperties {
  // A font without Arabic letters leaves those to the next in line.
  const arabic = isUrdu ? '"Noto Nastaliq Urdu", "Urdu Typesetting", "Geeza Pro"' : '"Geeza Pro", "Segoe UI"'
  return {
    fontFamily: `"${look.font.replace(/["\\]/g, '')}", ${arabic}, system-ui, sans-serif`,
    fontSize: textSize(look, slot, pictureHeight), fontWeight: look.bold ? 700 : 400, lineHeight: spacing(look, isUrdu), color: look.color,
    WebkitTextStroke: borders[look.border], textShadow: shadows[look.shadow],
    ...(look.background !== 'none' && { background: backgrounds[look.background], padding: '0.1em 0.45em', borderRadius: '0.2em' }),
  }
}

const count = (text: string, letters: RegExp) => text.match(letters)?.length ?? 0

/** By most of its letters, so a leading question mark or an English name does not turn the line around. */
export const isRightToLeft = (text: string): boolean =>
  count(text, /[\p{Script=Arabic}\p{Script=Hebrew}\p{Script=Syriac}\p{Script=Thaana}]/gu) > count(text, /[\p{Script=Latin}\p{Script=Cyrillic}\p{Script=Greek}]/gu)

/** The track says so, or letters that Urdu has and Arabic and Persian do not. Files often name the wrong language. */
export function isUrdu(language: string | null, cues: Cue[]): boolean {
  if (/^ur(d|$|[-_])/i.test(language ?? '')) return true
  if (/^(ar|ara|fa|fas|per|ps|pus)([-_]|$)/i.test(language ?? '')) return false
  return cues.slice(0, 50).some(({ body }) => body.type === 'text' && body.runs.some(({ text }) => /[ٹڈڑںے]/.test(text)))
}

/** Something to look at while the look is being chosen and nobody speaks. */
export const sampleCue: Cue = {
  id: -1, start: 0, end: Infinity,
  body: { type: 'text', align: 2, runs: [{ text: 'We walked until the road gave up on us.', bold: false, italic: false, underline: false, color: null }] },
}
