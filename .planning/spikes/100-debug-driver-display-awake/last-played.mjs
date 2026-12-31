// LIVE-CHECKS F16 on Windows: after a game started through Steam, the page says "last played this minute", and Steam's own
// LastPlayed agrees with the clock. The page alone does not show that: it caps a time in the future at now.
// Usage: node last-played.mjs <appId> [seconds to play, 70], with Steam running
import { execFileSync } from 'node:child_process'
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { page, sleep, until, windows } from './drive.mjs'
import { check, finish, log, main, notices, open, processes, start, stop } from './games.mjs'

if (!windows) throw new Error('only for Windows')
const id = process.argv[2]
const seconds = Number(process.argv[3] ?? 70)
const userdata = 'C:/Program Files (x86)/Steam/userdata'
const config = () => {
  const files = readdirSync(userdata).map((u) => `${userdata}/${u}/config/localconfig.vdf`).filter((f) => statSync(f, { throwIfNoEntry: false }))
  return files.sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs)[0]
}
/** Steam's own record of the game, in seconds since 1970 and minutes. */
const steamSays = () => {
  const block = readFileSync(config(), 'utf8').match(new RegExp(`"${id}"\\s*\\{[^{}]*?"LastPlayed"[^{}]*`))?.[0] ?? ''
  const value = (key) => Number(block.match(new RegExp(`"${key}"\\s+"(\\d+)"`))?.[1])
  return { lastPlayed: value('LastPlayed'), minutes: value('Playtime') }
}
const footer = () =>
  page(() => {
    const el = [...document.querySelectorAll('*')].filter((x) => x.offsetParent && /last played/i.test(x.innerText ?? '')).pop()
    return el && { text: el.innerText.trim(), title: el.closest('[title]')?.title ?? null }
  })

try {
  if (processes(id).length) throw new Error('the game is already running')
  await open(id)
  const before = { steam: steamSays(), footer: await footer() }
  log({ before })
  check('before: the page does not say this minute', before.footer && !/this minute/.test(before.footer.text))
  await start(id)
  await sleep(seconds * 1000 - 4000)
  // Asks the window to close, as its X does.
  for (const l of processes(id)) execFileSync('taskkill', ['/PID', l.split(' ')[0]])
  await until('the end', 20, () => !processes(id).length)
  const ended = Date.now() / 1000
  const { got, ms } = await until('"this minute" on the page', 58, async () => {
    const now = await footer()
    return /last played this minute/i.test(now?.text ?? '') && now
  })
  const steam = steamSays()
  const off = Math.round(steam.lastPlayed - ended)
  check('F16 the page says this minute', true, { ...got, secondsAfterTheEnd: Math.round(ms / 1000) })
  check('F16 the tooltip has the date of today', got.title?.includes(new Intl.DateTimeFormat('en', { dateStyle: 'medium' }).format()) || got.title?.includes(new Intl.DateTimeFormat('en-GB', { dateStyle: 'medium' }).format()), got.title)
  check('F16 LastPlayed agrees with the clock', Math.abs(off) <= 5, { secondsOff: off, minutesBefore: before.steam.minutes, minutesAfter: steam.minutes })
} catch (e) {
  check('the run finished', false, { error: String(e), footer: await footer().catch(() => null), steam: steamSays(), button: await main().catch(() => null), notices: await notices().catch(() => null) })
  if (processes(id).length) await stop(id).catch(() => log({ stillRunning: id }))
}
finish()
