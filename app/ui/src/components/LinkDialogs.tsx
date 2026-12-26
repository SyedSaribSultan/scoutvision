// Adding a film from a link: what it leads to, which films of a torrent to get, and the wait before it starts.
import { useState } from 'react'
import type { Arriving, Found, Picture } from '../contract'
import { fileName } from '../files'
import { lengthName, pictureTags } from '../format'
import { type ShownDialog, useActions } from '../hooks'
import { about, arrivingState, linkTroubles, sizeName } from '../sharing'
import { Dialog, Field, Main, Other } from './Dialog'

/** Waiting longer than this for a start without stops is worth a question. */
const SLOW = 60

export function LinkDialogs({ shown }: { shown: ShownDialog | null }) {
  switch (shown?.kind) {
    case 'link': return <AddLink link={shown.link} />
    case 'torrents': return <AboutTorrents from={shown.from} />
    case 'reading': return <Reading torrent={shown.torrent} seconds={shown.seconds} />
    case 'found': return shown.found.films.length > 1 ? <Choose key={shown.found.id} found={shown.found} /> : <OneFilm found={shown.found} picture={shown.picture} />
    case 'linkFailed': return <Failed title={linkTroubles[shown.why][0]} text={linkTroubles[shown.why][1]} again={shown.why !== 'already'} />
    case 'starting': return <Starting id={shown.id} film={shown.film} />
    default: return null
  }
}

function AddLink({ link: copied }: { link: string }) {
  const { readLink, closeDialog } = useActions()
  const [link, setLink] = useState(copied)
  return (
    <Dialog title="Add a link" submit={() => readLink({ link })} leave={closeDialog}
      buttons={<><Main disabled={!link.trim()}>Read the link</Main><Other onClick={closeDialog}>Cancel</Other></>}>
      <Field label="Link" value={link} change={setLink} placeholder="https:// or magnet:" autoFocus
        help={copied && link === copied ? 'Taken from what you copied.' : undefined} />
      <p>A link to a video, or a magnet link. Only use links you are allowed to download.</p>
    </Dialog>
  )
}

function AboutTorrents({ from }: { from: { link: string } | { path: string } | null }) {
  const { knowTorrents, dropLink } = useActions()
  return (
    <Dialog title="Torrents come from other people" submit={() => knowTorrents(from)} leave={dropLink} buttons={<><Main>Continue</Main><Other onClick={dropLink}>Cancel</Other></>}>
      <p>Their computers send you the film. They can see your internet address.</p>
      <p>While you download, you also send parts to them. This stops when the download ends.</p>
      <p>Only use links you are allowed to download.</p>
    </Dialog>
  )
}

function Reading({ torrent, seconds }: { torrent: boolean; seconds: number }) {
  const { leaveLink, dropLink } = useActions()
  return (
    <Dialog title={torrent ? 'Looking for someone who has this' : 'Reading the link'} submit={leaveLink} leave={leaveLink}
      buttons={<><Main>Go on in the background</Main><Other onClick={dropLink}>Cancel</Other></>}>
      <p>{seconds >= 60 ? 'Still looking. This can take a few minutes.' : 'This can take a moment.'}</p>
    </Dialog>
  )
}

const NoRoom = ({ size, room }: { size: number; room: number }) =>
  <p className="dialog-error" role="alert">This needs {sizeName(size)}. You have {sizeName(room)} to spare.</p>

function OneFilm({ found, picture }: { found: Found; picture: Picture | null }) {
  const { takeLink, dropLink } = useActions()
  const [film] = found.films
  const facts = [found.duration ? lengthName(found.duration) : '', sizeName(film!.size), ...(picture ? pictureTags(picture).slice(0, 2) : [])].filter(Boolean)
  const fits = film!.size <= found.room
  const take = (keep: boolean) => takeLink(found.id, [film!.index], keep)
  return (
    <Dialog title={found.title} submit={() => take(false)} leave={dropLink}
      buttons={fits ? <><Main>Watch now</Main><Other onClick={() => take(true)}>Keep it</Other><Other onClick={dropLink}>Cancel</Other></> : <Other onClick={dropLink}>Close</Other>}>
      <p>{found.from ? `Video from ${found.from}` : 'Video from a torrent'}<br />{facts.join(', ')}</p>
      {fits ? <p>Watch it now, or keep it in Movies & TV.</p> : <NoRoom size={film!.size} room={found.room} />}
      {found.subtitles > 0 && fits && <p className="dialog-small">Subtitles come along.</p>}
    </Dialog>
  )
}

