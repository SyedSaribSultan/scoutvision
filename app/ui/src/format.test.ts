import { expect, test } from 'vitest'
import type { AudioTrack, Picture, SubtitleTrack } from './contract'
import {
  audioName, clock, delayName, errorText, folderName, languageName, nameTracks, oneLine, pictureFormat, pictureFrames, pictureShown, pictureTags, placeTags, soundDelivered,
  soundFormat, spokenTime, subtitleName, timeLeft,
} from './format'
import { describeDrop, fileKind } from './files'

const audio = (more: Partial<AudioTrack>): AudioTrack => ({
  id: 1, title: null, language: 'eng', codec: 'ac3', profile: null, channels: 6, objects: null, isDefault: false, isCommentary: false, isDescription: false, ...more,
})
const subtitle = (more: Partial<SubtitleTrack>): SubtitleTrack => ({
  id: 1, title: null, language: 'eng', codec: 'subrip', kind: 'text', isDefault: false, isForced: false, isHearingImpaired: false, isExternal: false, ...more,
})
const audioLine = (more: Partial<AudioTrack>) => oneLine(audioName(audio(more)))
const subtitleLine = (more: Partial<SubtitleTrack>) => oneLine(subtitleName(subtitle(more)))

test('times', () => {
  expect([clock(0), clock(65.9), clock(3723), clock(65, true), clock(-3)]).toEqual(['0:00', '1:05', '1:02:03', '0:01:05', '0:00'])
  expect([timeLeft(3120), timeLeft(4300), timeLeft(3600), timeLeft(20), timeLeft(0)]).toEqual(['52 min left', '1 h 12 min left', '1 h left', '1 min left', '0 min left'])
  expect([spokenTime(3661), spokenTime(0), spokenTime(120)]).toEqual(['1 hour 1 minute 1 second', '0 seconds', '2 minutes'])
  expect([delayName(0), delayName(0.1 + 0.2), delayName(-0.5)]).toEqual(['On time', '0.3 s later', '0.5 s earlier'])
})

test('languages from every kind of code', () => {
  expect(['eng', 'en', 'fre', 'fra', 'ger', 'chi', 'per', 'jpn', 'ita'].map(languageName))
    .toEqual(['English', 'English', 'French', 'French', 'German', 'Chinese', 'Persian', 'Japanese', 'Italian'])
  expect(['und', '', null, 'x!'].map(languageName)).toEqual([null, null, null, null])
})

test('audio tracks in plain words', () => {
  expect(audioLine({ codec: 'truehd', channels: 8, objects: 'atmos', title: 'TrueHD Atmos 7.1' })).toBe('English, Atmos 7.1')
  expect(audioLine({ title: 'Dolby Digital 5.1 @ 640 kbps' })).toBe('English, Dolby Digital 5.1')
  expect(audioLine({ codec: 'dts', profile: 'DTS-HD MA', channels: 8, title: 'DTS-HD MA 7.1' })).toBe('English, DTS-HD Master Audio 7.1')
  expect(audioLine({ codec: 'dts', profile: 'DTS-HD MA', channels: 8, objects: 'dtsx' })).toBe('English, DTS:X 7.1')
  expect(audioLine({ codec: 'aac', channels: 2, title: 'Stereo' })).toBe('English, Stereo')
  expect(audioLine({ channels: 2, isCommentary: true, title: 'Director’s commentary' })).toBe('Director’s commentary, Stereo')
  expect(audioLine({ channels: 2, isCommentary: true, title: 'Commentary' })).toBe('English commentary, Stereo')
  expect(audioLine({ isDescription: true })).toBe('English, Picture described')
  expect(audioLine({ language: 'ita', title: 'Italiano Dolby Digital 5.1' })).toBe('Italian, Dolby Digital 5.1')
  expect(audioLine({ language: 'eng', title: 'ENG / DD5.1' })).toBe('English, Dolby Digital 5.1')
  expect(audioLine({ language: null })).toBe('Unknown language, Dolby Digital 5.1')
  expect(audioLine({ title: 'Theatrical mix' })).toBe('English, Theatrical mix, Dolby Digital 5.1')
  expect(soundFormat(audio({ codec: 'truehd', channels: 8, objects: 'atmos' }))).toBe('Dolby TrueHD Atmos 7.1')
})

test('subtitles in plain words', () => {
  expect(subtitleLine({})).toBe('English')
  expect(subtitleLine({ title: 'English (Forced)', isForced: true })).toBe('English, Foreign parts only')
  expect(subtitleLine({ title: 'English SDH', isHearingImpaired: true })).toBe('English, Sounds described')
  expect(subtitleLine({ language: 'spa', title: 'Spanish (Latin American)' })).toBe('Spanish, Latin American')
  expect(subtitleLine({ language: 'chi', title: 'Simplified' })).toBe('Chinese, Simplified')
  expect(subtitleLine({ language: null, title: 'my film.srt', isExternal: true })).toBe('my film.srt, From a file')
})

