// "What did they say?": which subtitles to show for a moment after a skip back.
import type { AudioTrack, SubtitleTrack } from './contract'
import { languageName } from './format'

/** In a language the viewer reads, or else the one being spoken. Null when there is nothing fitting. */
export function briefTrack(tracks: SubtitleTrack[], languages: string[], spoken: AudioTrack | undefined): SubtitleTrack | null {
  const full = tracks.filter((track) => !track.isForced)
  const wanted = [...languages, spoken?.language ?? null].map(languageName).filter((name) => name !== null)
  const rank = (track: SubtitleTrack) => wanted.indexOf(languageName(track.language) ?? '')
  const fitting = full.filter((track) => rank(track) >= 0)
  // Text is there at once. Descriptions of sounds are not what was asked.
  const best = fitting.sort((a, b) => rank(a) - rank(b) || Number(a.isHearingImpaired) - Number(b.isHearingImpaired) || Number(a.kind === 'picture') - Number(b.kind === 'picture'))[0]
  if (best) return best
  return full.length === 1 && !languageName(full[0]!.language) ? full[0]! : null
}
