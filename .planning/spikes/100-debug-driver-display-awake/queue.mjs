// LIVE-CHECKS C1 to C3 on Windows: pause, resume and remove GOG downloads with the buttons of the Downloads page.
// Give two games that are not installed, the bigger one first. Both go to the default folder.
// Usage: node queue.mjs remove <bigId> <smallId>    C2. Nothing is installed at the end, and Windows asks nothing
//        node queue.mjs resume <bigId> <smallId>    C1 and C3. INSTALLS both; Windows asks for permission once for each
//        node queue.mjs uninstall <id>              takes one of them away again
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { go, logFolder, page, sleep, until } from './drive.mjs'
import { check, finish, log, logLines, main, markLog, notices } from './games.mjs'
import { toasts } from './toasts.mjs'

const [part, ...ids] = process.argv.slice(2)
const files = (dir) => (existsSync(dir) ? readdirSync(dir, { recursive: true, withFileTypes: true }).filter((e) => e.isFile()).map((e) => join(e.parentPath, e.name)) : [])
const size = (dir) => { const all = files(dir); return { there: existsSync(dir), files: all.length, bytes: all.reduce((n, f) => n + (statSync(f, { throwIfNoEntry: false })?.size ?? 0), 0) } }
const info = (id) => page(async (id) => { const g = await window.api.getGameInfo(id, 'gog'); return { id, title: g.title, installed: !!g.is_installed, folder: g.install?.install_path } }, id)
const queue = () => page(async () => {
  const q = await window.api.getDMQueueInformation()
  const pick = (e) => ({ id: e.params.appName, status: e.status, userPaused: e.userPaused, path: e.params.path })
  return { state: q.state, list: q.elements.map(pick), ended: q.finished.map(pick) }
})
const ended = async (id) => (await queue()).ended.filter((e) => e.id === id).map((e) => e.status)
const rows = () => page(() => [...document.querySelectorAll('.downloadHero, .downloadManagerListItem')].map((r) => ({ hero: r.classList.contains('downloadHero'), list: r.closest('.dmSection')?.querySelector('.dmSection__title')?.innerText.trim() ?? '', text: r.innerText.replace(/\s*\n\s*/g, ' | '), buttons: [...r.querySelectorAll('button')].map((b) => b.title || b.innerText.trim()) })))
const row = async (title, list) => (await rows()).find((r) => r.text.toLowerCase().startsWith(title.toLowerCase()) && (list === 'hero' ? r.hero : r.list.toLowerCase().startsWith(list)))
/** Presses a button of the game's row, by its title. */
const pressRow = (title, list, button) => page((title, list, button) => {
  const r = [...document.querySelectorAll('.downloadHero, .downloadManagerListItem')].find((r) => r.innerText.toLowerCase().trim().startsWith(title.toLowerCase()) && (list === 'hero' ? r.classList.contains('downloadHero') : (r.closest('.dmSection')?.querySelector('.dmSection__title')?.innerText ?? '').toLowerCase().startsWith(list)))
  const b = [...(r?.querySelectorAll('button') ?? [])].find((b) => b.title === button)
  if (!b) throw `no ${button} at ${title} in ${list}`
  b.click()
}, title, list, button)
const answer = (button) => page((button) => {
  const d = [...document.querySelectorAll('[role=dialog], dialog')].find((e) => e.offsetParent || e.open)
  const b = [...(d?.querySelectorAll('button') ?? [])].find((b) => b.innerText.trim().toLowerCase() === button.toLowerCase())
  return b ? (b.click(), d.innerText.replace(/\s*\n\s*/g, ' | ')) : null
}, button)
const downloads = async () => { await go('#/download-manager'); await sleep(1500) }
// The default folder and what was in it before anything was installed.
let base
let known = []
const install = async (game) => {
  await go(`#/gamepage/gog/${game.id}`)
  await until('the page', 20, async () => (await page((id) => location.hash.endsWith(id), game.id)) && /^(install|resume|continue)/i.test(await main()))
  await sleep(1000)
  await page(() => document.querySelector('button.mainBtn').click())
  const dialog = (await until('the install dialog', 60, () => page(() => {
    const d = [...document.querySelectorAll('[role=dialog], dialog')].find((e) => e.offsetParent || e.open)
    const b = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^(install|continue downloading)$/i.test(b.innerText.trim()))
    return b && !b.disabled && /free of [\d.]+ [GT]iB/.test(d.innerText) ? { path: document.querySelector('#setinstallpath').value } : null
  }))).got
  if (dialog.path !== base) throw new Error(`it would go to ${dialog.path}`)
  await page(() => [...document.querySelectorAll('[role=dialog] button, dialog button')].find((b) => /^(install|continue downloading)$/i.test(b.innerText.trim())).click())
  await until(`${game.title} in the queue`, 20, async () => (await queue()).list.some((e) => e.id === game.id))
}
/** The folder of each of the two games, by what came into being. */
const mine = {}
const others = () => Object.fromEntries(known.map((f) => [f, size(join(base, f))]))
const folderOf = async (game) => {
  const { got } = await until(`the folder of ${game.title}`, 90, () => readdirSync(base).find((f) => !known.includes(f) && !Object.values(mine).includes(f)))
  return (mine[game.id] = got)
}
const partly = (game, mb) => until(`${mb} MB of ${game.title}`, 150, async () => {
  const q = await queue()
  if (q.list[0]?.id !== game.id || q.state !== 'running') throw new Error(`${game.title} is not the one that runs: ${JSON.stringify(q.list)}`)
  return size(join(base, mine[game.id])).bytes > mb * 1e6
})
const percent = (title) => (logLines(new RegExp(`Progress for ${title}`)).at(-1) ?? '').slice(33, 130)
/** Waits for a folder that nobody writes to any more. */
const settled = async (dir) => { let last; await until('a quiet folder', 20, async () => { const now = JSON.stringify(size(dir)); const same = now === last; last = now; return same }); return size(dir) }

