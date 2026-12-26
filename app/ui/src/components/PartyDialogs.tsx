// Every question around a party and around films on their way. Which one shows is decided in useDialog.
import { useState } from 'react'
import type { Arriving, Party, Person } from '../contract'
import { useActions, useDialog, useUi } from '../hooks'
import { about, asking, initial, nameOf, notReady, others, personState, refusals, sendingState, sizeName, together } from '../sharing'
import { Dialog, Field, Main, Other } from './Dialog'
import { LinkDialogs } from './LinkDialogs'

export function PartyDialogs() {
  const shown = useDialog()
  switch (shown?.kind) {
    case 'start': return <StartParty path={shown.path} title={shown.title} />
    case 'join': return <JoinParty invite={shown.invite} copied={shown.copied} />
    case 'closing': return <Closing />
    case 'looking': return <Looking party={shown.party} />
    case 'choose': return shown.mine ? <SameFilm party={shown.party} /> : <HowToWatch party={shown.party} />
    case 'over': return <Over party={shown.party} />
    case 'ask': return <Ask party={shown.party} />
    case 'room': return <Room party={shown.party} />
    case 'keep': return <Keep film={shown.film} />
    default: return <LinkDialogs shown={shown} />
  }
}

const Fault = () => {
  const error = useUi((ui) => ui.dialogError)
  return error && <p className="dialog-error" role="alert">{error}</p>
}

const useName = () => useState(useUi((ui) => ui.settings?.name) ?? '')

function StartParty({ path, title }: { path: string; title: string }) {
  const { openParty, closeDialog } = useActions()
  const [name, setName] = useName()
  return (
    <Dialog title={`Watch ${title} together`} submit={() => openParty(path, name)} leave={closeDialog}
      buttons={<><Main disabled={!name.trim()}>Start a party</Main><Other onClick={closeDialog}>Cancel</Other></>}>
      <p>Up to three friends watch in step with you. Whoever does not have the film gets it from you, once you say yes.</p>
      <Field label="What should friends call you?" value={name} change={setName} autoFocus />
      <p className="dialog-small">Friends in a party can see each other’s internet address. A free service helps you find each other. It never sees the film.</p>
      <Fault />
    </Dialog>
  )
}

function JoinParty({ invite: copied, copied: wasCopied }: { invite: string; copied: boolean }) {
  const { joinParty, closeDialog } = useActions()
  const [name, setName] = useName()
  const [invite, setInvite] = useState(copied)
  return (
    <Dialog title="Join a party" submit={() => joinParty(invite, name)} leave={closeDialog}
      buttons={<><Main disabled={!invite.trim() || !name.trim()}>Join</Main><Other onClick={closeDialog}>Cancel</Other></>}>
      <Field label="Invite" value={invite} change={setInvite} placeholder="scoutvision party …" autoFocus={!wasCopied}
        help={wasCopied && invite === copied ? 'Taken from what you copied.' : 'Ask your friend for the invite, and paste the whole line.'} />
      <Field label="What should friends call you?" value={name} change={setName} autoFocus={wasCopied} />
      <Fault />
    </Dialog>
  )
}

function Looking({ party }: { party: Party }) {
  const { leaveParty } = useActions()
  const asked = party.stage === 'asked'
  return (
    <Dialog title={asked ? `Waiting for ${party.hostName} to let you in` : 'Looking for your friend'} buttons={<Other onClick={leaveParty}>Cancel</Other>}>
      <p>{asked ? 'It goes on by itself.' : 'This can take a moment. Their ScoutVision has to be open.'}</p>
    </Dialog>
  )
}

function SameFilm({ party }: { party: Party }) {
  const { chooseCopy, leaveParty } = useActions()
  return (
    <Dialog title="You have the same film" submit={() => chooseCopy('nothing', true)} buttons={<><Main>Join</Main><Other onClick={leaveParty}>Leave</Other></>}>
      <p>{party.hostName} is watching {party.film!.title}. Yours is identical, so nothing has to be sent.</p>
    </Dialog>
  )
}

