// What the pretend shell answers when someone looks for subtitles online.
import type { FoundSubtitle, SubtitleSearch, SubtitleTrouble } from '../contract'

const one = (id: string, language: string, release: string, fit: FoundSubtitle['fit'] = 'other', isHearingImpaired = false): FoundSubtitle => ({ id, language, release, fit, isHearingImpaired })
const found = [
  one('os1', 'eng', '', 'file'), one('os2', 'eng', '2160p.BluRay-NORTH', 'release'), one('os3', 'eng', 'BluRay.2160p.FraMeSToR', 'other', true), one('os4', 'eng', 'WEB-DL.1080p'),
  one('os5', 'eng', 'WEBRip-ION10, WEBRip-ION265, WEB-AFG, WEB.720p-GGEZ, WEB.1080p-CAKES'), one('os6', 'urd', 'WEB-DL.1080p'), one('os7', 'urd', 'BluRay.720p'), one('os8', 'urd', ''),
]
const trouble = (trouble: SubtitleTrouble): SubtitleSearch => ({ found: [], source: null, trouble })

/** Null never answers. */
export const finds = {
  found: { found, source: 'openSubtitles', trouble: null }, few: { found: found.slice(1, 3), source: 'subvault', trouble: null }, looking: null, none: { found: [], source: 'subvault', trouble: null },
  off: trouble('off'), 'no-key': trouble('noKey'), 'wrong-key': trouble('wrongKey'), limit: trouble('limit'), 'no-answer': trouble('noAnswer'), damaged: { found, source: 'openSubtitles', trouble: 'unusable' },
} satisfies Record<string, SubtitleSearch | null>
export type FindName = keyof typeof finds