const removal = async (big, small) => {
  // With the small one paused already, an earlier run ended after the first way: only the second is left.
  const again = (await queue()).list[0]?.id === small.id
  if (again) {
    for (const g of [big, small]) mine[g.id] = known.find((f) => f === g.title)
    known = known.filter((f) => !Object.values(mine).includes(f))
  }
  const rest = others()
  if (!again) {
    await install(big)
    await folderOf(big)
    await install(small)
    await partly(big, 20)
    await downloads()
    await pressRow(big.title, 'hero', 'Pause download')
    await until(`${small.title} running`, 30, async () => { const q = await queue(); return q.state === 'running' && q.list[0].id === small.id })
    await folderOf(small)
    await pressRow(small.title, 'hero', 'Pause download')
    await until('both paused', 20, async () => { const q = await queue(); return q.list.length === 2 && q.list.every((e) => e.userPaused) })
  }
  for (const way of again ? ['Delete Files'] : ['Stop & Keep Files', 'Delete Files']) {
    const dir = join(base, mine[big.id])
    if (way === 'Delete Files') {
      await install(big)
      await until(`${big.title} running again`, 30, async () => (await queue()).list[0]?.id === big.id && (await queue()).state === 'running')
      await sleep(8000)
      await downloads()
      await pressRow(big.title, 'hero', 'Pause download')
      await until('it paused', 20, async () => (await queue()).list.find((e) => e.id === big.id)?.userPaused)
    }
    await downloads()
    const [had, smallHad] = [await settled(dir), await settled(join(base, mine[small.id]))]
    const list = (await row(big.title, 'up next')) ? 'up next' : 'hero'
    const shown = await row(big.title, list)
    await pressRow(big.title, list, list === 'hero' ? 'Pause/Cancel' : 'Remove from Downloads').catch(async (e) => { log({ rows: (await rows()).slice(0, 3) }); throw e })
    const question = (await until('the question', 10, () => answer(way))).got
    await until('it gone from the queue', 30, async () => !(await queue()).list.some((e) => e.id === big.id))
    await sleep(3000)
    const now = way === 'Delete Files' ? size(dir) : await settled(dir)
    const q = await queue()
    check(`C2 ${way}: the part-downloaded folder is ${way === 'Delete Files' ? 'gone' : 'kept'}`, way === 'Delete Files' ? !now.there : now.there && now.files === had.files && now.bytes === had.bytes, { had, now, question, row: shown, ended: await ended(big.id) })
    check(`C2 ${way}: nothing else changed`, JSON.stringify(others()) === JSON.stringify(rest) && q.list.length === 1 && q.list[0].id === small.id && q.list[0].userPaused && JSON.stringify(size(join(base, mine[small.id]))) === JSON.stringify(smallHad), { queue: q.list, small: smallHad, others: Object.keys(rest) })
  }
  await downloads()
  const list = (await row(small.title, 'up next')) ? 'up next' : 'hero'
  await pressRow(small.title, list, list === 'hero' ? 'Pause/Cancel' : 'Remove from Downloads')
  await until('the question', 10, () => answer('Delete Files'))
  await until('an empty queue', 30, async () => !(await queue()).list.length)
  await sleep(2000)
  check('tidied up', JSON.stringify(readdirSync(base)) === JSON.stringify(known) && JSON.stringify(others()) === JSON.stringify(rest), { base: readdirSync(base) })
}

