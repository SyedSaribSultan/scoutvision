// Invented films for the pretend player, with track lists like those of real discs.
import type { AudioTrack, Chapter, Cue, Film, Picture, RecentFilm, Sound, SubtitleTrack, TextRun, View } from '../contract'

export interface PretendFilm {
  film: Film
  duration: number
  picture: Picture
  sound: Sound
  audio: AudioTrack[]
  subtitles: SubtitleTrack[]
  subtitleId: number | null
  chapters: Chapter[]
}

let nextId = 0
const audio = (language: string, codec: string, channels: number, more: Partial<AudioTrack> = {}): AudioTrack => ({
  id: ++nextId, title: null, language, codec, profile: null, channels, objects: null, isDefault: false, isCommentary: false, isDescription: false, ...more,
})
const subtitle = (language: string | null, codec: string, more: Partial<SubtitleTrack> = {}): SubtitleTrack => ({
  id: ++nextId, title: null, language, codec, kind: codec === 'pgs' ? 'picture' : 'text',
  isDefault: false, isForced: false, isHearingImpaired: false, isExternal: false, ...more,
})
const chapters = (duration: number, titles: string[]): Chapter[] =>
  titles.map((title, i) => ({ title, start: i === 0 ? 0 : Math.round((duration * (i + ((i * 7) % 5) / 10)) / titles.length) }))
const film = (id: string, path: string, title: string, subtitle: string | null): Film => ({ id, path: `/Users/you/Movies/${path}`, title, subtitle })

const salt: PretendFilm = {
  film: film('salt', 'Salt Country/Salt.Country.2021.2160p.UHD.BluRay.REMUX.DV.HEVC.TrueHD.7.1.Atmos.mkv', 'Salt Country', '2021'),
  duration: 9960,
  picture: { width: 3840, height: 2160, frameRate: 23.976, bitDepth: 10, codec: 'hevc', source: 'dolbyVision', dolbyVisionProfile: '7', shown: 'dolbyVision' },
  sound: { delivery: 'lossless', detail: 'TRUEHD → FLAC bridge' },
  audio: [
    audio('eng', 'truehd', 8, { title: 'TrueHD Atmos 7.1', objects: 'atmos', isDefault: true }),
    audio('eng', 'ac3', 6, { title: 'Dolby Digital 5.1 @ 640 kbps' }),
    audio('ita', 'ac3', 6, { title: 'Italiano Dolby Digital 5.1' }),
    audio('eng', 'ac3', 2, { title: 'Commentary by Director Marianne Oakenfield and the Camera Crew', isCommentary: true }),
  ],
  subtitles: [
    subtitle('eng', 'pgs'), subtitle('eng', 'pgs', { title: 'English SDH', isHearingImpaired: true }), subtitle('eng', 'pgs', { title: 'Forced', isForced: true }),
    subtitle('ita', 'pgs'), subtitle('fre', 'pgs', { title: 'French (Canadian)' }), subtitle('spa', 'pgs', { title: 'Spanish (Latin American)' }),
    subtitle('eng', 'subrip', { title: 'Salt.Country.2021.eng.srt', isExternal: true }),
  ],
  subtitleId: null,
  chapters: chapters(9960, ['Opening', 'The White Road', 'A New Name', 'First Lessons', 'Night Crossing', 'The Storm', 'Across the Flats', 'Two Houses', 'The Well', 'Old Promises', 'Water', 'Gathering', 'The Last Mile', 'End Credits']),
}

const harbour: PretendFilm = {
  film: film('harbour', 'Harbour.Lights.2019.2160p.mkv', 'Harbour Lights', '2019'),
  duration: 7937,
  picture: { width: 3840, height: 1608, frameRate: 24, bitDepth: 10, codec: 'hevc', source: 'hdr10plus', dolbyVisionProfile: null, shown: 'hdr10' },
  sound: { delivery: 'heights', detail: 'TRUEHD Atmos → PCM 7.1.4' },
  audio: [
    audio('eng', 'truehd', 8, { objects: 'atmos', isDefault: true }), audio('eng', 'dts', 8, { profile: 'DTS-HD MA' }), audio('chi', 'eac3', 6),
    audio('eng', 'aac', 2, { isDescription: true }),
  ],
  subtitles: [
    subtitle('eng', 'subrip', { title: 'English (Forced)', isForced: true, isDefault: true }), subtitle('eng', 'subrip'),
    subtitle('eng', 'ass', { isHearingImpaired: true }), subtitle('chi', 'subrip', { title: 'Simplified' }), subtitle('chi', 'subrip', { title: 'Traditional' }), subtitle('eng', 'pgs'),
  ],
  subtitleId: null,
  chapters: chapters(7937, Array.from({ length: 12 }, (_, i) => `Chapter ${i + 1}`)),
}
harbour.subtitleId = harbour.subtitles[0]!.id

