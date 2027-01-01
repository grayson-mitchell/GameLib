// LIVE-CHECKS D4 on Windows: a GOG, Epic or Amazon game started from a gamelib://launch link, then GameLib quit with the window's X and Yes.
// That ends the game at once, so use one that loses nothing in its main menu. The link goes to the running GameLib as Windows hands it
// over: as the argument of a second start of the same program. Windows itself opens the installed GameLib for these links.
// Usage: node quit-game.mjs <runner> <appId>    GameLib is closed afterwards; start it again and add "after" to read what flashed
import { execFileSync, spawn } from 'node:child_process'
import { resolve } from 'node:path'
import { go, page, running, sleep, until } from './drive.mjs'
import { check, finish, log, logLines, main, markLog, notices } from './games.mjs'
import { helper } from './quit-box.mjs'

const [runner, id, part] = process.argv.slice(2)
const shells = () => [...execFileSync('tasklist', ['/FI', 'IMAGENAME eq gamelib-shell.exe', '/NH', '/FO', 'CSV'], { encoding: 'utf8' }).matchAll(/"gamelib-shell\.exe","(\d+)"/g)].map((m) => m[1])
let ui
try {
  if (!runner || !/^\w+$/.test(id ?? '')) throw new Error('see the usage at the top')
  if (part === 'after') {
    const flashed = await page(() => localStorage.getItem('__flash'))
    await page(() => localStorage.removeItem('__flash'))
    check('D4 no failure text flashed in the page before the exit', flashed === '[]', flashed)
    finish()
  }
  const [pid, more] = shells()
  if (!pid || more) throw new Error('not exactly one GameLib')
  const game = await page(async (id, runner) => { const g = await window.api.getGameInfo(id, runner); return { title: g?.title, folder: g?.install?.install_path } }, id, runner)
  const folder = resolve(game.folder).replaceAll('\\', '/') + '/'
  const processes = () => running(folder)
  if (processes().length) throw new Error('the game runs already')
  await go(`#/gamepage/${runner}/${id}`)
  await until('the page', 15, async () => (await page((id) => location.hash.endsWith(id), id)) && /^play/i.test(await main()))
  ui = await helper(pid)
  await page(() => {
    localStorage.setItem('__flash', '[]')
    new MutationObserver((all) => {
      for (const m of all) for (const n of m.addedNodes) {
        const text = n.textContent ?? ''
        if (/fail|error|couldn.t/i.test(text)) localStorage.setItem('__flash', JSON.stringify([...JSON.parse(localStorage.getItem('__flash')), text.slice(0, 200)]))
      }
    }).observe(document.body, { childList: true, subtree: true })
  })
  markLog()
  const exe = resolve(import.meta.dirname, '../../../src-tauri/target/debug/gamelib-shell.exe')
  const { GAMELIB_DRIVE_PORT, GAMELIB_DRIVE_TOKEN, ...env } = process.env
  const second = spawn(exe, [`gamelib://launch?appName=${id}&runner=${runner}`], { env, stdio: 'ignore' })
  const ended = await Promise.race([new Promise((r) => second.on('exit', () => r(true))), sleep(15000).then(() => false)])
  if (!ended) { second.kill(); throw new Error('the second start did not hand the link over') }
  const { ms } = await until('the game', 60, async () => processes().length && /stop|playing/i.test(await main()))
  await sleep(8000)
  const before = processes()
  check('D4 the link started the game', before.length && logLines(/link \(.*started/).length, { ms, button: await main(), processes: before.length, notices: await notices(), log: logLines(/link/i).map((l) => l.slice(11, 200)) })
  await ui.ask('close')
  const box = await ui.ask('box')
  const last = await ui.ask('last yes')
  await sleep(1500)
  const left = processes()
  const lines = logLines(/quit \(|exit finished|link launch failed|still running at exit|error/i).map((l) => l.slice(11, 240))
  const exitMs = Number(lines.join('\n').match(/exit finished in (\d+) ms/)?.[1] ?? NaN)
  check('D4 the box names the game', box.text.includes(game.title) && /Quit anyway\?/.test(box.text), box.text)
  check('D4 Yes: GameLib closes in time and the game with it', last.ended && !shells().length && !left.length && exitMs < 5000, { closedAfterMs: last.ms, exitMs, left })
  check('D4 no "couldn\'t start" box', !last.boxes.length && !lines.some((l) => /link launch failed/i.test(l)), { boxes: last.boxes, lines })
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), button: await main().catch(() => null), notices: await notices().catch(() => null), log: logLines(/link|launch/i).slice(-8) })
}
ui?.end()
finish()