function HowToWatch({ party }: { party: Party }) {
  const { chooseCopy, leaveParty } = useActions()
  const [wants, setWants] = useState<'watch' | 'film'>('watch')
  const [keep, setKeep] = useState(true)
  const film = party.film!
  const option = (is: 'watch' | 'film', name: string, text: string) => (
    <label className="option">
      <input type="radio" name="wants" className="option-dot" checked={wants === is} onChange={() => setWants(is)} data-first={is === 'watch'} />
      <span className="option-name">{name}</span>
      <span className="option-text">{text}</span>
    </label>
  )
  return (
    <Dialog title={`${film.title} is not in your library`} submit={() => chooseCopy(wants, keep)} buttons={<><Main>Continue</Main><Other onClick={leaveParty}>Leave</Other></>}>
      <p>{party.hostName} can send it. {sizeName(film.size)}.</p>
      <div className="options" role="radiogroup" aria-label="How would you like to watch?">
        {option('watch', 'Watch now', 'Starts as soon as enough of it is here. The rest arrives while you watch.')}
        {option('film', 'Get it first', 'Everyone waits until the whole film is here. Then it plays without the internet.')}
      </div>
      <label className="menu-switch dialog-switch">
        <span>Keep it in my library afterwards</span>
        <input type="checkbox" role="switch" className="switch" checked={keep} onChange={(event) => setKeep(event.target.checked)} />
      </label>
    </Dialog>
  )
}

/** The end of a party, however it came about. A film that is open plays on alone. */
function Over({ party }: { party: Party }) {
  const { leaveParty } = useActions()
  const [title, text] = party.stage === 'refused' ? refusals[party.why ?? 'ended']
    : party.stage === 'ended' ? [`${party.hostName} ended the party`, 'You can go on watching alone.'] : ['The party did not work', party.message ?? '']
  return <Dialog title={title} submit={leaveParty} leave={leaveParty} buttons={<Main>OK</Main>}><p>{text}</p></Dialog>
}

function PersonRow({ person, party, bar, children }: { person: Person; party: Party; bar?: boolean; children?: React.ReactNode }) {
  return (
    <li className="person">
      <span className="person-initial" data-away={person.state === 'away'}>{initial(person.name)}</span>
      <span className="person-main">
        <span className="person-line">
          <span className="person-name" data-tip={person.name} data-may-shorten>{nameOf(person, party)}</span>
          <span className="person-state" data-ready={person.state === 'ready'}>{personState(person)}</span>
        </span>
        {bar && person.wants !== 'nothing' && person.state !== 'asking' && <span className="line"><span style={{ width: `${person.have * 100}%` }} /></span>}
      </span>
      {children}
    </li>
  )
}

/** Nothing leaves this computer without a yes. */
function Ask({ party }: { party: Party }) {
  const { letIn } = useActions()
  const people = asking(party)
  const lack = people.filter((person) => person.wants !== 'nothing')
  const all = (yes: boolean) => people.forEach(({ id }) => letIn(id, yes))
  const names = together(people.map(({ name }) => name))
  return (
    <Dialog title={lack.length ? `Send ${party.film!.title} to ${together(lack.map(({ name }) => name))}?` : `Let ${names} in?`} submit={() => all(true)}
      buttons={<><Main>{lack.length ? 'Send' : 'Let in'}</Main><Other onClick={() => all(false)}>Not now</Other></>}>
      <ul className="people">{people.map((person) => <PersonRow key={person.id} person={person} party={party} />)}</ul>
      {lack.length > 0 && <p>{lack.length > 1
        ? `You send ${sizeName(party.film!.size)} about once. They pass pieces on to each other.`
        : `You send up to ${sizeName(party.film!.size)}. It goes on by itself when the internet breaks.`}</p>}
    </Dialog>
  )
}

