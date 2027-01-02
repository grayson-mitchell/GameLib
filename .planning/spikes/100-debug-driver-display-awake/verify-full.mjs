// LIVE-CHECKS H2 on Windows, too little space: one byte of a file is changed, the disk is filled up, and Verify must say that it failed.
// Then the space is free again and a second Verify repairs the file. The game must be on a small test disk (see disk-full.mjs, move.mjs):
// this FILLS THE DISK UP. One filler file does that; it only grows and shrinks. Keep a copy of the file.
// Usage: node verify-full.mjs <runner> <appId> <file in the game's folder> <drive, as T:> [MB to leave free, 0 by default] [MB to leave free for the second Verify, all by default]
// H10 (Amazon): the same run; `said` shows whether the notice, the notification and the Version row name the space.
import { createHash } from 'node:crypto'
import { closeSync, existsSync, ftruncateSync, openSync, readdirSync, readFileSync, statSync, statfsSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { go, logFolder, page, sleep, until } from './drive.mjs'
import { check, finish, log, logLines, main, markLog, notices } from './games.mjs'
import { toasts } from './toasts.mjs'

const [runner, id, file, drive, mb = '0', later] = process.argv.slice(2)
const root = `${drive}\\`
const filler = join(root, 'filler.bin')
const free = () => { const s = statfsSync(root); return s.bavail * s.bsize }
const resize = (bytes) => { const f = openSync(filler, existsSync(filler) ? 'r+' : 'w'); try { ftruncateSync(f, Math.max(0, Math.floor(bytes))) } finally { closeSync(f) } }
const spare = Number(mb) * (1 << 20)
const fill = () => resize((statSync(filler, { throwIfNoEntry: false })?.size ?? 0) + free() - spare)
const sum = (f) => createHash('sha256').update(readFileSync(f)).digest('hex')
const list = (dir) => readdirSync(dir, { recursive: true, withFileTypes: true }).filter((e) => e.isFile()).map((e) => join(e.parentPath, e.name).slice(dir.length + 1)).sort()
const info = () => page(async (id, runner) => { const g = await window.api.getGameInfo(id, runner); return { title: g?.title, installed: !!g?.is_installed, folder: g?.install?.install_path } }, id, runner)
const button = () => page(() => { const b = [...document.querySelectorAll('button, a')].find((x) => x.offsetParent && /^verify/i.test(x.innerText.trim())); return b && { text: b.innerText.trim(), off: b.disabled || b.ariaDisabled === 'true' } })
const verify = async (title) => {
  await until('Verify', 20, async () => { const v = await button(); return v && !v.off })
  markLog()
  const old = (await notices()).trim()
  const t = Date.now()
  await page(() => [...document.querySelectorAll('button, a')].find((x) => x.offsetParent && /^verify/i.test(x.innerText.trim())).click())
  const shown = new Set()
  const look = async () => { const n = (await notices()).trim(); if (n && n !== old) shown.add(n.replace(/\s*\n\s*/g, ' | ')) }
  await until('the end of Verify', 480, async () => { await look(); const v = await button(); return Date.now() - t > 1500 && v && !v.off && /^verify$/i.test(v.text) })
  const ms = Date.now() - t
  await sleep(2000)
  await look()
  const near = await page(() => [...document.querySelectorAll('.fact, [role=alert], [role=status]')].filter((x) => x.offsetParent && /verif|repair|fail|space|disk/i.test(x.innerText)).map((x) => x.innerText.replace(/\s*\n\s*/g, ' | ').slice(0, 300)))
  const log = `${logFolder}/games/${id}_${runner}/repair.log`
  return { ms, shown: [...shown], near, told: toasts(t - 1000, /./s).filter((x) => x.includes(title)), log: logLines(/repair|verif|space|did not/i).map((l) => l.slice(11, 260)).slice(-5), repairLog: existsSync(log) && statSync(log).mtimeMs >= t ? readFileSync(log, 'utf8').trim().split(/\r?\n/).slice(-8).map((l) => l.slice(0, 200)) : null }
}
let good, path
try {
  if (!/^[A-Z]:$/i.test(drive ?? '') || /^c:$/i.test(drive) || statfsSync(root).blocks * statfsSync(root).bsize > 20 * 1024 ** 3) throw new Error('that is no small test disk')
  const game = await info()
  if (!game.installed || !game.folder.toLowerCase().startsWith(root.toLowerCase())) throw new Error('the game is not on that disk')
  path = join(game.folder, file)
  const before = list(game.folder)
  const bytes = readFileSync(path)
  good = { bytes, sum: sum(path) }
  await go(`#/gamepage/${runner}/${id}`)
  await until('the page', 20, async () => (await page((id) => location.hash.endsWith(id), id)) && /^play/i.test(await main()))
  // An Amazon game's page first runs nile for its details, and what starts meanwhile is refused.
  await sleep(15000)
  await page(() => [...document.querySelectorAll('[role=tab]')].find((x) => /^install/i.test(x.innerText.trim())).click())
  const damaged = Buffer.from(bytes)
  damaged[damaged.length >> 1] ^= 0xff
  writeFileSync(path, damaged)
  fill()
  // Again and again, as the store closes and opens files.
  const full = setInterval(() => { try { if (free() > spare + 64 * 1024) fill() } catch {} }, 100)
  let first
  try { first = await verify(game.title) } finally { clearInterval(full) }
  const text = [...first.shown, ...first.told, ...first.near].join('\n')
  const extra = list(game.folder).filter((f) => !before.includes(f))
  const still = await info()
  check('H2 with too little space, Verify says that it failed', /fail|couldn.t|could not|not enough|full/i.test(text) && !/Repaired \d|All files verified|Finished Repairing/.test(text), { freeMb: Math.round(free() / (1 << 20)), ...first })
  check('H2 the game is still installed, and nothing is lost but the file', still.installed && before.every((f) => f === file.replaceAll('/', '\\') || existsSync(join(game.folder, f))), { installed: still.installed, button: await main(), file: existsSync(path) ? { size: statSync(path).size, state: sum(path) === good.sum ? 'good' : 'damaged' } : 'gone', extra })
  const all = [first.shown, first.told, first.near].map((x) => x.join('\n'))
  if (runner === 'nile') check('H10 the missing space is named in the app, the notification and the Version row', all.slice(0, 2).every((x) => /isn.t enough free disk space to verify this game\. The store needs [\d.,]+ \S+ free/.test(x)) && /not enough free disk space.*Retry/s.test(all[2]), { said: all })
  resize(later ? (statSync(filler).size + free() - Number(later) * (1 << 20)) : 0)
  log({ freeForSecondMb: Math.round(free() / (1 << 20)) })
  const second = await verify(game.title)
  check('H2 with space again, Verify repairs it', existsSync(path) && sum(path) === good.sum && /Repaired 1 damaged file\b/.test([...second.shown, ...second.told].join('\n')), second)
  check('H2 the same files as before', JSON.stringify(list(game.folder)) === JSON.stringify(before), { files: before.length, extra: list(game.folder).filter((f) => !before.includes(f)) })
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), notices: await notices().catch(() => null), log: logLines(/repair|verif/i).slice(-5) })
}
// Never leaves the disk full or the game damaged.
if (good) {
  resize(0)
  if (!existsSync(path) || sum(path) !== good.sum) {
    writeFileSync(path, good.bytes)
    check('the script had to put the good file back', false)
  }
}
finish()
