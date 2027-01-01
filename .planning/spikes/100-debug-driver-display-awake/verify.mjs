// LIVE-CHECKS H2 on Windows: one byte of a file of an installed GOG game is changed, and the page's Verify repairs it.
// Keep a copy of the game's folder first. Compare the rest of the folder with it afterwards.
// Usage: node verify.mjs <runner> <appId> <file in the game's folder>    with intact in place of the file, nothing is damaged.
// A fourth word, away, leaves the page while it runs.
import { createHash } from 'node:crypto'
import { existsSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { go, logFolder, page, sleep, until } from './drive.mjs'
import { check, finish, logLines, main, markLog, notices } from './games.mjs'
import { toasts } from './toasts.mjs'

const [runner, id, file, away] = process.argv.slice(2)
const sum = (f) => createHash('sha256').update(readFileSync(f)).digest('hex')
const verify = () => page(() => {
  const b = [...document.querySelectorAll('button, a')].find((x) => x.offsetParent && /^verify/i.test(x.innerText.trim()))
  return b && { text: b.innerText.trim(), off: b.disabled || b.ariaDisabled === 'true' }
})
let good, path
try {
  if (!runner || !/^[\w.-]+$/.test(id ?? '') || !file) throw new Error('see the usage at the top')
  const game = await page(async (id, runner) => { const g = await window.api.getGameInfo(id, runner); return { title: g?.title, folder: g?.install?.install_path } }, id, runner)
  path = join(game.folder, file)
  const intact = file === 'intact'
  const before = !intact && readFileSync(path)
  await go(`#/gamepage/${runner}/${id}`)
  await until('the page', 15, async () => (await page((id) => location.hash.endsWith(id), id)) && /^play/i.test(await main()))
  // An Amazon game's page first runs nile for its details, and what starts meanwhile is refused.
  await sleep(runner === 'nile' ? 15000 : 1000)
  await page(() => [...document.querySelectorAll('[role=tab]')].find((x) => /^install/i.test(x.innerText.trim())).click())
  await until('Verify', 10, async () => { const v = await verify(); return v && !v.off })
  if (!intact) {
    good = { bytes: before, sum: sum(path) }
    const damaged = Buffer.from(before)
    damaged[damaged.length >> 1] ^= 0xff
    writeFileSync(path, damaged)
    if (sum(path) === good.sum) throw new Error('the file was not damaged')
  }
  markLog()
  const t = Date.now()
  await page(() => [...document.querySelectorAll('button, a')].find((x) => x.offsetParent && /^verify/i.test(x.innerText.trim())).click())
  const shown = new Set()
  const busy = new Set()
  // H1: with away, the page is left at once, and the outcome is told all the same.
  if (away) { await sleep(1000); await go('#/') }
  await until('the end of Verify', 480, async () => {
    const [n, v] = [await notices(), await verify()]
    if (n.trim()) shown.add(n.trim().replace(/\s*\n\s*/g, ' | '))
    if (v) busy.add(v.text)
    // The stack can still hold the message of an earlier run, so this run's own end comes first.
    if (away) return logLines(/Finished repairing|repair.*(failed|error)/i).length > 0 && n.includes(game.title)
    return Date.now() - t > 1500 && v && !v.off && /^verify$/i.test(v.text) && /^play/i.test(await main())
  })
  const ms = Date.now() - t
  await sleep(2000)
  const last = (await notices()).trim()
  if (last) shown.add(last.replace(/\s*\n\s*/g, ' | '))
  const told = toasts(t - 1000, /./s).filter((x) => x.includes(game.title))
  const log = `${logFolder}/games/${id}_${runner}/repair.log`
  // The store's own log: the command, without the game's name or id.
  const own = `${logFolder}/runners/${runner}.log`
  const ownLog = existsSync(own) && statSync(own).mtimeMs >= t ? readFileSync(own, 'utf8').trim().split(/\r?\n/).slice(-4).map((l) => l.slice(0, 260)) : null
  const seen = { ms, left: !!away, page: await page(() => location.hash), ownLog, button: [...busy], shown: [...shown], told, log: logLines(/repair|verif/i).map((l) => l.slice(11, 260)).slice(-6), repairLog: existsSync(log) && statSync(log).mtimeMs >= t ? readFileSync(log, 'utf8').trim().split(/\r?\n/).slice(-6).map((l) => l.slice(0, 200)) : null }
  // GOG's own count of what was broken. Where a store gives one, GameLib tells it in place of "Finished Repairing".
  const broken = Number((existsSync(log) ? readFileSync(log, 'utf8') : '').match(/Found (\d+) broken files/)?.[1] ?? 0)
  const texts = [...shown, ...told].join('\n')
  if (!intact) check('H2 the damaged file is repaired', existsSync(path) && sum(path) === good.sum, { file, size: existsSync(path) && statSync(path).size })
  check(intact ? 'H2 an intact game is called intact' : 'H2 one repaired file is told, and only one was', intact ? !broken && /All files verified/.test(texts) : broken < 2 && /Repaired 1 damaged file\b|Finished Repairing/.test(texts), { broken, ...seen })
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), notices: await notices().catch(() => null), log: logLines(/repair|verif/i).slice(-5) })
}
// Never leaves the game damaged.
if (good && (!existsSync(path) || sum(path) !== good.sum)) {
  writeFileSync(path, good.bytes)
  check('the script had to put the good file back', false)
}
finish()
