// LIVE-CHECKS D2 on Windows: quit GameLib while it uninstalls a game, from the tray and with the window's X, and answer No both times.
// The uninstall then goes on. IT REALLY DELETES THE GAME. Windows may ask for permission for GOG's uninstaller.
// A Steam game needs Steam closed, and is gone within seconds: there it quits once, with the X, at once after the Yes.
// Usage: node quit-uninstall.mjs <runner> <appId>
import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync } from 'node:fs'
import { basename, dirname, resolve } from 'node:path'
import { go, page, sleep, until } from './drive.mjs'
import { check, finish, log, logLines, main, markLog, notices } from './games.mjs'
import { helper } from './quit-box.mjs'

const [runner, id] = process.argv.slice(2)
const pids = () => [...execFileSync('tasklist', ['/FI', 'IMAGENAME eq gamelib-shell.exe', '/NH', '/FO', 'CSV'], { encoding: 'utf8' }).matchAll(/"gamelib-shell\.exe","(\d+)"/g)].map((m) => m[1])
const info = () => page(async (id, runner) => { const g = await window.api.getGameInfo(id, runner); return { title: g?.title, installed: g?.is_installed, folder: g?.install?.install_path } }, id, runner)
const click = (selector, text) => page((selector, text) => {
  const el = [...document.querySelectorAll(selector)].find((x) => x.offsetParent && new RegExp(text, 'i').test(x.innerText.trim()))
  if (!el) throw `no "${text}"`
  el.click()
}, selector, text)

const steamRuns = () => execFileSync('tasklist', ['/FI', 'IMAGENAME eq steam.exe', '/NH'], { encoding: 'utf8' }).includes('steam.exe')

let ui
try {
  if (!runner || !/^\w+$/.test(id ?? '')) throw new Error('see the usage at the top')
  const [pid, more] = pids()
  if (!pid || more) throw new Error('not exactly one GameLib')
  await go(`#/gamepage/${runner}/${id}`)
  await until('the page', 15, async () => (await page((id) => location.hash.endsWith(id), id)) && /^play/i.test(await main()))
  await sleep(1000)
  const game = await info()
  const folder = resolve(game.folder)
  const count = () => existsSync(folder) ? readdirSync(folder, { recursive: true }).length : 0
  const others = () => readdirSync(dirname(folder)).filter((n) => n !== basename(folder)).sort().join('|')
  if (runner === 'steam') {
    const route = await page((id) => window.api.getSteamDeleteRoute(id), id)
    log({ route })
    if (route.gamelibDelete !== true || route.delegated !== false || steamRuns()) throw new Error('Steam runs, or GameLib would not delete it itself')
  }
  const [entries, othersBefore] = [count(), others()]
  log({ uninstall: id, ...game, entries })
  ui = await helper(pid)
  await click('[role=tab]', '^install')
  await sleep(500)
  markLog()
  await click('.dangerButton', '^uninstall')
  const { got: asked } = await until('the box with the name', 10, () => page((title) => {
    const d = [...document.querySelectorAll('[role=dialog], dialog')].find((x) => /uninstall/i.test(x.innerText))
    const yes = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^(yes|uninstall)/i.test(b.innerText.trim()))
    // The name loads a moment after the box.
    return yes && !yes.disabled && d.innerText.includes(title) && d.innerText
  }, game.title))
  log({ box: asked })
  await click('[role=dialog] button, dialog button', '^(yes|uninstall)')
  const t = Date.now()
  const quits = []
  if (runner !== 'steam') await until('the uninstall', 10, () => logLines(/Executing uninstall command|Removing <path>/).length)
  for (const how of runner === 'steam' ? ['close'] : ['tray', 'close']) {
    const before = count()
    await ui.ask(how)
    const box = await ui.ask('box')
    await ui.ask('press no')
    quits.push({ how, at: Date.now() - t, entries: before, text: box.text, buttons: box.buttons })
    await sleep(300)
  }
  check(`D2 the box names the uninstall, from ${quits.length > 1 ? 'the tray and from ' : ''}the X`, quits.every((q) => /A game is being uninstalled/.test(q.text) && /Quit anyway\?/.test(q.text)), quits)
  // Long, as a permission question of Windows waits for a person.
  const { ms } = await until('the game removed', 150, async () => !existsSync(folder) && /^install/i.test(await main()))
  await sleep(2000)
  check('D2 No: GameLib stays and the uninstall finishes', pids().join() === pid && !existsSync(folder) && !(await info()).installed, {
    ms, button: await main(), notices: await notices(), log: logLines(/quit \(|uninstall|Removing|deleting|removed|elevated|permission/i).map((l) => l.slice(11, 220)),
  })
  check('D2 nothing else in the games folder changed', others() === othersBefore)
  if (runner === 'steam') check('D2 Steam stayed closed', !steamRuns())
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), button: await main().catch(() => null), notices: await notices().catch(() => null), log: logLines(/uninstall|Removing|elevated/i).slice(-8) })
}
ui?.end()
finish()
