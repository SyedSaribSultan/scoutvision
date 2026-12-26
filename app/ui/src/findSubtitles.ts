// Looking for subtitles on the web: asked once when the page opens, and what to say about the answer.
import { useCallback, useEffect, useRef, useState } from 'react'
import type { FoundSubtitle, SubtitleSearch, SubtitleSource, SubtitleTrouble } from './contract'
import { languageName } from './format'
import { useActions, useUi } from './hooks'

/** What happened, what to do about it, and the button that does it. */
export const subtitleTroubles: Record<SubtitleTrouble, [title: string, text: string, button: 'again' | 'switch' | 'key' | null]> = {
  off: ['Looking online is switched off.', 'When it is on, the subtitle service learns which film you are looking for.', 'switch'],
  noKey: ['Films need a key from OpenSubtitles, and this app has none yet.', 'Subtitles for series work without it. The key goes into the file opensubtitles-key.txt.', 'key'],
  wrongKey: ['OpenSubtitles does not accept the key of this app.', 'Check the file opensubtitles-key.txt.', 'key'],
  limit: ["Today's free subtitles from OpenSubtitles are used up.", 'There are more tomorrow.', null],
  noAnswer: ['The subtitle service did not answer.', 'Check your internet connection.', 'again'],
  unusable: ['This subtitle file is damaged.', 'Try another one.', 'again'],
}

export const sourceNames: Record<SubtitleSource, string> = { subvault: 'Subvault', openSubtitles: 'OpenSubtitles.com' }

export const foundName = ({ language, isHearingImpaired }: FoundSubtitle) => `${languageName(language) ?? 'Unknown language'}${isHearingImpaired ? ', sounds described' : ''}`

export function foundNote({ fit, release }: FoundSubtitle): string {
  if (fit === 'file') return 'Fits this file exactly'
  return fit === 'release' ? 'Same release as your file' : release || 'Release not known'
}

/** "English and Urdu", or "English or Urdu". */
export function languageList(codes: string[], joined: 'and' | 'or'): string {
  const names = codes.map(languageName).filter((name) => name !== null)
  return new Intl.ListFormat('en', { type: joined === 'and' ? 'conjunction' : 'disjunction' }).format(names) || 'your languages'
}

export function useFindSubtitles() {
  const { findSubtitles, takeSubtitle, changeSettings } = useActions()
  const languages = useUi((ui) => ui.settings?.subtitleLanguages) ?? []
  const [answer, setAnswer] = useState<SubtitleSearch | null>(null)
  /** The id of the one on its way. */
  const [taking, setTaking] = useState<string | null>(null)
  const isHere = useRef(true)

  const look = useCallback(async () => {
    setAnswer(null)
    const found = await findSubtitles()
    if (isHere.current) setAnswer(found)
  }, [findSubtitles])
  useEffect(() => {
    isHere.current = true
    void look()
    return () => { isHere.current = false }
  }, [look])

  return {
    answer, taking, languages, look,
    async take({ id }: FoundSubtitle) {
      setTaking(id)
      const trouble = await takeSubtitle(id)
      if (!isHere.current) return
      setTaking(null)
      if (trouble) setAnswer((answer) => answer && { ...answer, trouble })
    },
    async switchOn() {
      await changeSettings({ onlineSubtitles: true })
      await look()
    },
  }
}
