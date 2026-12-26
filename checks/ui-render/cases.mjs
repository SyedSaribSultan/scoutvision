// Writes the list of cases for render.swift: every state at every size, or only the states whose name contains a given word.
import { readFileSync } from 'node:fs'
import { sizes, smallSizes, states } from './states.mjs'

const only = process.argv[2] ?? ''
const inspect = readFileSync(new URL('inspect.js', import.meta.url), 'utf8')
const cases = Object.entries(states)
  .filter(([name]) => name.includes(only))
  .flatMap(([name, query]) => (query.includes('small=1') ? smallSizes : sizes).map(([width, height]) => ({ name: `${name}-${width}x${height}`, query: encodeURI(`${query}&freeze=1`), width, height })))
if (!cases.length) throw new Error(`No state has "${only}" in its name.`)
console.log(JSON.stringify({ inspect, cases }))
