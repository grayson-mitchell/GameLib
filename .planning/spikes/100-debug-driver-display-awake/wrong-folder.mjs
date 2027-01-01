// LIVE-CHECKS G6 on Windows: a GOG game's folder is moved by hand and GameLib is told with "Wrong folder?", through its real folder picker.
// Usage, in this order, with the game closed and GameLib started again between the first two:
//   node wrong-folder.mjs away <appId> <new place, a folder that does not exist yet, on the same drive>
//   node wrong-folder.mjs after <appId> <new place>
//   node wrong-folder.mjs back <appId> <new place> <old place>
import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, renameSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { go, page, running, sleep, until } from './drive.mjs'
import { check, finish, log, logLines, main, markLog, notices } from './games.mjs'
import { helper } from './quit-box.mjs'

const [part, id, place, home] = process.argv.slice(2)
const known = () => page(async (id) => { const g = await window.api.getGameInfo(id, 'gog'); return { installed: g?.is_installed, folder: g?.install?.install_path } }, id)
const processes = (folder) => running(resolve(folder).replaceAll('\\', '/') + '/')
const entries = (folder) => readdirSync(folder, { recursive: true }).length
const button = (text) => page((text) => {
  const el = [...document.querySelectorAll('button, [role=tab], a')].find((x) => x.offsetParent && new RegExp(text, 'i').test(x.innerText.trim()))
  if (!el || el.disabled || el.ariaDisabled === 'true') throw `"${text}" is ${el ? 'off: ' + el.title : 'not there'}`
  el.click()
}, text)
/** The Location row, as the page shows it. */
const row = () => page(() => {
  let el = [...document.querySelectorAll('button, a')].find((x) => /^(wrong folder|setting folder)/i.test(x.innerText.trim()))
  while (el && !/^location/i.test(el.innerText.trim())) el = el.parentElement
  return el?.innerText.replace(/\s*\n\s*/g, ' | ') ?? ''
})
const openPage = async () => {
  await go(`#/gamepage/gog/${id}`)
  await until('the page', 15, async () => (await page((id) => location.hash.endsWith(id), id)) && /^play/i.test(await main()))
  await sleep(1000)
  await button('^install$')
  await sleep(500)
}
let ui
const choose = async (folder) => {
  markLog()
  await button('^wrong folder')
  const { got } = await until('the question', 10, () => page(() => [...document.querySelectorAll('[role=dialog], dialog')].map((d) => d.innerText).find((x) => /yes/i.test(x))))
  await button('^yes$')
  const picker = await ui.ask(`folder ${folder}`)
  await sleep(2500)
  return { question: got.replace(/\s*\n\s*/g, ' | '), picker, row: await row(), ...(await known()), log: logLines(/change_install|changeInstall|install path|not-the-game/i).map((l) => l.slice(11, 240)) }
}

try {
  if (!/^\d+$/.test(id ?? '') || !place || (part === 'back' && !home)) throw new Error('see the usage at the top')
  const pids = [...execFileSync('tasklist', ['/FI', 'IMAGENAME eq gamelib-shell.exe', '/NH', '/FO', 'CSV'], { encoding: 'utf8' }).matchAll(/"gamelib-shell\.exe","(\d+)"/g)].map((m) => m[1])
  if (pids.length !== 1) throw new Error('not exactly one GameLib')
  ui = await helper(pids[0])
  const now = (await known()).folder
  const same = (a, b) => resolve(a).toLowerCase() === resolve(b).toLowerCase()
  if (processes(now).length) throw new Error('the game runs')
  if (part === 'away') {
    if (existsSync(place) || !existsSync(now)) throw new Error('the new place exists, or the old one does not')
    await openPage()
    const before = entries(now)
    renameSync(now, place)
    log({ moved: now, to: place, entries: before })
    const above = await choose(dirname(resolve(place)))
    check('G6 the folder above is refused', above.picker.closed && same(above.folder, now) && /couldn.t|could not/i.test(above.row) && above.log.some((l) => l.includes('not-the-game-folder')), above)
    const own = await choose(resolve(place))
    check("G6 the game's own folder is taken", own.picker.closed && same(own.folder, place) && own.row.toLowerCase().includes(resolve(place).toLowerCase()) && own.installed, own)
  } else if (part === 'after') {
    await openPage()
    check('G6 it survives a restart', same(now, place) && (await row()).toLowerCase().includes(resolve(place).toLowerCase()), { now, row: await row() })
    await page(() => document.querySelector('button.mainBtn').click())
    const { ms } = await until('the game', 60, async () => processes(place).length && /stop|playing/i.test(await main()))
    await sleep(6000)
    const alive = processes(place)
    check('G6 the game starts from there', alive.length, { ms, button: await main(), processes: alive.map((p) => p.slice(0, 120)), notices: await notices() })
    await page(() => document.querySelector('button.mainBtn').click())
    await until('the end', 30, async () => !processes(place).length && /^play/i.test(await main()))
  } else if (part === 'back') {
    await openPage()
    if (!existsSync(home)) renameSync(place, home)
    const own = await choose(resolve(home))
    check('the game is back in its old folder', same(own.folder, home) && existsSync(home) && !existsSync(place) && own.installed, { ...own, entries: entries(home) })
  } else throw new Error('unknown part')
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), row: await row().catch(() => null), notices: await notices().catch(() => null) })
}
ui?.end()
finish()
