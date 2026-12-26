// Turns facts from the player into words a person understands.
import type { AudioTrack, ErrorKind, Picture, PlayerError, Settings, Sound, SubtitleTrack } from './contract'

// Times

/** "1:02:03", or "2:03" for anything under an hour. `long` keeps the hour, so a changing time does not jump. */
export function clock(seconds: number, long = false): string {
  const total = Math.max(0, Math.floor(seconds))
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const two = (value: number) => String(value).padStart(2, '0')
  return hours || long ? `${hours}:${two(minutes)}:${two(total % 60)}` : `${minutes}:${two(total % 60)}`
}

/** "23:40", for a time on the computer's clock in milliseconds. */
export const wallClock = (time: number) => new Date(time).toTimeString().slice(0, 5)

const count = (value: number, unit: string) => `${value} ${unit}${value === 1 ? '' : 's'}`

/** "52 min left", "1 h 12 min left" */
export function timeLeft(seconds: number): string {
  const minutes = Math.ceil(Math.max(0, seconds) / 60)
  const hours = Math.floor(minutes / 60)
  return [hours && `${hours} h`, (minutes % 60 || !hours) && `${minutes % 60} min`, 'left'].filter(Boolean).join(' ')
}

/** "2 h 46 min" */
export const lengthName = (seconds: number) => timeLeft(seconds).replace(' left', '')

/** "1 hour 2 minutes 3 seconds", for screen readers. */
export function spokenTime(seconds: number): string {
  const total = Math.max(0, Math.floor(seconds))
  const parts = [[Math.floor(total / 3600), 'hour'], [Math.floor((total % 3600) / 60), 'minute'], [total % 60, 'second']] as const
  return parts.filter(([value]) => value).map(([value, unit]) => count(value, unit)).join(' ') || '0 seconds'
}

export const percent = (fraction: number) => `${Math.round(fraction * 100)}%`
export const speedName = (speed: number) => `${speed}×`

export function delayName(seconds: number): string {
  const steps = Math.round(seconds * 10) / 10
  return steps === 0 ? 'On time' : `${Math.abs(steps).toFixed(1)} s ${steps > 0 ? 'later' : 'earlier'}`
}

// Languages

const languages = new Intl.DisplayNames(['en'], { type: 'language', fallback: 'none' })
// Films use the older three letter codes for these. Intl only knows the newer ones.
const olderCodes: Record<string, string> = {
  alb: 'sq', arm: 'hy', baq: 'eu', bur: 'my', chi: 'zh', cze: 'cs', dut: 'nl', fre: 'fr', geo: 'ka', ger: 'de', gre: 'el',
  ice: 'is', mac: 'mk', mao: 'mi', may: 'ms', per: 'fa', rum: 'ro', slo: 'sk', tib: 'bo', wel: 'cy',
}

/** "English" for "eng", "en" or "en-US". Null when the file does not say. */
export function languageName(code: string | null): string | null {
  const clean = code?.trim().toLowerCase().replace('_', '-')
  if (!clean || ['und', 'mis', 'mul', 'zxx', 'qaa'].includes(clean)) return null
  try {
    return languages.of(olderCodes[clean] ?? clean) ?? null
  } catch {
    return null
  }
}

/** The language's name for itself, such as "Italiano". Track titles often use it. */
function ownName(code: string | null): string | null {
  if (!languageName(code)) return null
  const clean = olderCodes[code!.trim().toLowerCase()] ?? code!.trim().replace('_', '-')
  return new Intl.DisplayNames([clean], { type: 'language', fallback: 'none' }).of(clean) ?? null
}

// Tracks

const channelNames: Record<number, string> = { 1: 'mono', 2: 'stereo', 3: '2.1', 6: '5.1', 7: '6.1', 8: '7.1' }
const codecNames: Record<string, string> = {
  truehd: 'Dolby TrueHD', eac3: 'Dolby Digital Plus', ac3: 'Dolby Digital', dts: 'DTS', aac: 'AAC', flac: 'FLAC', opus: 'Opus',
  mp3: 'MP3', vorbis: 'Vorbis', alac: 'Apple Lossless', mp2: 'MP2', mlp: 'Dolby Lossless',
}

const layout = (channels: number) => channelNames[channels] ?? (channels > 0 ? count(channels, 'channel') : '')

function codecName({ codec, profile }: AudioTrack): string {
  if (codec.startsWith('pcm')) return 'PCM'
  if (/hd.?ma/i.test(profile ?? '')) return 'DTS-HD Master Audio'
  if (/hd.?hr/i.test(profile ?? '')) return 'DTS-HD High Resolution'
  return codecNames[codec] ?? codec.toUpperCase()
}

/** In full, for the details panel: "Dolby TrueHD Atmos 7.1" */
export function soundFormat(track: AudioTrack): string {
  const name = track.objects === 'dtsx' ? 'DTS:X' : track.objects === 'atmos' ? `${codecName(track)} Atmos` : codecName(track)
  return `${name} ${layout(track.channels)}`.trim()
}

