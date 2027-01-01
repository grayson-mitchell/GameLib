// LIVE-CHECKS C4, second half, on Windows: with GOG's shared setup files paused, an Epic download behind them goes ahead and the GOG game waits.
// The GOG game must need setup files that GameLib's redist folder does not have (Empire Earth Gold: DirectX). Neither game may be installed.
// INSTALLS both in the default folder; Windows asks for permission once, for the GOG game's setup. `node queue.mjs uninstall <gogId>`
// and `node saves.mjs uninstall <epicId>` take them away again.
// Usage: node redist.mjs <gogId> <epicId>
import { go, page, sleep, until } from './drive.mjs'
import { check, finish, logLines, main, markLog, notices } from './games.mjs'

const [gogId, epicId] = process.argv.slice(2)
const REDIST = 'gog-redist'
const info = (id, runner) => page(async (id, runner) => { const g = await window.api.getGameInfo(id, runner); return { id, runner, title: g.title, installed: !!g.is_installed, folder: g.install?.install_path } }, id, runner)
const queue = () => page(async () => {
  const q = await window.api.getDMQueueInformation()
  const pick = (e) => ({ id: e.params.appName, status: e.status, userPaused: e.userPaused, path: e.params.path })
  return { state: q.state, list: q.elements.map(pick), ended: q.finished.map(pick) }
})
const rows = () => page(() => [...document.querySelectorAll('.downloadHero, .downloadManagerListItem')].map((r) => ({ hero: r.classList.contains('downloadHero'), list: r.closest('.dmSection')?.querySelector('.dmSection__title')?.innerText.trim() ?? '', text: r.innerText.replace(/\s*\n\s*/g, ' | '), buttons: [...r.querySelectorAll('button')].map((b) => b.title || b.innerText.trim()) })))
const row = async (title, list) => (await rows()).find((r) => r.text.toLowerCase().startsWith(title.toLowerCase()) && (list === 'hero' ? r.hero : r.list.toLowerCase().startsWith(list)))
/** Presses a button of the game's row, by its title. */
const pressRow = (title, list, button) => page((title, list, button) => {
  const r = [...document.querySelectorAll('.downloadHero, .downloadManagerListItem')].find((r) => r.innerText.toLowerCase().trim().startsWith(title.toLowerCase()) && (list === 'hero' ? r.classList.contains('downloadHero') : (r.closest('.dmSection')?.querySelector('.dmSection__title')?.innerText ?? '').toLowerCase().startsWith(list)))
  const b = [...(r?.querySelectorAll('button') ?? [])].find((b) => b.title === button)
  if (!b) throw `no ${button} at ${title} in ${list}`
  b.click()
}, title, list, button)
const downloads = async () => { await go('#/download-manager'); await sleep(1500) }

let base
const install = async (game) => {
  await go(`#/gamepage/${game.runner}/${game.id}`)
  await until('the page', 20, async () => (await page((id) => location.hash.endsWith(id), game.id)) && /^install/i.test(await main()))
  await sleep(1000)
  await page(() => document.querySelector('button.mainBtn').click())
  await until('the install dialog', 60, () => page((base) => {
    const d = [...document.querySelectorAll('[role=dialog], dialog')].find((e) => e.offsetParent || e.open)
    const b = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^install$/i.test(b.innerText.trim()))
    if (!b || b.disabled || !/free of [\d.]+ [GT]iB/.test(d.innerText)) return null
    const path = document.querySelector('#setinstallpath').value
    if (path !== base) throw `it would go to ${path}`
    return b.click(), true
  }, base))
  await until(`${game.title} in the queue`, 40, async () => (await queue()).list.some((e) => e.id === game.id))
}
const runs = (id) => until(`${id} running`, 40, async () => { const q = await queue(); return q.state === 'running' && q.list[0]?.id === id && !q.list[0].userPaused && q })
const paused = (id) => until(`${id} paused`, 30, async () => (await queue()).list.find((e) => e.id === id)?.userPaused)
const short = (q) => `${q.state}: ${q.list.map((e) => (e.id === gogId ? 'GOG game' : e.id === epicId ? 'Epic game' : e.id) + (e.userPaused ? ' (paused)' : '')).join(', ')}`
const started = (title) => logLines(new RegExp(`(Installing|Progress for|Started) .*${title}`, 'i')).length
/** Looks at the queue for some seconds; what it was each time, without repeats. */
const watch = async (seconds) => { const seen = []; for (const t = Date.now(); Date.now() - t < seconds * 1000; await sleep(500)) { const s = short(await queue()); if (seen.at(-1) !== s) seen.push(s) } return seen }

markLog()
try {
  const [gog, epic] = [await info(gogId, 'gog'), await info(epicId, 'legendary')]
  if (gog.installed || epic.installed || (await queue()).list.length) throw new Error('one of them is installed, or the queue is not empty')
  base = (await page(() => window.api.requestAppSettings())).defaultInstallPath
  // The Epic download runs first, so that the setup files cannot be over before they are paused.
  await install(epic)
  await runs(epicId)
  await install(gog)
  const first = await queue()
  check('the setup files are queued once, ahead of the GOG game', first.list.map((e) => e.id).join() === [epicId, REDIST, gogId].join(), short(first))
  await downloads()
  await pressRow(epic.title, 'hero', 'Pause download')
  await runs(REDIST)
  const name = (await until('their row', 10, async () => (await rows()).find((r) => r.hero && r.buttons.includes('Pause download')))).got.text.split(' | ')[0]
  await pressRow(name, 'hero', 'Pause download')
  await paused(REDIST)
  await sleep(1000)
  const idle = await watch(8)
  check('with both paused nothing runs, and the GOG game waits', idle.length === 1 && !idle[0].startsWith('running') && !started(gog.title), { name, idle, rows: (await rows()).slice(0, 3) })
  const list = (await row(epic.title, 'up next')) ? 'up next' : 'hero'
  await pressRow(epic.title, list, 'Resume download')
  await runs(epicId)
  const ahead = await watch(8)
  check('the Epic download goes ahead, the GOG game still waits', ahead.every((s) => /^running: Epic game/.test(s)) && !started(gog.title), { ahead, rows: (await rows()).slice(0, 3) })
  await pressRow(name, 'up next', 'Resume download')
  await until('the setup files no longer paused', 10, async () => !(await queue()).list.find((e) => e.id === REDIST).userPaused)
  const order = []
  const note = async () => { const s = short(await queue()); if (order.at(-1) !== s) order.push(s); return s }
  await until('the end of the Epic download', 900, async () => !(await note()).includes('Epic game'))
  // Windows' question for the GOG game's setup comes in here.
  await until('the end of the queue', 560, async () => (await note()) === 'idle: ')
  await sleep(3000)
  const heads = [...new Set(order.filter((s) => s.startsWith('running')).map((s) => s.slice(9).split(/[,(]/)[0].trim()))]
  check('resumed, the setup files wait for the Epic download, and the GOG game for them', heads.join() === ['Epic game', REDIST, 'GOG game'].join(), { order })
  check('both are installed', (await info(gogId, 'gog')).installed && (await info(epicId, 'legendary')).installed, { ended: (await queue()).ended.filter((e) => [gogId, epicId].includes(e.id)).map(({ id, status }) => ({ id, status })), notices: await notices() })
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), queue: await queue().then(short).catch(() => null), rows: await rows().catch(() => null), notices: await notices().catch(() => null), log: logLines(/WARN|ERROR/).slice(-6).map((l) => l.slice(0, 220)) })
}
finish()