/** Who is here, before the film starts and whenever somebody looks. */
function Room({ party }: { party: Party }) {
  const { startParty, leaveParty, closeRoom, pauseSending, copyInvite } = useActions()
  const film = useUi((ui) => ui.share?.arriving.find(({ id }) => id === party.film?.id))
  const sending = useUi((ui) => ui.share?.sending.find(({ id }) => id === party.film?.id && ui.share?.party?.isHost))
  const isAutomatic = useUi((ui) => ui.share?.quality?.id === party.film?.id)
  const { started } = party.order
  const late = notReady(party)
  const friends = others(party)
  const me = party.people.find(({ id }) => id === party.myId)
  const isReading = party.stage === 'opening'
  const hasSeat = party.people.length < 4

  const title = started ? `${party.film?.title ?? 'Together'}`
    : party.isHost ? (friends.length ? (late.length ? `Waiting for ${together(late.map(({ name }) => name))}` : 'Everyone is ready') : 'Invite up to three friends')
      : me?.state === 'getting' ? (isAutomatic ? 'Starts in a few seconds' : film?.startsIn != null ? `Starts in about ${about(film.startsIn)}` : 'Getting the start of the film')
        : late.length ? `Waiting for ${together(late.map(({ name }) => name))}` : `Waiting for ${party.hostName} to start`
  const start = !party.isHost || started ? null
    : <Main disabled={isReading || !friends.some(({ state }) => state === 'ready')} onClick={startParty}>{late.length && late.length < friends.length ? `Start without ${together(late.map(({ name }) => name))}` : 'Start the film'}</Main>
  return (
    <Dialog title={title} leave={closeRoom}
      buttons={<>
        {party.isHost && !friends.length ? <Main disabled={!party.invite} onClick={copyInvite}>Copy invite</Main> : start}
        {(started || party.isHost) && <Other onClick={closeRoom}>Close</Other>}
        {(started || party.isHost) && <span className="dialog-space" />}
        <Other onClick={leaveParty}>{party.isHost ? 'End the party' : 'Leave'}</Other>
      </>}>
      {party.isHost && !started && hasSeat && (
        <p className="invite">
          <span className="invite-text" data-may-shorten>{party.invite ?? 'Getting your invite ready …'}</span>
          {party.invite && friends.length > 0 && <button type="button" className="link" onClick={copyInvite}>Copy</button>}
        </p>
      )}
      {isReading && <p>Getting the film ready, {Math.floor((party.done ?? 0) * 100)} %</p>}
      {film && !started && me?.state === 'getting' && <span className="line"><span style={{ width: `${film.have * 100}%` }} /></span>}
      <ul className="people">{party.people.map((person) => <PersonRow key={person.id} person={person} party={party} bar />)}</ul>
      {!friends.length && party.isHost && <p className="dialog-small">Send them the invite in any chat. For voice, start an ordinary call beside the film.</p>}
      {sending && sending.state !== 'done' && (
        <p className="dialog-line">
          <span>{sendingState(sending)}</span>
          {['needed', 'paused', 'waiting'].includes(sending.state) && <button type="button" className="link" onClick={() => pauseSending(sending.id, sending.state !== 'paused')}>{sending.state === 'paused' ? 'Go on sending' : 'Pause sending'}</button>}
        </p>
      )}
    </Dialog>
  )
}

function Keep({ film }: { film: Arriving }) {
  const { keepArriving, clearAway } = useActions()
  return (
    <Dialog title={`Keep ${film.title}?`} submit={() => keepArriving(film.id)} buttons={<><Main>Keep it</Main><Other onClick={() => clearAway(film.id)}>Clear it away</Other></>}>
      <p>It is whole now, and checked. Keeping it takes {sizeName(film.size)} in Movies & TV.</p>
    </Dialog>
  )
}

/** Only asked while friends still need this computer. */
function Closing() {
  const { closeNow, closeWhenSent, closeDialog } = useActions()
  const film = useUi((ui) => ui.share?.sending.find(({ state }) => state === 'needed'))
  const left = film?.state === 'needed' && film.secondsLeft !== null ? ` for ${about(film.secondsLeft)}` : ''
  return (
    <Dialog title={`Your friends still need you${left}`} leave={closeDialog} submit={closeWhenSent}
      buttons={<><Main>Keep sending quietly</Main><Other onClick={closeNow}>Close now</Other></>}>
      <p>ScoutVision can go on sending out of sight, and closes by itself when they have everything. If you close it now, sending goes on the next time you open it.</p>
    </Dialog>
  )
}