const objectNames = { atmos: 'Atmos', dtsx: 'DTS:X' }

/** In short, for a menu row: "Atmos 7.1", "Dolby Digital 5.1", "Stereo" */
function shortFormat(track: AudioTrack): string {
  if (!track.objects && track.channels > 0 && track.channels <= 2) return track.channels === 1 ? 'Mono' : 'Stereo'
  return `${track.objects ? objectNames[track.objects] : codecName(track)} ${layout(track.channels)}`.trim()
}

// Words in a track title that only repeat what the name says already.
const soundWords =
  /\b((ddp?a?|aac|dts|opus|flac|truehd)[1-9]\.\d|dolby|digital|plus|true-?hd|atmos|surround|dts(-?(hd|x|es))?(:x)?|master audio|(hd[- ]?)?ma|hra?|e-?ac-?3|ac-?3|dd[p+]?|aac|flac|opus|pcm|lpcm|mp3|stereo|mono|default|original|audio|track|lossless|\d+(\.\d+)? ?(kbps|kb\/s|khz|bit|ch)|[1-9]\.[0-9](\.\d)?)(?!\w)\+?/gi
const subtitleWords = /\b(forced|sdh|cc|hi|full|pgs|srt|subrip|ass|ssa|vobsub|sup|subtitles?|subs?|default|closed captions|hearing impaired)\b/gi

/** The part of a track's title that says something new, or null. */
function titleAdds(title: string | null, code: string | null, known: RegExp): string | null {
  if (!title) return null
  const names = [languageName(code), ownName(code), code].filter((name) => name !== null).map((name) => name.replace(/[^\p{L}\p{N} ]/gu, '.'))
  const withoutLanguage = names.length ? title.replace(new RegExp(`(?<!\\p{L})(${names.join('|')})(?!\\p{L})`, 'giu'), ' ') : title
  const left = withoutLanguage
    .replace(known, ' ')
    .replace(/\(\s*\)|\[\s*\]/g, ' ')
    .replace(/\s+/g, ' ')
    .replace(/^[\s\-–|/,:.+@&]+|[\s\-–|/,:.+@&]+$/g, '')
  // "Spanish (Latin American)" leaves "(Latin American)".
  const bare = left.replace(/^[([](.*)[)\]]$/, '$1').trim()
  return /[\p{L}\p{N}]/u.test(bare) ? bare : null
}

export interface TrackName { /** "English" */ label: string; /** "Atmos 7.1", may be empty. */ note: string }

const words = (...parts: (string | false | null | undefined)[]) => parts.filter(Boolean).join(', ')
export const oneLine = ({ label, note }: TrackName) => words(label, note)

export function audioName(track: AudioTrack): TrackName {
  const language = languageName(track.language)
  const extra = titleAdds(track.title, track.language, soundWords)
  if (track.isCommentary) {
    // "Director's commentary" says it all. A bare "Commentary" needs its language.
    const label = extra && !/^commentary$/i.test(extra) ? (/commentary/i.test(extra) ? extra : `Commentary, ${extra}`) : `${language ?? ''} commentary`.trim()
    return { label: label.charAt(0).toUpperCase() + label.slice(1), note: shortFormat(track) }
  }
  if (track.isDescription) return { label: language ?? 'Unknown language', note: 'Picture described' }
  return { label: words(language, extra) || 'Unknown language', note: shortFormat(track) }
}

export function subtitleName(track: SubtitleTrack): TrackName {
  const language = languageName(track.language)
  // The title of a separate file is its file name.
  if (track.isExternal) return { label: language ?? track.title ?? 'Unknown language', note: 'From a file' }
  return {
    label: words(language, titleAdds(track.title, track.language, subtitleWords)) || 'Unknown language',
    note: words(track.isForced && 'Foreign parts only', track.isHearingImpaired && 'Sounds described'),
  }
}

/** Names for a whole list. Tracks that would read the same get a number. */
export function nameTracks<T>(tracks: T[], name: (track: T) => TrackName): TrackName[] {
  const seen = new Map<string, number>()
  return tracks.map(name).map((track) => {
    const line = oneLine(track)
    const nth = (seen.get(line) ?? 0) + 1
    seen.set(line, nth)
    return nth === 1 ? track : { ...track, label: `${track.label} ${nth}` }
  })
}

// The truth about picture and sound, for the details panel

const pictureNames: Record<Picture['source'], string> = {
  sdr: 'standard range', hdr10: 'HDR10', hdr10plus: 'HDR10+', hlg: 'HLG', dolbyVision: 'Dolby Vision',
}
const videoCodecs: Record<string, string> = { hevc: 'HEVC', h264: 'H.264', av1: 'AV1', vp9: 'VP9', mpeg2video: 'MPEG-2', vc1: 'VC-1', mpeg4: 'MPEG-4' }