test('tracks that read the same get a number', () => {
  const tracks = [subtitle({ id: 1 }), subtitle({ id: 2 }), subtitle({ id: 3, isHearingImpaired: true })]
  expect(nameTracks(tracks, subtitleName).map(({ label }) => label)).toEqual(['English', 'English 2', 'English'])
})

test('the truth about the picture', () => {
  const picture: Picture = { width: 3840, height: 2160, frameRate: 24000 / 1001, bitDepth: 10, codec: 'hevc', source: 'dolbyVision', dolbyVisionProfile: '7', shown: 'hdr10' }
  expect(pictureShown(picture)).toBe('Shown in HDR10')
  expect(pictureFormat(picture)).toBe('Dolby Vision, profile 7, HEVC')
  expect(pictureFrames(picture)).toBe('23.976 a second')
  expect(pictureFrames({ ...picture, frameRate: 0 })).toBeNull()
  expect(pictureFormat({ ...picture, source: 'sdr', dolbyVisionProfile: null, codec: 'h264' })).toBe('Standard range, H.264')
})

test('the truth about the sound: a lossless Atmos track without its heights says so', () => {
  const atmos = audio({ codec: 'truehd', channels: 8, objects: 'atmos' })
  const says = (delivery: Parameters<typeof soundDelivered>[0]['delivery'], track = atmos) => soundDelivered({ delivery, detail: '' }, track)
  expect(says('untouched')).toBe('Atmos, sent untouched')
  expect(says('lossless')).toBe('Full quality 7.1, without Atmos heights')
  expect(says('heights')).toBe('Atmos, with height sound')
  expect(says('lossless', audio({ codec: 'flac', channels: 2 }))).toBe('Full quality')
  expect(says('reencoded', audio({ codec: 'dts' }))).toBe('DTS, converted with a little loss')
  expect(says('none')).toBe('No sound')
})

test('files and folders', () => {
  expect(folderName('/Users/someone/Movies/Just Suppose/a.mkv')).toBe('Movies / Just Suppose')
  expect(folderName('/Volumes/Films/a.mkv')).toBe('Films')
  expect(folderName('C:\\Users\\someone\\Downloads\\Movies & TV\\a.mkv')).toBe('Downloads / Movies & TV')
  expect(folderName('D:\\Films\\a.mkv')).toBe('D: / Films')
  expect(['a.MKV', 'b.srt', 'c.pdf', 'folder'].map(fileKind)).toEqual(['film', 'subtitle', 'other', 'other'])
  expect(describeDrop(['/x/b.srt', '/x/a.mkv'], false)).toEqual({ kind: 'film', name: 'a.mkv' })
  expect(describeDrop(['/x/b.srt'], false).kind).toBe('subtitleWithoutFilm')
  expect(describeDrop(['/x/b.srt'], true).kind).toBe('subtitle')
})

test('every kind of error has words, and none repeats the engine’s', () => {
  for (const kind of ['notFound', 'cannotOpen', 'unsupported', 'interrupted', 'other'] as const) {
    const { title, reason } = errorText({ kind, message: 'AVERROR -1094995529' })
    expect(title + reason).not.toMatch(/AVERROR|undefined/)
  }
})

test('tags beside the title', () => {
  const picture: Picture = { width: 3840, height: 1608, frameRate: 24, bitDepth: 10, codec: 'hevc', source: 'dolbyVision', dolbyVisionProfile: '8.1', shown: 'dolbyVision' }
  expect(pictureTags(picture)).toEqual(['4K', 'Dolby Vision', 'HDR10', '10-bit', 'HEVC'])
  expect(pictureTags({ ...picture, dolbyVisionProfile: '5' })).toEqual(['4K', 'Dolby Vision', '10-bit', 'HEVC'])
  expect(pictureTags({ ...picture, width: 1920, height: 800, bitDepth: 0, codec: 'h264', source: 'sdr', dolbyVisionProfile: null })).toEqual(['1080p', 'H.264'])
  expect(placeTags('2016')).toEqual({ name: null, tags: ['2016'] })
  expect(placeTags('Season 1, episode 9: The Watcher: Part 2')).toEqual({ name: 'The Watcher: Part 2', tags: ['Season 1', 'Episode 9'] })
  expect(placeTags('Season 1, episodes 1 and 2')).toEqual({ name: null, tags: ['Season 1', 'Episodes 1 and 2'] })
  expect(placeTags('Episode 9')).toEqual({ name: null, tags: ['Episode 9'] })
  expect(placeTags(null)).toEqual({ name: null, tags: [] })
})