const resume = async (big, small) => {
  const rest = others()
  await install(big)
  await folderOf(big)
  await install(small)
  await partly(big, 20)
  await downloads()
  const at = percent(big.title)
  await pressRow(big.title, 'hero', 'Pause download')
  await until(`${small.title} running`, 30, async () => { const q = await queue(); return q.state === 'running' && q.list[0].id === small.id })
  await sleep(1500)
  const paused = await row(big.title, 'up next')
  check('C1 the other one starts, and the paused one sits under Up Next with Resume', (await row(small.title, 'hero')) && /\(Paused\)/.test(paused?.text ?? '') && paused.buttons.includes('Resume download'), { pausedAt: at, paused, queue: (await queue()).list })
  await pressRow(big.title, 'up next', 'Resume download')
  await sleep(2000)
  const q = await queue()
  const waits = await row(big.title, 'up next')
  check('C1 Resume waits its turn', q.list[0].id === small.id && q.state === 'running' && waits && !/\(Paused\)/.test(waits.text), { waits, queue: q.list })
  // Windows' question for the first game's setup comes in here, and the second one's at the end.
  await until(`${small.title} ended`, 400, async () => !(await queue()).list.some((e) => e.id === small.id))
  const first = (await until(`${big.title} running`, 30, async () => { const q = await queue(); return q.state === 'running' && q.list[0]?.id === big.id && q })).got
  check('C1 it runs when the other one has ended', (await info(small.id)).installed, { small: await info(small.id), ended: await ended(small.id), queue: first.list })
  const t = Date.now()
  await until(`${big.title} ended`, 600, async () => !(await queue()).list.length)
  await sleep(3000)
  const now = await info(big.id)
  const text = readFileSync(`${logFolder}/games/${big.id}_gog/install.log`, 'utf8').trim().split(/\r?\n/)
  check('C3 the resumed download ends as installed', now.installed && (await ended(big.id))[0] === 'done', { secondsAfterResume: Math.round((Date.now() - t) / 1000), ...now, ended: await ended(big.id), told: toasts(t - 1000, /./s).filter((x) => x.includes(big.title)), folder: size(now.folder ?? ''), installLog: text.filter((l) => /V2|API|Progress/.test(l)).filter((l, i, a) => i < 6 || i > a.length - 3).map((l) => l.slice(0, 160)) })
  check('nothing else changed', JSON.stringify(others()) === JSON.stringify(rest), { others: Object.keys(rest) })
}

const uninstall = async (game) => {
  const now = await info(game.id)
  if (!now.installed) throw new Error('it is not installed')
  await go(`#/gamepage/gog/${game.id}`)
  await until('the page', 20, async () => (await page((id) => location.hash.endsWith(id), game.id)) && /^play/i.test(await main()))
  await sleep(1000)
  await page(() => [...document.querySelectorAll('[role=tab]')].find((x) => /^install/i.test(x.innerText.trim())).click())
  await sleep(500)
  await page(() => [...document.querySelectorAll('.dangerButton')].find((b) => /^uninstall/i.test(b.innerText.trim())).click())
  await until('the box with the name', 10, () => page((title) => { const d = [...document.querySelectorAll('[role=dialog], dialog')].find((x) => x.innerText.includes(title)); const b = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^(yes|uninstall)/i.test(b.innerText.trim())); return b && !b.disabled && (b.click(), true) }, game.title))
  await until('the game removed', 150, async () => !(await info(game.id)).installed)
  await sleep(1500)
  check('uninstalled', !files(now.folder).length, { folderLeft: existsSync(now.folder) })
}

markLog()
try {
  if (!['remove', 'resume', 'uninstall'].includes(part) || ids.length !== (part === 'uninstall' ? 1 : 2) || !ids.every((id) => /^\d+$/.test(id))) throw new Error('see the usage at the top')
  const games = await Promise.all(ids.map(info))
  if (part !== 'uninstall' && (games.some((g) => g.installed) || (await queue()).list.some((e) => part !== 'remove' || e.id !== ids[1] || !e.userPaused))) throw new Error('one of them is installed, or the queue is not empty')
  base = (await page(() => window.api.requestAppSettings())).defaultInstallPath.replaceAll('/', '\\')
  known = readdirSync(base)
  await { remove: removal, resume, uninstall }[part](...games)
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), queue: await queue().then((q) => q.list).catch(() => null), notices: await notices().catch(() => null), log: logLines(/WARN|ERROR/).slice(-6).map((l) => l.slice(0, 220)) })
}
finish()
