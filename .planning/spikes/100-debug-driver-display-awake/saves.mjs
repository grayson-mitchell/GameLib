// LIVE-CHECKS I1 on Windows: "Sync now" of an Epic game with the choice that only downloads, and no log shows the saves folder after --save-path.
// It uploads nothing. Anything already in the local saves folder stops the run, so that no save is overwritten.
// Usage: node saves.mjs install <appId>    in the default folder; Epic games ask for no permission, but may run a setup that does
//        node saves.mjs sync <appId> <local saves folder>
//        node queue.mjs uninstall is for GOG: node saves.mjs uninstall <appId>    keeps the saves
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { go, logFolder, page, sleep, until } from './drive.mjs'
import { check, finish, logLines, main, markLog, notices } from './games.mjs'

const [part, id, folder] = process.argv.slice(2)
const runner = 'legendary'
const info = () => page(async (id, runner) => { const g = await window.api.getGameInfo(id, runner); return { title: g?.title, installed: !!g?.is_installed, folder: g?.install?.install_path, cloud: !!g?.cloud_save_enabled } }, id, runner)
const mine = () => page(async (id) => (await window.api.getDMQueueInformation()).elements.some((e) => e.params.appName === id), id)
const openPage = async (want) => {
  await go(`#/gamepage/${runner}/${id}`)
  await until('the page', 20, async () => (await page((id) => location.hash.endsWith(id), id)) && want.test(await main()))
  await sleep(1500)
}
const click = (selector, want) => page((selector, want) => { const b = [...document.querySelectorAll(selector)].find((b) => b.offsetParent && new RegExp(want, 'i').test(b.innerText.trim())); return b && !b.disabled ? (b.click(), true) : null }, selector, want)
const files = (dir) => (existsSync(dir) ? readdirSync(dir, { recursive: true, withFileTypes: true }).filter((f) => f.isFile()).length : 0)
const read = (f) => (existsSync(join(logFolder, f)) ? readFileSync(join(logFolder, f), 'utf8') : '')

const install = async () => {
  if ((await info()).installed) throw new Error('installed already')
  const base = (await page(() => window.api.requestAppSettings())).defaultInstallPath
  await openPage(/^install/i)
  await page(() => document.querySelector('button.mainBtn').click())
  // The window offers the folder of the last download, which may be on a drive that is gone.
  // The first folder's check must be over: when it answers late, it replaces the answer for the folder set here.
  await until('the first folder check', 60, () => page(() => /free of [\d.]+|might not be writable/.test([...document.querySelectorAll('[role=dialog], dialog')].map((d) => d.innerText).join(' '))))
  await sleep(1500)
  await until('the folder box', 60, () => page((path) => {
    const input = document.querySelector('#setinstallpath')
    if (!input || !/Install Size: *\s*[\d.]+/.test(document.querySelector('[role=dialog]')?.innerText ?? '')) return null
    input.focus()
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, path)
    input.dispatchEvent(new Event('input', { bubbles: true }))
    return true
  }, base))
  await sleep(300)
  await page(() => document.querySelector('#setinstallpath').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })))
  await sleep(1500)
  await until('the install dialog', 30, () => page(() => { const d = [...document.querySelectorAll('[role=dialog], dialog')].find((e) => e.offsetParent || e.open); const b = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^install$/i.test(b.innerText.trim())); return b && !b.disabled && /free of [\d.]+ [GT]iB/.test(d.innerText) && !/Not saved/i.test(d.innerText) ? (b.click(), true) : null }))
  await until('the download', 30, mine)
  await until('the end of the install', 560, async () => !(await mine()))
  await until('the game as installed', 60, async () => (await info()).installed)
  check('installed', true, await info())
}

const sync = async () => {
  const before = await info()
  if (!before.installed || !before.cloud || !folder) throw new Error('see the usage at the top')
  if (files(folder)) throw new Error('there are local saves; this script leaves them alone')
  await openPage(/^play/i)
  await click('[role=tab]', '^install')
  const row = () => page(() => [...document.querySelectorAll('.fact')].find((r) => /^cloud saves/i.test(r.innerText))?.innerText.replace(/\s*\n\s*/g, ' | ') ?? null)
  await until('the Cloud saves row', 30, async () => /Sync now/i.test((await row()) ?? ''))
  await sleep(3000)
  const old = read('runners/legendary.log').length
  markLog()
  const t = Date.now()
  await until('Sync now', 20, () => click('.fact button', '^sync now'))
  const offered = (await until('the menu', 10, () => page(() => { const m = [...document.querySelectorAll('#cloudSavesSyncMenu [role=menuitem]')].map((x) => x.innerText.trim()); return m.length ? m : null }))).got
  // The first choice downloads only (--skip-upload); the line in the log is checked for that below.
  await page(() => document.querySelector('#cloudSavesSyncMenu [role=menuitem]').click())
  await until('the command', 60, () => logLines(/sync-saves/).length)
  await until('the end of the sync', 120, async () => /Sync now/i.test((await row()) ?? ''))
  await sleep(3000)
  const now = read('runners/legendary.log')
  const runnerLog = now.length >= old ? now.slice(old) : now
  const own = logLines(/--save-path/)
  const theirs = runnerLog.split('\n').filter((l) => l.includes('--save-path'))
  const hidden = (l) => /--save-path[=\s"',]+<redacted>/.test(l)
  const user = process.env.USERNAME
  const said = [...own, ...theirs].map((l) => l.slice(0, 420))
  check('I1 --save-path <redacted> in both logs', own.length && theirs.length && [...own, ...theirs].every((l) => hidden(l) && l.includes('--skip-upload')), { offered, said })
  check('I1 the sync went well', !/failed/i.test((await row()) ?? ''), { ms: Date.now() - t, row: await row(), filesNow: files(folder), lines: runnerLog.split('\n').filter(Boolean).slice(-8).map((l) => l.replaceAll(user, '<user>').slice(0, 160)), notices: await notices() })
  // Epic's own template of the folder ({AppData}/../LocalLow/...) is logged and holds nothing of the person.
  const home = new RegExp(`Users[\\\\/]+${user}`, 'i')
  check('I1 the home folder is in neither log', !logLines(home).length && !home.test(runnerLog), { gamelib: logLines(home).map((l) => l.replaceAll(user, '<user>').slice(0, 160)) })
}

const uninstall = async () => {
  const { folder: at, title } = await info()
  await openPage(/^play/i)
  await click('[role=tab]', '^install')
  await until('Uninstall', 20, () => click('.dangerButton', '^uninstall'))
  await until('the box with the name', 10, () => page((title) => { const d = [...document.querySelectorAll('[role=dialog], dialog')].find((x) => x.innerText.toLowerCase().includes(title.toLowerCase())); const b = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^(yes|uninstall)/i.test(b.innerText.trim())); return b && !b.disabled && (b.click(), true) }, title))
  await until('the uninstall', 90, async () => !(await info()).installed)
  await sleep(2000)
  check('uninstalled', !existsSync(at), { left: existsSync(at) ? readdirSync(at) : [] })
}
try {
  if (!['install', 'sync', 'uninstall'].includes(part) || !id) throw new Error('see the usage at the top')
  await { install, sync, uninstall }[part]()
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), info: await info().catch(() => null), notices: await notices().catch(() => null) })
}
finish()
