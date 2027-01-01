// LIVE-CHECKS B1 to B4 on Windows: a disk that fills up during an install, then Retry with space free again.
// It needs a small disk of its own, such as an 8 GB VHDX with the letter T. Never point it at a real drive: it fills the drive up.
// One filler file does that. It only grows and shrinks, so nothing is deleted.
// Usage: node disk-full.mjs fail <runner> <appId> <drive, as T:> [keep]    keep turns on "Keep the game at specific version"
//        node disk-full.mjs retry <runner> <appId> <drive>                 then: node verify.mjs <runner> <appId> intact
// A retry may end in Windows' permission question. Left alone for two minutes, it counts as declined and GameLib offers Try again.
//        node disk-full.mjs remove <runner> <appId> <drive>                uninstalls it again
import { execFileSync } from 'node:child_process'
import { closeSync, existsSync, ftruncateSync, mkdirSync, openSync, readdirSync, statSync, statfsSync } from 'node:fs'
import { join } from 'node:path'
import { go, page, sleep, until } from './drive.mjs'
import { check, finish, log, logLines, main, markLog, notices } from './games.mjs'
import { toasts } from './toasts.mjs'

const [part, runner, id, drive, keep] = process.argv.slice(2)
const MB = 1 << 20
const root = `${drive}\\`
const games = join(root, 'Games')
const free = () => { const s = statfsSync(root); return s.bavail * s.bsize }
const filler = join(root, 'filler.bin')
const resize = (bytes) => { const f = openSync(filler, existsSync(filler) ? 'r+' : 'w'); try { ftruncateSync(f, Math.max(0, Math.floor(bytes))) } finally { closeSync(f) } }
const filled = () => statSync(filler, { throwIfNoEntry: false })?.size ?? 0
/** Leaves `bytes` free, by the filler alone. */
const leave = (bytes) => resize(filled() + free() - bytes)
const files = (dir) => (existsSync(dir) ? readdirSync(dir, { recursive: true, withFileTypes: true }).filter((e) => e.isFile()).map((e) => join(e.parentPath, e.name)) : [])
const size = (dir) => { const all = files(dir); return { files: all.length, mb: Math.round(all.reduce((n, f) => n + (statSync(f, { throwIfNoEntry: false })?.size ?? 0), 0) / MB) } }
const info = () => page(async (id, runner) => { const g = await window.api.getGameInfo(id, runner); return { title: g?.title, installed: !!g?.is_installed, folder: g?.install?.install_path, version: g?.install?.version, build: g?.install?.buildId, pinned: g?.install?.pinnedVersion } }, id, runner)
const queue = () => page(async (id) => {
  const q = await window.api.getDMQueueInformation()
  const pick = (e) => { const { gameInfo, size, ...params } = e.params; return { status: e.status, type: e.type, params } }
  return { state: q.state, waiting: q.elements.map((e) => e.params.appName), mine: q.elements.filter((e) => e.params.appName === id).map(pick), ended: q.finished.filter((e) => e.params.appName === id).map(pick) }
}, id)
const openPage = async (want) => {
  await go(`#/gamepage/${runner}/${id}`)
  await until('the page', 20, async () => (await page((id) => location.hash.endsWith(id), id)) && want.test(await main()))
  await sleep(1000)
}
/** The game's rows on the Downloads page, with the names of their buttons. */
const rows = (title) => page((title) => [...document.querySelectorAll('.downloadManagerListItem, .downloadHero')].filter((r) => r.innerText.toLowerCase().includes(title.toLowerCase())).map((r) => ({ text: r.innerText.replace(/\s*\n\s*/g, ' | '), buttons: [...r.querySelectorAll('button')].map((b) => b.title || b.ariaLabel || b.innerText.trim()) })), title)
/** Programs that a store starts to set a game up, and Windows' permission window. */
const setups = () => execFileSync('tasklist', ['/FO', 'CSV', '/NH'], { encoding: 'utf8' }).split('\n').map((l) => l.split('","')[0].slice(1)).filter((n) => /^(consent|unins\d+|dxsetup|vc_?redist.*|msiexec|scriptinterpreter|isi|setup.*|.*prereq.*)\.exe$/i.test(n) || /\.tmp$/i.test(n))
const shown = new Set()
const look = async () => { const n = (await notices().catch(() => '')).trim(); if (n) shown.add(n.replace(/\s*\n\s*/g, ' | ')) }
const words = () => logLines(/Failed to install|disk|Finished Installation|redist|setup|elevated|uninstall|retry/i).map((l) => l.slice(11, 230))