const episode = (id: string, n: number): PretendFilm => ({
  film: film(id, `Northbound/Season 1/Northbound.S01E0${n}.2160p.WEB-DL.mkv`, 'Northbound', `Season 1, episode ${n}: The Long Way Round the Mountain`),
  duration: 1980 + n * 23,
  picture: { width: 3840, height: 1608, frameRate: 23.976, bitDepth: 10, codec: 'hevc', source: 'hdr10', dolbyVisionProfile: null, shown: 'hdr10' },
  sound: { delivery: 'untouched', detail: 'EAC3 Atmos stream copy' },
  audio: [audio('eng', 'eac3', 6, { objects: 'atmos', isDefault: true }), audio('ger', 'eac3', 6), audio('jpn', 'aac', 2)],
  subtitles: [subtitle('eng', 'subrip'), subtitle('eng', 'subrip', { title: 'SDH', isHearingImpaired: true }), subtitle('ger', 'subrip'), subtitle('eng', 'pgs')],
  subtitleId: null,
  chapters: [],
})

/** An episode whose chapters name its opening. */
const named: PretendFilm = {
  ...episode('north-named', 4),
  chapters: [{ title: 'Recap', start: 0 }, { title: 'Intro/Opening', start: 62 }, { title: 'Main Episode', start: 141 }, { title: 'Credits', start: 1890 }],
}

/** A film with more languages than a menu can hold. */
const many: PretendFilm = {
  ...harbour, film: film('harbour-many', 'Harbour.Lights.Many.mkv', 'Harbour Lights', '2019'),
  audio: ['eng', 'chi', 'fre', 'ger', 'hin', 'ita', 'jpn', 'kor', 'por', 'rus', 'spa', 'tur'].map((code) => audio(code, 'eac3', 6)),
  subtitles: ['ara', 'bul', 'chi', 'cze', 'dan', 'dut', 'eng', 'fin', 'fre', 'ger', 'gre', 'heb', 'hun', 'ind', 'ita', 'jpn', 'kor', 'nor', 'pol', 'por', 'rum', 'spa', 'swe', 'tha', 'tur']
    .map((code) => subtitle(code, 'subrip')),
}
many.subtitleId = many.subtitles[21]!.id

export const films = { salt, harbour, 'north-3': episode('north-3', 3), north: episode('north', 4), 'north-5': episode('north-5', 5), 'north-named': named, many }
export type FilmName = keyof typeof films

const stills = import.meta.glob<string>('./stills/*.jpg', { eager: true, query: '?url', import: 'default' })
export const stillAt = (name: string): string | null => stills[`./stills/${name}.jpg`] ?? null
export const stillOf = (film: Film): string | null => stillAt(film.id.split('-')[0]!)
const recentFilm = (film: Film, position: number, duration: number, day: number): RecentFilm => ({
  ...film, position, duration, watchedAt: `2026-12-${String(day).padStart(2, '0')}T21:00:00Z`, still: stillOf(film),
})

export const recentFilms: RecentFilm[] = [
  recentFilm(salt.film, 4210, salt.duration, 21),
  recentFilm(films.north.film, 1405, films.north.duration, 20),
  recentFilm(harbour.film, 600, harbour.duration, 18),
  recentFilm(film('orchard', 'The.Glass.Orchard.mkv', 'The Glass Orchard', null), 4890, 8012, 14),
  recentFilm(film('low', 'Low.Tide.2020.mkv', 'Low Tide', '2020'), 5600, 5890, 12),
  recentFilm(film('night', 'Night.Signal.mkv', 'Night Signal', null), 95, 7010, 9),
  // No still, and a name too long for its card.
  recentFilm(film('long', 'holiday.mov', 'Our summer holiday by the lake, second week, all the clips joined together', null), 1200, 5400, 2),
]

// Subtitles

const run = (text: string, more: Partial<TextRun> = {}): TextRun => ({ text, bold: false, italic: false, underline: false, color: null, ...more })
const lines: TextRun[][] = [
  [run('Did you hear that?')],
  [run('It came from the other side of the hill.\nWe should wait for the others.')],
  [run('No. ', { italic: true }), run('We go now.')],
  [run('[wind rising]', { italic: true })],
  [run('- Are you sure?\n- Not at all.')],
  [run('Then stay close, and '), run('do not', { bold: true }), run(' look down.')],
]
const longLine = [run('When the lights go out across the valley, everyone who still remembers the old road will know which way to walk.')]
const styledLine = [run('Then stay '), run('close', { italic: true }), run(', and '), run('do not', { bold: true }), run(' look '), run('down', { color: '#ffd84d', underline: true }), run('.')]
const german = [run('Es kam von der anderen Seite des Hügels.\nWir sollten auf die anderen warten.')]