function Choose({ found }: { found: Found }) {
  const { takeLink, dropLink } = useActions()
  const [chosen, setChosen] = useState(() => found.films.filter((film) => film.chosen).map((film) => film.index))
  const [asksHow, setAsksHow] = useState(false)
  const films = found.films.filter(({ index }) => chosen.includes(index))
  const size = films.reduce((sum, film) => sum + film.size, 0)
  const fits = size <= found.room
  const toggle = (index: number) => setChosen(chosen.includes(index) ? chosen.filter((other) => other !== index) : [...chosen, index])
  if (asksHow && films.length === 1) return <OneFilm found={{ ...found, title: fileName(films[0]!.name), films }} picture={null} />
  const notes = [found.subtitles ? 'Subtitles come along.' : '', found.others ? `${found.others} other ${found.others === 1 ? 'file is' : 'files are'} left out.` : '']
  return (
    <Dialog title={found.title} submit={() => (films.length === 1 ? setAsksHow(true) : takeLink(found.id, chosen, true))} leave={dropLink}
      buttons={<>
        <Main disabled={!films.length || !fits}>{films.length === 1 ? 'Next' : 'Keep them'}</Main>
        {films.length < found.films.length && <Other onClick={() => setChosen(found.films.map(({ index }) => index))}>Choose all</Other>}
        <Other onClick={dropLink}>Cancel</Other>
      </>}>
      <p>{films.length} of {found.films.length} chosen, {films.length ? sizeName(size) : '0 GB'}. {notes.filter(Boolean).join(' ')}</p>
      <ul className="files">
        {found.films.map((film) => (
          <li key={film.index}>
            <label className="file">
              <input type="checkbox" className="file-box" checked={chosen.includes(film.index)} onChange={() => toggle(film.index)} />
              <span className="file-name" data-tip={film.name} data-may-shorten>{film.name}</span>
              <span className="file-size">{sizeName(film.size)}</span>
            </label>
          </li>
        ))}
      </ul>
      {fits ? films.length > 1 && <p>They go to Movies & TV when they are complete.</p> : <NoRoom size={size} room={found.room} />}
    </Dialog>
  )
}

function Failed({ title, text, again }: { title: string; text: string; again: boolean }) {
  const { askForLink, dropLink } = useActions()
  const next = async () => {
    await dropLink()
    await askForLink()
  }
  return (
    <Dialog title={title} submit={again ? next : dropLink} leave={dropLink}
      buttons={again ? <><Main>Paste another link</Main><Other onClick={dropLink}>Close</Other></> : <Main>OK</Main>}>
      <p>{text}</p>
    </Dialog>
  )
}

/** The film opens by itself as soon as it will run through. */
function Starting({ id, film }: { id: string; film: Arriving | undefined }) {
  const { closeDialog, watchAnyway, keepForLater, clearAway } = useActions()
  const later = <Other onClick={() => (film?.keep ? closeDialog() : keepForLater(id))}>Keep for later</Other>
  const bar = film && <span className="line"><span style={{ width: `${film.have * 100}%` }} /></span>
  if (film && ['waiting', 'paused', 'noSpace', 'ended', 'failed'].includes(film.state)) {
    const isNobody = film.kind === 'torrent' && film.state === 'waiting'
    const remove = () => {
      closeDialog()
      void clearAway(id)
    }
    return (
      <Dialog title={isNobody ? 'Nobody is sharing this right now' : film.title} submit={closeDialog} leave={closeDialog}
        buttons={<><Main>{isNobody ? 'Keep looking' : 'Close'}</Main><Other onClick={remove}>Remove</Other></>}>
        <p>{isNobody ? 'It may come back later. ScoutVision keeps looking in the background.' : arrivingState(film)}</p>
      </Dialog>
    )
  }
  if (film?.hasStart && film.startsIn !== null && film.startsIn > SLOW) {
    return (
      <Dialog title="Coming in slower than it plays" submit={closeDialog} leave={closeDialog}
        buttons={<><Main>Wait</Main><Other onClick={() => watchAnyway(id)}>Watch anyway</Other></>}>
        <p>Wait {about(film.startsIn)} and it will play to the end without a stop.</p>
        {bar}
      </Dialog>
    )
  }
  return (
    <Dialog title={film?.startsIn ? `Starts in about ${about(film.startsIn)}` : 'Getting the start of the film'} leave={closeDialog} buttons={later}>
      <p>It opens by itself.</p>
      {bar}
    </Dialog>
  )
}
