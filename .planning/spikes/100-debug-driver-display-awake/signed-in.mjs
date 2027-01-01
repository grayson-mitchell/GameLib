// LIVE-CHECKS A15: GameLib stays open and signed in to GOG for over two hours, and gamelib.log has no blocks of 401 (GameLib reports its presence every few minutes).
// A single 401 as a token ends is the known limit of quick 261227-hqf; two refused reports in a row are a failure.
// It only reads gamelib.log and when GOG's token was renewed, never the token; it does not touch the page. A PC that sleeps meanwhile spoils the run: it is told as a gap.
// Usage: node signed-in.mjs [minutes, 130 by default]    started while GameLib is open; it ends early when GameLib closes
import { execFileSync } from 'node:child_process'
import { readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'

const minutes = Number(process.argv[2] ?? 130)
const LOG = join(process.env.LOCALAPPDATA, 'GameLib', 'logs', 'gamelib.log')
const AUTH = join(process.env.APPDATA, 'gamelib', 'gog_store', 'auth.json')
const GALAXY = '46899977096215655'
const open = () => execFileSync('tasklist', ['/FI', 'IMAGENAME eq gamelib-shell.exe', '/NH'], { encoding: 'utf8' }).includes('gamelib-shell')
const login = () => { try { return JSON.parse(readFileSync(AUTH, 'utf8'))[GALAXY]?.loginTime ?? null } catch { return null } }
const clock = (ms) => new Date(ms).toTimeString().slice(0, 8)
const lines = (re) => readFileSync(LOG, 'utf8').split('\n').filter((l) => re.test(l))

const start = Date.now()
const began = statSync(LOG).birthtimeMs
const renewals = []
const gaps = []
let last = start
let seen = login()
let closed = false
while (Date.now() - start < minutes * 60000) {
  await new Promise((r) => setTimeout(r, 20000))
  const now = Date.now()
  if (now - last > 90000) gaps.push([clock(last), clock(now)])
  last = now
  const l = login()
  if (l && l !== seen) { renewals.push(clock(l * 1000)); seen = l }
  if (!open()) { closed = true; break }
}
const bad = lines(/\b401\b|Failed to set gog presence/i).map((l) => l.slice(0, 200))
const reports = lines(/GOG presence set|Failed to set gog presence/i).map((l) => /Failed/i.test(l))
const block = reports.some((failed, i) => failed && reports[i + 1]) || bad.some((l) => !/Failed to set gog presence/i.test(l))
const pass = !closed && !gaps.length && !block && renewals.length >= 2 && minutes > 120
console.log(JSON.stringify({ check: 'A15 over two hours signed in to GOG, without a block of 401s', pass, seen: { from: clock(start), to: clock(Date.now()), logBegan: clock(began), renewals, gaps, closed, bad, presence: lines(/presence/i).map((l) => l.slice(0, 90)) } }))
process.exit(pass ? 0 : 1)
