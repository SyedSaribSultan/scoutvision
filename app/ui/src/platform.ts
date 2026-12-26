// What differs between the systems the interface runs on. `?system=windows` or `linux` shows theirs in any browser.

const asked = new URLSearchParams(location.search).get('system')
const system = asked ?? (/Windows/.test(navigator.userAgent) ? 'windows' : /Linux/.test(navigator.userAgent) ? 'linux' : 'mac')

export const isWindows = system === 'windows'
/** The system draws the window buttons itself. Everywhere else the page does. */
export const isMac = system === 'mac'

/** The key held for shortcuts: Command on a Mac, Ctrl elsewhere. */
export const isCommandHeld = (event: KeyboardEvent) => (isMac ? event.metaKey : event.ctrlKey)
export const isOtherHeld = (event: KeyboardEvent) => (isMac ? event.ctrlKey : event.metaKey) || event.altKey
export const commandCap = (key: string) => (isMac ? `⌘ ${key}` : `Ctrl ${key}`)

/** Linux desktops each name theirs differently. */
export const showInFolder = { mac: 'Show in Finder', windows: 'Show in File Explorer' }[system] ?? 'Show in its folder'

/** Elsewhere than on a Mac the page's engine is a whole browser. This turns off what makes sense only in a browser: reload, print, find, its own menu. */
export function tameBrowser() {
  if (isMac) return
  document.documentElement.dataset.windowButtons = 'page'
  const browserKeys = new Set(['f', 'g', 'j', 'p', 'r', 's', 'u'])
  window.addEventListener('keydown', (event) => {
    if (/^F(3|5|7|12)$/.test(event.key) || (event.ctrlKey && !event.altKey && browserKeys.has(event.key.toLowerCase()))) event.preventDefault()
  }, true)
  window.addEventListener('contextmenu', (event) => {
    if (!(event.target instanceof HTMLInputElement)) event.preventDefault()
  })
}
