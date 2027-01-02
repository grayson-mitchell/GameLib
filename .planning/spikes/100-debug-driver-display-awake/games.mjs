// Shared steps of the live-check scripts: play and stop a Steam game through its page, and watch it from outside.
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { go, logFolder, page, running, sleep, until, windows } from './drive.mjs'

const t0 = Date.now()
export const results = []
export const log = (o) => console.log(JSON.stringify({ s: ((Date.now() - t0) / 1000).toFixed(1), ...o }))
export const check = (name, pass, seen) => (results.push(!!pass), log({ check: name, pass: !!pass, seen }))

// On a Mac Avernum 5 is a bridge game, on Windows an ordinary one.
const FOLDER = windows
  ? { 206040: 'common/Avernum 5/', 206060: 'common/Avernum 6/', 552620: 'common/ATOM RPG/', 264160: 'common/WazHack/', 2115760: 'common/Oppidum/' }
  : { 48000: 'common/Limbo/', 40700: 'common/Machinarium/', 206040: 'Avernum 5.exe' }
export const processes = (id) =>
  windows ? running(FOLDER[id]) : execFileSync('ps', ['-axwwo', 'command='], { encoding: 'utf8' }).split('\n').filter((l) => l.includes(FOLDER[id]) && !/^\S*(zsh|bash|sh|sed) /.test(l))

const LOG = `${logFolder}/gamelib.log`
let mark = 0
/** Lines written to gamelib.log since the last `markLog()`. */
export const markLog = () => void (mark = readFileSync(LOG, 'utf8').length)
export const logLines = (re) => readFileSync(LOG, 'utf8').slice(mark).split('\n').filter((l) => re.test(l))

export const main = () => page(() => document.querySelector('button.mainBtn')?.innerText.trim() ?? '')
export const notices = () => page(() => [...document.querySelectorAll('.noticeStack, [role=dialog]')].map((x) => x.innerText).join('\n'))
export const open = async (id) => {
  await go(`#/gamepage/steam/${id}`)
  await until(`page of ${id}`, 15, async () => (await page((i) => location.hash.endsWith(i), id)) && (await main()))
  await sleep(1000)
}
export const press = (want) =>
  page((want) => {
    const el = document.querySelector('button.mainBtn')
    if (!el || el.disabled || !new RegExp(want, 'i').test(el.innerText)) throw `main button is "${el?.innerText}"`
    el.click()
  }, want)
export const start = async (id) => {
  await open(id)
  const before = await notices()
  await press('^play')
  const { ms } = await until(`${id} running`, 40, async () => {
    const [button, now] = [await main(), await notices()]
    if (processes(id).length && /stop|playing/i.test(button)) return true
    if (/^play now/i.test(button) && now !== before) throw new Error(`refused: ${now}`)
  })
  await sleep(4000)
  log({ started: id, ms, button: await main(), alive: processes(id).length })
}
export const stop = async (id) => {
  await open(id)
  await press('stop|playing')
  const { ms } = await until(`${id} ended`, 60, async () => !processes(id).length && /^play/i.test(await main()))
  log({ stopped: id, ms })
}
export const set = async (id, values) => {
  await page((id, values) => Object.entries(values).forEach(([key, value]) => window.api.setSetting({ appName: id, key, value })), id, values)
  await until(`settings of ${id}`, 5, () =>
    page(async (id, values) => {
      const now = await window.api.requestGameSettings(id)
      return Object.entries(values).every(([k, v]) => (now[k] ?? '') === v || (!v && !now[k]))
    }, id, values)
  )
}
export const finish = () => {
  const pass = results.length > 0 && results.every(Boolean)
  log({ verdict: pass ? 'pass' : 'fail', checks: results.length })
  process.exit(pass ? 0 : 1)
}
