// LIVE-CHECKS G1 and G2 on Windows: the permission question of a GOG game's setup is declined, its box is left open, and then tried again.
// A person answers Windows' questions and says whether the notification could be read. Neither game may be installed.
// Usage: node declined.mjs start <gogId> <epicId>    installs the GOG game with the Epic one behind it; ends when "Setup didn't finish" is open
//        node declined.mjs again <gogId> <epicId>    presses Try again, watches the setup end and the Epic game start, then cancels that download
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { go, logFolder, page, sleep, until } from './drive.mjs'
import { check, finish, main, notices } from './games.mjs'
import { helper } from './quit-box.mjs'
import { toasts } from './toasts.mjs'

const [part, gogId, epicId] = process.argv.slice(2)
const info = (id, runner) => page(async (id, runner) => { const g = await window.api.getGameInfo(id, runner); return { id, runner, title: g.title, installed: !!g.is_installed, folder: g.install?.install_path } }, id, runner)
const queue = () => page(async () => {
  const q = await window.api.getDMQueueInformation()
  const pick = (e) => ({ id: e.params.appName, status: e.status, userPaused: e.userPaused, path: e.params.path })
  return { state: q.state, list: q.elements.map(pick), ended: q.finished.map(pick) }
})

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
const list = async () => (await queue()).list.map((e) => (e.id === gogId ? 'GOG game' : e.id === epicId ? 'Epic game' : e.id) + ' ' + e.status)
/** The lines of this try in gamelib.log, since the last time the GOG game was queued, without names of folders. */
const lines = (re) => { const all = readFileSync(`${logFolder}/gamelib.log`, 'utf8').split(/\r?\n/); const from = all.findLastIndex((l) => l.includes(`Stall watchdog paused for ${gogId}`)); return all.slice(Math.max(0, from)).filter((l) => re.test(l)).map((l) => l.replace(/^(\S+) .*?\]: +/, '$1 ').slice(0, 170)) }
const LOG = /watchdog|stalled|Running \d+ elevated|declin|not finish|Finished Installation|Installing|notify/i
const pid = () => execFileSync('powershell.exe', ['-NoProfile', '-Command', "(Get-Process gamelib-shell | Where-Object Path -like '*\\target\\debug\\*').Id"], { encoding: 'utf8' }).trim()
let box
try {
  const gog = await info(gogId, 'gog')
  const epic = await info(epicId, 'legendary')
  box = await helper(pid())
  if (part === 'start') {
    if (gog.installed || epic.installed || (await queue()).list.length) throw new Error('one of them is installed, or the queue is not empty')
    base = (await page(() => window.api.requestAppSettings())).defaultInstallPath
    await install(gog)
    await install(epic)
    const t = Date.now()
    const open = (await until('the box', 900, async () => { if (!(await queue()).list.some((e) => e.id === gogId)) { await sleep(5000); await page((id) => void window.api.cancelDownload(true, id, 'legendary'), epicId); throw new Error('the setup was not declined') } return box.ask('box').catch(() => null) })).got
    await sleep(3000)
    check('G1 a declined setup is told in a box with Try again', /Try again/i.test(String(open.buttons)), { ms: Date.now() - t, text: open.text, buttons: open.buttons, log: lines(LOG) })
    check('G2 the game behind it waits', (await list())[1]?.startsWith('Epic game') && !(await info(epicId, 'legendary')).installed, { queue: await list() })
  } else if (part === 'again') {
    const before = await list()
    const had = lines(LOG)
    const open = await box.ask('box')
    const t = Date.now()
    await box.ask('press Try again')
    await until('the end of the setup', 300, async () => !(await queue()).list.some((e) => e.id === gogId))
    const ms = Date.now() - t
    await until('the Epic game at the head', 20, async () => (await queue()).list[0]?.id === epicId)
    await sleep(3000)
    const after = lines(LOG).slice(had.length)
    await page((id) => void window.api.cancelDownload(true, id, 'legendary'), epicId)
    await until('an empty queue', 60, async () => !(await queue()).list.length)
    const waited = Number(after.join().match(/re-armed for \d+ after (\d+)s/)?.[1])
    const told = toasts(t - 1000, /./s)
    check('G2 the watchdog was paused all the time, and the game behind waited', waited > 480 && /^GOG game/.test(before[0]) && /^Epic game/.test(before[1]) && ![...had, ...after].some((l) => /tripped|stalled/.test(l)), { waited, before, had, after })
    check('G2 installed, and told once', (await info(gogId, 'gog')).installed && told.filter((x) => x.includes(gog.title) && /Installation Finished/i.test(x)).length === 1 && !told.some((x) => /fail/i.test(x)), { ms, told, box: open.text })
    check('G1 no second notification and no wait before the question', !told.some((x) => /Windows will ask/i.test(x)), { pressedAt: new Date(t).toTimeString().slice(0, 8), asked: after.filter((l) => /elevated/.test(l)), told })
    check('the Epic download is cancelled', !(await info(epicId, 'legendary')).installed)
  } else throw new Error('see the usage at the top')
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), queue: await list().catch(() => null), notices: await notices().catch(() => null), log: lines(LOG).slice(-6) })
}
box?.end()
finish()