const text = (id: number, start: number, end: number, runs: TextRun[], align = 2): Cue => ({ id, start, end, body: { type: 'text', runs, align } })
const picture = (id: number, start: number, end: number, words: string): Cue => ({
  id, start, end, body: { type: 'picture', src: drawn(words), x: 0.25, y: 0.84, width: 0.5, height: 0.1 },
})

const drawings = new Map<string, string>()
/** A picture of the words, the way a disc stores them. */
function drawn(words: string): string {
  const known = drawings.get(words)
  if (known) return known
  const canvas = document.createElement('canvas')
  canvas.width = 1920
  canvas.height = 216
  const pen = canvas.getContext('2d')
  // Unit tests run without a canvas.
  if (!pen) return 'data:image/gif;base64,R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7'
  pen.font = '600 88px Helvetica, Arial, sans-serif'
  pen.textAlign = 'center'
  pen.textBaseline = 'middle'
  pen.lineWidth = 14
  pen.lineJoin = 'round'
  pen.strokeStyle = '#000'
  pen.fillStyle = '#e6e6e6'
  pen.strokeText(words, 960, 108, 1880)
  pen.fillText(words, 960, 108, 1880)
  const src = canvas.toDataURL('image/png')
  drawings.set(words, src)
  return src
}

const languageMarks: Record<string, string> = { ger: '(DE) ', ita: '(IT) ', chi: '(ZH) ', fre: '(FR) ', spa: '(ES) ' }

/** Four seconds of words, one of quiet, through the whole film. */
export function cuesFor(track: SubtitleTrack | undefined, duration: number): Cue[] {
  if (!track) return []
  const mark = languageMarks[track.language ?? ''] ?? ''
  return Array.from({ length: Math.floor(duration / 5) }, (_, i) => {
    const runs = mark ? [run(mark), ...lines[i % lines.length]!] : lines[i % lines.length]!
    const start = i * 5
    return track.kind === 'picture'
      ? picture(i, start, start + 4, runs.map(({ text }) => text).join('').replace('\n', ' '))
      : text(i, start, start + 4, runs)
  })
}

const always = (runs: TextRun[], align = 2, id = 1) => text(id, 0, 1e6, runs, align)
const alwaysPicture = (words: string) => picture(1, 0, 1e6, words)

/** Subtitles for design checks: they stay for the whole film. */
export const subtitleScenes = {
  off: () => ({ main: [], second: [] }),
  text: () => ({ main: [always(lines[1]!)], second: [] }),
  one: () => ({ main: [always([run('We walked until the road gave up on us.')])], second: [] }),
  urdu: () => ({ main: [always([run('کیا تم واپس آؤ گے؟')])], second: [always([run('Will you come back?')])] }),
  styled: () => ({ main: [always(styledLine)], second: [] }),
  long: () => ({ main: [always(longLine)], second: [] }),
  picture: () => ({ main: [alwaysPicture('It came from the other side of the hill.')], second: [] }),
  two: () => ({ main: [always(lines[1]!)], second: [always(german)] }),
  'two-pictures': () => ({ main: [alwaysPicture('It came from the hill.')], second: [alwaysPicture('Es kam vom Hügel.')] }),
  'text-over-picture': () => ({ main: [alwaysPicture('It came from the hill.')], second: [always(lines[4]!)] }),
  'picture-over-text': () => ({ main: [always(lines[4]!)], second: [alwaysPicture('Es kam vom Hügel.')] }),
  corners: () => ({ main: Array.from({ length: 9 }, (_, i) => always([run(`Place ${i + 1}`)], i + 1, i + 1)), second: [] }),
} satisfies Record<string, () => { main: Cue[]; second: Cue[] }>
export type SubtitleScene = keyof typeof subtitleScenes

const view = (film: Film, startedAt: string, minutes: number, more: Partial<View> = {}): View =>
  ({ film, still: stillOf(film), startedAt, seen: minutes * 60, finished: false, time: 0, ...more })

/** Evenings before the pretend now, which is the present moment. */
export function pretendHistory(): View[] {
  const at = (daysAgo: number, hour: number) => {
    const day = new Date()
    // Late at night the evening before is still today.
    if (day.getHours() < 5) day.setDate(day.getDate() - 1)
    day.setDate(day.getDate() - daysAgo)
    day.setHours(hour, 0, 0, 0)
    return day.toISOString()
  }
  return [
    view(salt.film, at(0, 21), 48),
    view(films.north.film, at(1, 22), 33, { finished: true, time: 1 }),
    view(films['north-3'].film, at(1, 21), 33, { finished: true, time: 1 }),
    view(film('low', 'Low.Tide.2020.mkv', 'Low Tide', '2020'), at(1, 19), 98, { finished: true, time: 1 }),
    view(harbour.film, at(5, 20), 132, { finished: true, time: 2 }),
    view(film('night', 'Night.Signal.mkv', 'Night Signal', null), at(5, 18), 12),
  ]
}
