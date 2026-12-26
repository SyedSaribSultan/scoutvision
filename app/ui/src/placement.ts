// Where the video picture sits in the window, and where subtitles go on it. All in pixels.
import type { Cue } from './contract'

export interface Size { width: number; height: number }
export interface Box extends Size { left: number; top: number }

/** The picture fills the window in one direction and is centred in the other. */
export function videoBox(window: Size, picture: Size | null): Box {
  if (!picture?.width || !picture.height) return { left: 0, top: 0, ...window }
  const scale = Math.min(window.width / picture.width, window.height / picture.height)
  const width = picture.width * scale
  const height = picture.height * scale
  return { left: (window.width - width) / 2, top: (window.height - height) / 2, width, height }
}

/** How far text keeps from the picture's edge, so it clears that edge and the controls over it. */
export const textInset = (box: Box, blackBar: number, controls: number, rest = box.height * 0.05) =>
  Math.max(rest, controls ? controls - blackBar + box.height * 0.02 : rest)

/** Text in the black bar begins right below the picture, two lines deep when they fit. Null when not even one does. */
export function barInset(blackBar: number, line: number): number | null {
  const margin = line * 0.2
  return blackBar < line + margin * 2 ? null : -Math.min(blackBar - margin, line * 2 + margin)
}

export interface PlacedPicture extends Box { cue: Cue; src: string }

/** The viewer's own size and height. `lift` is in pixels. */
export interface PictureLook { scale: number; lift: number }

function scaled(cues: Cue[], box: Box, floor: number, look: PictureLook): PlacedPicture[] {
  return cues.flatMap((cue) => {
    if (cue.body.type !== 'picture') return []
    const { src, x, y, width, height } = cue.body
    const isLow = y + height / 2 > 0.5
    // Whole pictures full of signs are placed on what they name, so only lines of speech change.
    const isLine = height < 0.4
    const scale = isLine ? Math.min(look.scale, 0.96 / width) : 1
    const placed = { cue, src, left: 0, top: 0, width: width * scale * box.width, height: height * scale * box.height }
    placed.left = Math.min(Math.max((x + width / 2) * box.width - placed.width / 2, 0), box.width - placed.width)
    // Grows away from the edge it is at.
    placed.top = isLow ? (y + height) * box.height - placed.height - (isLine ? look.lift : 0) : y * box.height
    // Only what sits low on the picture can be under the controls.
    if (isLow) placed.top = Math.max(0, Math.min(placed.top, floor - placed.height))
    return [placed]
  })
}

/**
 * Places picture cues, measured from the picture's top left corner.
 * `floor` is the lowest line anything may touch. `mainTextTop` is the top of the main slot's text, if it shows text low down.
 * The second slot moves above whatever the main slot shows in the same place, or below it when there is no room above.
 */
export function placePictures(main: Cue[], second: Cue[], box: Box, floor: number, mainTextTop: number | null, look: PictureLook = { scale: 1, lift: 0 }) {
  const gap = box.height * 0.01
  const mainPictures = scaled(main, box, floor, look)
  const taken = mainPictures.map(({ top, height }) => ({ top, bottom: top + height }))
  if (mainTextTop !== null) taken.push({ top: mainTextTop, bottom: floor })
  const secondPictures = scaled(second, box, floor, look).map((picture) => {
    const hits = taken.filter(({ top, bottom }) => picture.top < bottom && picture.top + picture.height > top)
    if (!hits.length) return picture
    const above = Math.min(...hits.map((hit) => hit.top)) - gap - picture.height
    return { ...picture, top: above >= 0 ? above : Math.max(...hits.map((hit) => hit.bottom)) + gap }
  })
  return { main: mainPictures, second: secondPictures }
}

/** Centres something on a point, but keeps all of it inside the window. Returns its left edge. */
export const leftInWindow = (centre: number, width: number, windowWidth: number, margin = 12) =>
  Math.max(margin, Math.min(centre - width / 2, windowWidth - margin - width))