const fail = async () => {
  const game = await info()
  if (game.installed) throw new Error('it is installed')
  mkdirSync(games, { recursive: true })
  if (readdirSync(games).length) log({ alreadyThere: readdirSync(games) })
  await openPage(/^install/i)
  await page(() => document.querySelector('button.mainBtn').click())
  const dialog = () => page(() => { const d = [...document.querySelectorAll('[role=dialog], dialog')].find((e) => e.offsetParent || e.open); const b = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^install$/i.test(b.innerText.trim())); return d && b && !b.disabled && /\d [MG]iB/.test(d.innerText) ? d.innerText.replace(/\s*\n\s*/g, ' | ') : null })
  const first = (await until('the install dialog', 60, dialog)).got
  const [, n, unit] = first.match(/Install Size: \| ([\d.]+) ([MG])iB/)
  const need = Number(n) * (unit === 'G' ? 1024 : 1) * MB
  leave(need * 1.25 + 300 * MB)
  await page((path) => {
    const input = document.querySelector('#setinstallpath')
    input.focus()
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, path)
    input.dispatchEvent(new Event('input', { bubbles: true }))
  }, games)
  await sleep(300)
  // Enter saves the path. A blur does not reach the page while its window is behind another one.
  await page(() => document.querySelector('#setinstallpath').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })))
  if (keep) { await sleep(500); await page(() => document.querySelector('#buildsSelectorToggle').click()) }
  await sleep(2000)
  const second = (await until('the dialog with the new folder', 20, dialog)).got
  log({ dialog: second, freeMb: Math.round(free() / MB), setupsBefore: setups() })
  // The text in the box alone proves nothing: the window counts the space of the folder that it really uses.
  const total = Number(second.match(/free of ([\d.]+) GiB/)?.[1])
  const real = (statfsSync(root).blocks * statfsSync(root).bsize) / 1024 ** 3
  if (/Not saved/i.test(second) || !(Math.abs(total - real) < 0.2)) throw new Error('the window does not use the test disk, so nothing was installed')
  const before = free()
  markLog()
  const t = Date.now()
  await page(() => [...document.querySelectorAll('[role=dialog] button, dialog button')].find((b) => /^install$/i.test(b.innerText.trim())).click())
  const sent = (await until('the download in the queue', 15, async () => (await queue()).mine[0])).got
  if (!sent.params.path.toLowerCase().startsWith(root.toLowerCase())) {
    await page((id, runner) => window.api.cancelDownload(false, id, runner), id, runner)
    throw new Error(`it went to ${sent.params.path}, so it was stopped`)
  }
  await until('a third of the game', 1200, async () => before - free() > need / 3)
  // Again and again, as the store closes and opens files while the disk fills.
  const fillAt = Date.now() - t
  const full = setInterval(() => { try { if (free() > 64 * 1024) leave(0) } catch {} }, 100)
  const seen = new Set()
  try {
    await until('the end of the install', 300, async () => { await look(); setups().forEach((s) => seen.add(s)); const q = await queue(); return q.ended.length && !q.mine.length })
  } finally { clearInterval(full) }
  const ms = Date.now() - t
  // Long enough to see a download that starts itself again, or a setup that runs all the same.
  for (let i = 0; i < 10; i++) { await sleep(1000); await look(); setups().forEach((s) => seen.add(s)) }
  const now = await info()
  const q = await queue()
  const told = toasts(t - 1000, /./s).filter((x) => x.includes(game.title))
  const folders = readdirSync(games).map((f) => ({ f, ...size(join(games, f)) }))
  check('the message names the full disk', [...shown, ...told].some((x) => /Installation failed: the disk is full/.test(x)), { fillAtMs: fillAt, ms, shown: [...shown], told, log: words().slice(-8) })
  check('not installed, and its files are kept', !now.installed && folders.some((f) => f.files), { installed: now.installed, button: await main(), folders, freeKb: Math.round(free() / 1024) })
  check('nothing started again, and no setup or permission question', !q.mine.length && q.ended.length === 1 && q.ended[0].status === 'error' && !seen.size, { setups: [...seen], queue: q })
  await go('#/download-manager')
  await sleep(2000)
  const [row] = (await rows(game.title)).filter((r) => /\(Failed\)/.test(r.text))
  check('the row reads (Failed), with Retry and Remove', row && String(row.buttons) === 'Retry,Remove from Downloads', await rows(game.title))
}

