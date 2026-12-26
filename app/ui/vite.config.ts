import { readFileSync } from 'node:fs'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vitest/config'

// The render check runs under the app's own security rule, so that nothing passes there and is blocked in the app.
// The one exception is the check's own look at the page.
const rule = (): string => JSON.parse(readFileSync(new URL('../shell/tauri.conf.json', import.meta.url), 'utf8')).app.security.csp

export default defineConfig(({ mode }) => ({
  plugins: [react(), mode === 'check' && {
    name: 'security-rule',
    transformIndexHtml: () => [{ tag: 'meta', attrs: { 'http-equiv': 'Content-Security-Policy', content: `${rule()}; script-src 'self' 'unsafe-eval'` }, injectTo: 'head-prepend' as const }],
  }],
  // Relative paths, so the page works from Tauri and from the render check alike.
  base: './',
  server: { port: 5174, strictPort: true },
  // The app only ever runs in the WebKit of a current macOS.
  build: { outDir: 'dist', target: 'safari18' },
  test: { environment: 'happy-dom', include: ['src/**/*.test.{ts,tsx}'] },
}))
