// What a party adds to the player: the people in the title bar, the chat, the countdown, and lines about others.
import { useState } from 'react'
import { useActions, useChatScroll, useParty, usePartyLine, useUi } from '../hooks'
import { initial, nameOf, personState } from '../sharing'
import { IconButton } from './IconButton'

export function PartyPeople() {
  const { openRoom, toggleChat } = useActions()
  const party = useParty()
  const chat = useUi((ui) => ui.chat)
  const unread = useUi((ui) => ui.unread)
  if (!party) return null
  return (
    <div className="party">
      <button type="button" className="party-people" aria-label="The party" onClick={openRoom}>
        {party.people.map((person) => (
          <span key={person.id} className="person-initial" data-away={person.state === 'away'} data-waiting={party.order.waiting === person.id} data-tip={`${nameOf(person, party)}: ${personState(person)}`}>{initial(person.name)}</span>
        ))}
      </button>
      <span className="chat-button" data-unread={unread > 0 && !chat}><IconButton icon="message-circle" label={unread && !chat ? `Chat, ${unread} new` : 'Chat'} aria-pressed={chat} onClick={toggleChat} /></span>
    </div>
  )
}

export function Chat() {
  const { say, toggleChat } = useActions()
  const party = useParty()
  const open = useUi((ui) => ui.chat)
  const [text, setText] = useState('')
  const list = useChatScroll(party?.said.length ?? 0)
  if (!party || !open) return null
  return (
    <aside className="chat" data-solid aria-label="Chat">
      <header className="chat-header"><h2>Chat</h2><IconButton icon="x" label="Close the chat" onClick={toggleChat} /></header>
      <ul className="chat-list" ref={list}>
        {party.said.map((line, at) => (
          <li key={at} className="chat-line">
            {party.said[at - 1]?.from !== line.from && <span className="chat-name">{line.from === party.myId ? 'You' : line.name}</span>}
            <span className="chat-text">{line.text}</span>
          </li>
        ))}
        {!party.said.length && <li className="chat-name">Nobody has written yet.</li>}
      </ul>
      <form onSubmit={(event) => {
        event.preventDefault()
        if (text.trim()) say(text)
        setText('')
      }}>
        <input className="field-input" type="text" aria-label="Write to everyone" placeholder="Write to everyone" maxLength={500} value={text} data-chat-input onChange={(event) => setText(event.target.value)} />
      </form>
    </aside>
  )
}

/** 3, 2, 1. */
export function PartyCountdown() {
  const left = useUi((ui) => ui.startsIn)
  return left !== null && <div className="moment party-countdown" role="status">{left}</div>
}

/** One line about somebody else, with what can be done about it. */
export function PartyPill() {
  const line = usePartyLine()
  if (!line) return null
  return (
    <div className="pill" data-kind="party" data-solid role="status">
      <span className="pill-text">{line.text}</span>
      {line.buttons.map(({ label, press }) => <button key={label} type="button" className="button" onClick={press}>{label}</button>)}
    </div>
  )
}
