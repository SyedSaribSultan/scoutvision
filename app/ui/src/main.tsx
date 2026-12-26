import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { App } from './App'
import { connect } from './client'
import { SessionProvider } from './hooks'
import { tameBrowser } from './platform'
import { createSession } from './session'
import './styles/tokens.css'
import './styles/behaviour.css'
import './styles/subtitles.css'
import './styles/design.css'

tameBrowser()
const session = createSession(await connect())
await session.start()
createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <SessionProvider value={session}>
      <App />
    </SessionProvider>
  </StrictMode>,
)
