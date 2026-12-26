// What differs between the systems the interface runs on. `?system=windows` shows the Windows one in any browser.

export const isWindows = /Windows/.test(navigator.userAgent) || new URLSearchParams(location.search).get('system') === 'windows'

/** The key held for shortcuts: Command on a Mac, Ctrl on Windows. */
export const isCommandHeld = (event: KeyboardEvent) => (isWindows ? event.ctrlKey : event.metaKey)
export const isOtherHeld = (event: KeyboardEvent) => (isWindows ? event.metaKey : event.ctrlKey) || event.altKey
export const commandCap = (key: string) => (isWindows ? `Ctrl ${key}` : `⌘ ${key}`)

export const fileManager = isWindows ? 'File Explorer' : 'Finder'

/** Windows shows the page in Edge's engine. This turns off what makes sense only in a browser: reload, print, find, its own menu. */
export function tameBrowser() {
  if (!isWindows) return
  document.documentElement.dataset.system = 'windows'
  const browserKeys = new Set(['f', 'g', 'j', 'p', 'r', 's', 'u'])
  window.addEventListener('keydown', (event) => {
    if (/^F(3|5|7|12)$/.test(event.key) || (event.ctrlKey && !event.altKey && browserKeys.has(event.key.toLowerCase()))) event.preventDefault()
  }, true)
  window.addEventListener('contextmenu', (event) => {
    if (!(event.target instanceof HTMLInputElement)) event.preventDefault()
  })
}
