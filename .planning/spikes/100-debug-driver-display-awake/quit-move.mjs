// LIVE-CHECKS D1 on Windows: quit GameLib while it moves a game: No, then quit again and Yes; then the same move works.
// The move is started without its folder picker, which is a window of the system. The quits are real: the tray menu, then the
// window's X, through quit-box.ps1.
// Usage: node quit-move.mjs quit <runner> <appId> <folder on another drive>    GameLib is closed afterwards: start it again
//        node quit-move.mjs finish <runner> <appId>                             presses "Finish move" on the game's page
//        node quit-move.mjs move <runner> <appId> <folder>                      a whole move, to put the game back
import { execFileSync, spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, createReadStream, existsSync, mkdirSync, mkdtempSync, readdirSync, statSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, relative, resolve } from 'node:path'
import { createInterface } from 'node:readline'
import { DatabaseSync } from 'node:sqlite'
import { go, page, sleep, until } from './drive.mjs'
import { check, finish, log, logLines, main, markLog, notices } from './games.mjs'

const [part, runner, id, folder] = process.argv.slice(2)
const files = (root) =>
  existsSync(root) ? readdirSync(root, { recursive: true, withFileTypes: true }).filter((e) => e.isFile()).map((e) => join(e.parentPath, e.name)) : []
const size = (root) => {
  const all = files(root)
  return { files: all.length, bytes: all.reduce((n, f) => n + (statSync(f, { throwIfNoEntry: false })?.size ?? 0), 0) }
}
/** The checksum of every file, by its name in the folder. An interrupted copy can leave a file with the right size and wrong contents. */
const sums = async (root) => {
  const todo = files(root).sort()
  const all = {}
  const work = async () => {
    for (let f; (f = todo.pop()); ) {
      const h = createHash('sha256')
      for await (const chunk of createReadStream(f, { highWaterMark: 1 << 20 })) h.update(chunk)
      all[relative(root, f)] = h.digest('hex')
    }
  }
  await Promise.all(Array.from({ length: 8 }, work))
  return all
}
/** The names whose file is not the same in both, or is in only one. */
const differ = (a, b) => [...new Set([...Object.keys(a), ...Object.keys(b)])].filter((f) => a[f] !== b[f]).sort()
// After a move GameLib runs GOG's setup again, which writes its uninstaller, its log and the shortcut with the new folder in them.
const SETUP = /^(goglog\.ini|unins\d+\.\w+|[^\\/]+\.lnk)$/i
const copies = () => execFileSync('tasklist', ['/FI', 'IMAGENAME eq robocopy.exe', '/NH', '/FO', 'CSV'], { encoding: 'utf8' }).split('\n').filter((l) => /robocopy/i.test(l)).length
const alive = (pid) => execFileSync('tasklist', ['/FI', `PID eq ${pid}`, '/NH'], { encoding: 'utf8' }).includes('gamelib-shell')
const installPath = () => page(async (id, runner) => (await window.api.getGameInfo(id, runner))?.install?.install_path, id, runner)
const openPage = async () => {
  await go(`#/gamepage/${runner}/${id}`)
  await until('the page', 15, async () => (await page((id) => location.hash.endsWith(id), id)) && /^play/i.test(await main()))
  await sleep(1000)
}
const startMove = (to) => page((appName, path, runner) => void window.api.moveInstall({ appName, path, runner }).catch((e) => localStorage.setItem('__moveError', String(e))), id, to, runner)

/** quit-box.ps1, asked one command at a time. */
const helper = async (pid) => {
  const ps = spawn('powershell.exe', ['-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', join(import.meta.dirname, 'quit-box.ps1'), '-GameLibPid', pid], { stdio: ['pipe', 'pipe', 'inherit'], windowsHide: true })
  const lines = createInterface({ input: ps.stdout })[Symbol.asyncIterator]()
  await lines.next()
  const ask = async (command) => {
    ps.stdin.write(`${command}\n`)
    const a = JSON.parse((await lines.next()).value)
    if (a.error) throw new Error(`${command}: ${a.error}`)
    return a
  }
  return { ask, end: () => ps.stdin.end() }
}

/** The texts of the notifications about a move that Windows itself took since `since`, from a copy of its list. */
const toasts = (since) => {
  const dir = mkdtempSync(join(tmpdir(), 'gamelib-d1-'))
  for (const end of ['', '-wal']) copyFileSync(`${process.env.LOCALAPPDATA}/Microsoft/Windows/Notifications/wpndatabase.db${end}`, join(dir, `n.db${end}`))
  const db = new DatabaseSync(join(dir, 'n.db'))
  // ArrivalTime counts 100 ns from 1601.
  const rows = db.prepare("select cast(ArrivalTime / 10000 - 11644473600000 as real) at, cast(Payload as text) text from Notification where Type = 'toast'").all()
  db.close()
  return rows.filter((r) => r.at >= since && /Moving/.test(r.text)).map((r) => [...r.text.matchAll(/<text[^>]*>([^<]+)</g)].map((m) => m[1]).join(': '))
}