const retry = async () => {
  const game = await info()
  const before = (await queue()).ended.find((e) => e.status === 'error')
  if (!before || game.installed) throw new Error('there is no failed install')
  resize(0)
  await go('#/download-manager')
  await sleep(2000)
  markLog()
  const t = Date.now()
  // A retry that runs already is only watched to its end.
  const running = (await queue()).mine.length > 0
  if (!running) await page((title) => {
    const row = [...document.querySelectorAll('.downloadManagerListItem')].find((r) => r.innerText.toLowerCase().includes(title.toLowerCase()) && /\(Failed\)/.test(r.innerText))
    ;[...row.querySelectorAll('button')].find((b) => b.title === 'Retry').click()
  }, game.title)
  // An Amazon game's details are read first, 5 s here, and it joins the queue after that.
  await until('the retry in the queue', 30, async () => (await queue()).mine.length)
  log({ attached: running, queuedMs: Date.now() - t })
  const during = []
  const seen = new Set()
  await until('the install', 2400, async () => {
    await look()
    setups().forEach((s) => seen.add(s))
    const now = await rows(game.title)
    const key = JSON.stringify(now.map((r) => r.buttons))
    if (now.length && during.at(-1)?.key !== key) during.push({ key, at: Date.now() - t, rows: now.map((r) => ({ text: r.text.slice(0, 110), buttons: r.buttons })) })
    const q = await queue()
    return !q.mine.length && q.ended.some((e) => e.status === 'done' || e.status === 'error')
  })
  const ms = Date.now() - t
  // Epic's list of games is read again first, which took 6 s.
  await until('the game to show as installed', 20, async () => (await info()).installed).catch(() => {})
  const shownMs = Date.now() - t - ms
  await sleep(2000)
  await look()
  const [now, q] = [await info(), await queue()]
  const same = (a, b) => { const all = [...new Set([...Object.keys(a), ...Object.keys(b)])]; return all.filter((k) => JSON.stringify(a[k]) !== JSON.stringify(b[k])) }
  const after = q.ended.find((e) => e.status === 'done')
  check('Retry installs it', now.installed && after, { ms, shownMs, ...now, shown: [...shown], setups: [...seen], log: words().slice(-8), ended: q.ended.map((e) => e.status) })
  check('with the same choices', after && !same(before.params, after.params).length, { changed: after && same(before.params, after.params), params: after?.params })
  check('while it runs, the failed row has only its X', during.some((d) => d.rows.some((r) => /\(Failed\)/.test(r.text))) ? during.every((d) => d.rows.filter((r) => /\(Failed\)/.test(r.text)).every((r) => !r.buttons.includes('Retry') || d.at < 1500)) : true, during.map(({ key, ...d }) => d))
}

const remove = async () => {
  const game = await info()
  if (!game.installed || !game.folder.toLowerCase().startsWith(games.toLowerCase())) throw new Error(`not on the test disk: ${game.folder}`)
  await openPage(/^play/i)
  // An Amazon game's page first runs nile for its details, and an uninstall that starts meanwhile is refused.
  if (runner === 'nile') await sleep(15000)
  await page(() => [...document.querySelectorAll('[role=tab]')].find((x) => /^install/i.test(x.innerText.trim())).click())
  await sleep(500)
  markLog()
  await page(() => [...document.querySelectorAll('.dangerButton')].find((b) => /^uninstall/i.test(b.innerText.trim())).click())
  await until('the box with the name', 10, () => page((title) => { const d = [...document.querySelectorAll('[role=dialog], dialog')].find((x) => x.innerText.toLowerCase().includes(title.toLowerCase())); const b = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^(yes|uninstall)/i.test(b.innerText.trim())); return b && !b.disabled && (b.click(), true) }, game.title))
  await until('the game removed', 150, async () => !(await info()).installed && /^install/i.test(await main()))
  await sleep(1500)
  check('uninstalled from the test disk', !files(game.folder).length, { left: readdirSync(games), log: words().slice(-5) })
}

try {
  if (!/^[A-Z]:$/i.test(drive ?? '') || !/^\w/.test(id ?? '')) throw new Error('see the usage at the top')
  if (/^c:$/i.test(drive) || statfsSync(root).blocks * statfsSync(root).bsize > 20 * 1024 * MB) throw new Error('that is no small test disk')
  await ({ fail, retry, remove })[part]()
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), button: await main().catch(() => null), notices: await notices().catch(() => null), log: words().slice(-6) })
}
finish()