/** What is on the screen now, which may be less than the file holds. */
export const pictureShown = ({ shown }: Picture) => `Shown in ${pictureNames[shown]}`
export const pictureSize = ({ width, height }: Picture) => `${width} × ${height}`
export const pictureFrames = ({ frameRate }: Picture) => (frameRate > 0 ? `${Number(frameRate.toFixed(3))} a second` : null)

/** What the file holds: "Dolby Vision, profile 7, HEVC" */
export function pictureFormat({ source, dolbyVisionProfile, codec }: Picture): string {
  const name = pictureNames[source]
  return words(name.charAt(0).toUpperCase() + name.slice(1), dolbyVisionProfile && `profile ${dolbyVisionProfile}`, videoCodecs[codec] ?? codec.toUpperCase())
}

// Tags beside the title: what the file holds. What is shown of it is in the details panel.

/** "2021" is one tag. "Season 1, episode 9: The Watcher" is two, and a name to read. */
export function placeTags(subtitle: string | null): { name: string | null; tags: string[] } {
  if (!subtitle) return { name: null, tags: [] }
  const [, season, episode, name] = /^(?:(Season \d+), )?(episodes? [^:]+)(?:: (.+))?$/i.exec(subtitle) ?? []
  if (!episode) return { name: null, tags: [subtitle] }
  return { name: name ?? null, tags: [...(season ? [season] : []), episode.charAt(0).toUpperCase() + episode.slice(1)] }
}

/** Goes by the wider side, because films without black bars are less tall. */
function sizeTag({ width, height }: Picture): string {
  const known = [[7600, 4300, '8K'], [3800, 2100, '4K'], [2500, 1400, '1440p'], [1900, 1060, '1080p'], [1260, 700, '720p']] as const
  return known.find(([w, h]) => width >= w || height >= h)?.[2] ?? `${height}p`
}

/** Dolby Vision often lies on top of a picture that is complete without it. */
function rangeTags({ source, dolbyVisionProfile: profile }: Picture): string[] {
  if (source === 'sdr') return []
  if (source !== 'dolbyVision') return [pictureNames[source]]
  const base = /^7|\.[16]$/.test(profile ?? '') ? ['HDR10'] : /\.4$/.test(profile ?? '') ? ['HLG'] : []
  return [pictureNames.dolbyVision, ...base]
}

export const pictureTags = (picture: Picture): string[] =>
  [sizeTag(picture), ...rangeTags(picture), picture.bitDepth > 0 ? `${picture.bitDepth}-bit` : '', videoCodecs[picture.codec] ?? picture.codec.toUpperCase()].filter(Boolean)
export const soundTag = (track: AudioTrack): string => shortFormat(track)

/** What reaches the speakers: "Atmos, sent untouched" */
export function soundDelivered({ delivery }: Sound, track: AudioTrack | undefined): string {
  const objects = track?.objects ? objectNames[track.objects] : null
  const name = objects ?? (track ? codecName(track) : 'Sound')
  const full = track && track.channels > 2 ? `Full quality ${layout(track.channels)}` : 'Full quality'
  switch (delivery) {
    case 'untouched': return `${name}, sent untouched`
    // The lossless way carries every channel, but not the height effects.
    case 'lossless': return objects ? `${full}, without ${objects} heights` : full
    case 'heights': return `${name}, with height sound`
    case 'reencoded': return `${name}, converted with a little loss`
    case 'decoded': return objects ? `Decoded, without ${objects} heights` : 'Decoded in full'
    case 'none': return 'No sound'
  }
}

/** What the viewer's own settings do to the sound, or null. */
export const soundChanged = ({ clearVoices, nightSound }: Settings): string | null => {
  const text = words(clearVoices !== 'off' && (clearVoices === 'more' ? 'voices much clearer' : 'voices clearer'), nightSound && 'night sound')
  return text ? text.charAt(0).toUpperCase() + text.slice(1) : null
}

/** The folder of a file, without the parts everyone's path begins with. */
export function folderName(path: string): string {
  // C: is where everyone's own files are on Windows. Another drive is worth naming.
  const parts = path.split(/[/\\]/).slice(0, -1).filter((part) => part && !/^c:$/i.test(part))
  const own = parts[0] === 'Users' ? parts.slice(2) : parts[0] === 'Volumes' ? parts.slice(1) : parts
  return own.join(' / ') || '/'
}

// Errors

const errorWords: Record<ErrorKind, { title: string; reason: string }> = {
  notFound: { title: 'This film is not where it was', reason: 'It may have been moved, renamed or deleted, or its drive is not connected.' },
  cannotOpen: { title: 'This film did not open', reason: 'The file may be damaged, or still downloading.' },
  unsupported: { title: 'ScoutVision cannot play this file', reason: 'It is made in a way this player does not know. Another copy may work.' },
  interrupted: { title: 'The film stopped', reason: 'The rest of the file could not be read. If it is on another drive, check that the drive is still connected.' },
  other: { title: 'Something went wrong', reason: 'The film could not go on. Trying again often helps.' },
}
export const errorText = ({ kind }: PlayerError) => errorWords[kind]