const quitTwice = async () => {
  const pids = [...execFileSync('tasklist', ['/FI', 'IMAGENAME eq gamelib-shell.exe', '/NH', '/FO', 'CSV'], { encoding: 'utf8' }).matchAll(/"gamelib-shell\.exe","(\d+)"/g)].map((m) => m[1])
  if (pids.length !== 1 || copies()) throw new Error('not exactly one GameLib, or a robocopy runs already')
  await openPage()
  const from = resolve(await installPath())
  const to = join(resolve(folder), from.split(/[\\/]/).pop())
  if (existsSync(to) || from[0].toLowerCase() === to[0].toLowerCase()) throw new Error('the target exists, or is on the same drive')
  const before = size(from)
  const contents = await sums(from)
  log({ game: id, from, to, ...before })
  mkdirSync(folder, { recursive: true })
  const ui = await helper(pids[0])
  // Keeps every failure text the page shows, however short, for the next start to read.
  await page(() => {
    localStorage.removeItem('__moveError')
    localStorage.setItem('__flash', '[]')
    new MutationObserver((all) => {
      for (const m of all) for (const n of m.addedNodes) {
        const text = n.textContent ?? ''
        if (/fail|error|couldn.t/i.test(text)) localStorage.setItem('__flash', JSON.stringify([...JSON.parse(localStorage.getItem('__flash')), text.slice(0, 200)]))
      }
    }).observe(document.body, { childList: true, subtree: true })
  })
  markLog()
  await startMove(folder)
  const t = Date.now()
  const at = () => Date.now() - t
  while (!(copies() && size(to).bytes > 0)) {
    if (at() > 20000) throw new Error(`the copy did not start: ${logLines(/mov/i).join(' ')}`)
  }
  const started = at()
  await ui.ask('tray')
  const box1 = await ui.ask('box')
  await ui.ask('press no')
  const no = { at: at(), ...size(to) }
  // A large file has its full size from its first byte, so the folder grows only when the next file begins.
  let on
  do {
    await sleep(50)
    on = { at: at(), ...size(to) }
  } while (on.files === no.files && on.at < no.at + 2500)
  on.robocopy = copies()
  await ui.ask('close')
  const box2 = await ui.ask('box')
  const yes = at()
  const stillCopying = copies()
  await ui.ask('press yes')
  let shown = ''
  while (alive(pids[0]) && at() < yes + 15000) shown += await notices().catch(() => '')
  const gone = at()
  ui.end()
  await sleep(1000)
  const moving = (b) => /A game is being moved/.test(b.text) && /Quit anyway\?/.test(b.text)
  check('D1 the box names the move, from the tray and from the X', moving(box1) && moving(box2), { tray: box1.text, x: box2.text })
  check('D1 No: the move goes on', on.robocopy && on.files > no.files, { started, no, on })
  const lines = logLines(/quit \(|exit finished|move was stopped|still running at exit|Error while moving|Finished moving/i).map((l) => l.slice(11))
  const ms = Number(lines.join('\n').match(/exit finished in (\d+) ms/)?.[1] ?? NaN)
  check('D1 Yes: GameLib closes in time and the copy with it', stillCopying && !alive(pids[0]) && !copies() && ms < 5000, { yes, gone, exitMs: ms, lines })
  // The start of the move must be in the list, or the list was not read.
  const told = toasts(t - 2000)
  check('D1 Yes: no "move failed" shown, logged or notified', !/fail|error|couldn.t/i.test(shown) && !lines.some((l) => /Error while moving|Finished moving/i.test(l)) && told.length && !told.some((x) => /error/i.test(x)), { shown, told })
  const changed = differ(contents, await sums(from))
  check('D1 the game is whole in its old folder', !changed.length, { changed, leftInTheNewFolder: size(to) })
}

const wholeMove = async (press) => {
  await openPage()
  const from = resolve(await installPath())
  const before = size(from)
  const contents = await sums(from)
  const kept = await page(() => [localStorage.getItem('__flash'), localStorage.getItem('__moveError')])
  let to = folder && join(resolve(folder), from.split(/[\\/]/).pop())
  markLog()
  if (press) {
    check('D1 no failure text flashed before the exit', kept[0] === '[]' && !kept[1], kept)
    await page(() => [localStorage.removeItem('__flash'), localStorage.removeItem('__moveError')] && null)
    await page(() => [...document.querySelectorAll('[role=tab]')].find((x) => /^install/i.test(x.innerText.trim())).click())
    const left = await page((id, runner) => window.api.getInterruptedMoves(id, runner), id, runner)
    log({ interrupted: left })
    await until('Finish move', 15, () =>
      page(() => {
        const b = [...document.querySelectorAll('button')].find((b) => /^finish move/i.test(b.innerText.trim()) && !b.disabled && b.ariaDisabled !== 'true')
        b?.click()
        return !!b
      })
    )
  } else await startMove(folder)
  const { ms } = await until('the move', 170, () => logLines(/Finished moving|Error while moving/).length)
  await until('the button', 15, async () => /^play/i.test(await main()))
  const now = resolve(await installPath())
  to ??= now
  const after = size(now)
  const changed = differ(contents, await sums(now))
  check(press ? 'D1 the same move finishes after a new start' : 'the whole move worked', now === to && now !== from && !existsSync(from) && changed.every((f) => SETUP.test(f)), {
    ms, from, now, before, after, changed, oldFolderGone: !existsSync(from), button: await main(), notices: await notices(), log: logLines(/mov/i).map((l) => l.slice(11, 200)).slice(-6),
  })
}

try {
  if (!runner || !/^\w+$/.test(id ?? '') || (part !== 'finish' && !folder)) throw new Error('see the usage at the top')
  if (part === 'quit') await quitTwice()
  else if (part === 'finish') await wholeMove(true)
  else if (part === 'move') await wholeMove(false)
  else throw new Error('unknown part')
} catch (e) {
  check('the run finished', false, String(e.stack ?? e))
}
finish()
