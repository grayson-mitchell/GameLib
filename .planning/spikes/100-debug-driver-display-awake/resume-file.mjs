// LIVE-CHECKS C10 (Epic) and C11 (GOG) on Windows: a download is stopped in the middle of a big file, by Pause and by quitting GameLib,
// and must go on inside that file. Needs the patched legendary and gogdl.
// Usage: node resume-file.mjs uninstall <runner> <appId>         REALLY DELETES the game
//        node resume-file.mjs pause <runner> <appId> [MB]        starts the install, pauses in a file that has over MB (300), resumes
//        node resume-file.mjs quit <runner> <appId> [MB]         quits GameLib in such a file, by closing its window. Start it again, then
//        node resume-file.mjs again <runner> <appId>             goes on. A person answers Windows' question for the setup, if one comes
import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { go, logFolder, page, sleep, until } from './drive.mjs'
import { check, finish, log, logLines, main, markLog, notices } from './games.mjs'

const [part, runner, id, mb = '300'] = process.argv.slice(2)
if (!/^(legendary|gog)$/.test(runner) || !/^\w+$/.test(id ?? '')) throw new Error('see the usage at the top')
const PROGRAM = { legendary: 'legendary.exe', gog: 'gogdl.exe' }[runner]
const STATE = join(tmpdir(), `resume-file-${id}.json`) // what one part leaves for the next
const INSTALL_LOG = join(logFolder, 'games', `${id}_${runner}`, 'install.log')
const sizes = (dir) => Object.fromEntries((existsSync(dir) ? readdirSync(dir, { recursive: true, withFileTypes: true }) : []).filter((e) => e.isFile()).map((e) => join(e.parentPath, e.name)).map((f) => [f.slice(dir.length + 1), statSync(f, { throwIfNoEntry: false })?.size ?? 0]))
const sum = (s) => Object.values(s).reduce((a, b) => a + b, 0)
const info = () => page(async (id, runner) => { const g = await window.api.getGameInfo(id, runner); return { title: g.title, installed: !!g.is_installed, folder: g.install?.install_path } }, id, runner)
const queue = () => page(async () => { const q = await window.api.getDMQueueInformation(); return { state: q.state, list: q.elements.map((e) => ({ id: e.params.appName, status: e.status, userPaused: e.userPaused })), ended: q.finished.map((e) => ({ id: e.params.appName, status: e.status })) } })
const alive = (name) => execFileSync('tasklist', ['/FI', `IMAGENAME eq ${name}`, '/NH', '/FO', 'CSV'], { encoding: 'utf8' }).match(new RegExp(`"${name}","(\\d+)"`, 'i'))?.[1]
const hero = () => page(() => document.querySelector('.downloadHero')?.innerText.replace(/\s*\n\s*/g, ' | ').slice(0, 260) ?? '')
const press = (title) => page((title) => { const b = [...document.querySelectorAll('.downloadHero button, .downloadManagerListItem button')].find((b) => b.title === title); if (!b) throw `no ${title}`; b.click() }, title)
const openPage = async () => {
  await go(`#/gamepage/${runner}/${id}`)
  await until('the page', 20, async () => (await page((id) => location.hash.endsWith(id), id)) && (await main()))
  await sleep(1500)
}
const said = () => (existsSync(INSTALL_LOG) ? readFileSync(INSTALL_LOG, 'utf8').split(/\r?\n/) : []).filter((l) => /Going on inside|Attempting to continue|Download size|Reusable size|missing files|Installing|Progress: /i.test(l))
/** The start of this run, as install.log tells it, and its first and latest progress. */
const run = () => { const all = said(); const at = all.findLastIndex((l) => /\bInstalling\b/.test(l)); const mine = all.slice(Math.max(at, 0)); const bars = mine.filter((l) => /Progress: /.test(l)); return { told: mine.filter((l) => !/Progress: |\bInstalling\b/.test(l)).map((l) => l.slice(0, 200)), first: bars[0]?.slice(0, 120), last: bars.at(-1)?.slice(0, 120) } }
const load = () => JSON.parse(readFileSync(STATE, 'utf8'))
const save = (o) => writeFileSync(STATE, JSON.stringify({ ...(existsSync(STATE) ? load() : {}), ...o }))
/** Waits until a file over `mb` MB is being written, and not near its end where its full size is known. */
const inBigFile = async (folder, not = []) => {
  const full = existsSync(STATE) ? (load().full ?? {}) : {}
  let before = sizes(folder)
  for (const end = Date.now() + 1500e3; Date.now() < end; ) {
    await sleep(400)
    const now = sizes(folder)
    const name = Object.keys(now).find((f) => now[f] > Number(mb) * 1e6 && now[f] > (before[f] ?? 0) && before[f] && !not.includes(f) && (!full[f] || now[f] < 0.75 * full[f]))
    if (name) return { name, size: now[name], full: full[name] }
    before = now
  }
  throw new Error('no big file was being written')
}
const settled = async (folder) => { await until(`${PROGRAM} gone`, 30, () => !alive(PROGRAM)); await sleep(1500); return sizes(folder) }
/** After a start: what the log says, and that the file is not begun again. */
const goesOn = async (folder, file, had, name) => {
  let least = Infinity
  await until('the download to go on', 120, () => { const s = sizes(folder)[file]; if (s !== undefined) least = Math.min(least, s); const r = run(); return alive(PROGRAM) && (r.told.some((l) => /Going on inside/.test(l)) || r.first) && (s ?? 0) > had[file] })
  const r = run()
  check(name, r.told.some((l) => /Going on inside [1-9]/.test(l)) && least > had[file] * 0.8, { file, had: had[file], leastSizeSeen: least, hadInAll: sum(had), ...r, hero: await hero() })
}
const finished = async () => {
  const end = await until('the end of the install', 1500, async () => { const q = await queue(); return !q.list.some((e) => e.id === id) && (await info()).installed })
  await openPage()
  const g = await info()
  const now = sizes(g.folder)
  const full = load().full
  check('installed', /^play/i.test(await main()), { ms: end.ms, files: Object.keys(now).length, bytes: sum(now), ...(full && { sameSizesAsBefore: Object.keys(full).every((f) => now[f] === full[f]) }), left: Object.keys(now).filter((f) => /resume|partial|\.tmp$/i.test(f)), notices: await notices(), ended: (await queue()).ended.filter((e) => e.id === id).map((e) => e.status) })
}

const parts = {
  uninstall: async () => {
    await openPage()
    const g = await info()
    const full = sizes(g.folder)
    save({ full })
    log({ uninstall: g.title, files: Object.keys(full).length, bytes: sum(full), biggest: Object.entries(full).sort((a, b) => b[1] - a[1]).slice(0, 6) })
    await page(() => [...document.querySelectorAll('[role=tab]')].find((x) => /^install/i.test(x.innerText.trim())).click())
    await sleep(800)
    await page(() => [...document.querySelectorAll('.dangerButton')].find((x) => x.offsetParent && /^uninstall/i.test(x.innerText.trim())).click())
    const { got: box } = await until('the box', 10, () => page((title) => {
      const d = [...document.querySelectorAll('[role=dialog], dialog')].find((x) => /uninstall/i.test(x.innerText))
      const yes = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^(yes|uninstall)/i.test(b.innerText.trim()))
      return yes && !yes.disabled && d.innerText.includes(title) && (yes.click(), d.innerText.replace(/\s*\n\s*/g, ' | '))
    }, g.title))
    await until('the uninstall', 180, async () => !(await info()).installed)
    await sleep(2000)
    check('uninstalled', !Object.keys(sizes(g.folder)).length, { box, left: Object.keys(sizes(g.folder)).slice(0, 5), notices: await notices() })
  },
  pause: async () => {
    markLog()
    await openPage()
    const { title } = await info()
    await page(() => document.querySelector('button.mainBtn').click())
    const { got: base } = await until('the install dialog', 60, () => page(() => {
      const d = [...document.querySelectorAll('[role=dialog], dialog')].find((e) => e.offsetParent || e.open)
      const b = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^install$/i.test(b.innerText.trim()))
      return b && !b.disabled && /free of [\d.]+ [GT]iB/.test(d.innerText) ? document.querySelector('#setinstallpath').value : null
    }))
    const known = readdirSync(base)
    log({ dialog: await page(() => { const d = [...document.querySelectorAll('[role=dialog], dialog')].find((e) => e.offsetParent || e.open); const t = d.innerText.replace(/\s*\n\s*/g, ' | ').slice(0, 400); [...d.querySelectorAll('button')].find((b) => /^install$/i.test(b.innerText.trim())).click(); return t }) })
    const { got: name } = await until('the folder', 120, () => readdirSync(base).find((f) => !known.includes(f)))
    const folder = join(base, name)
    save({ folder })
    await go('#/download-manager')
    const file = await inBigFile(folder)
    const shown = await hero()
    await press('Pause download')
    await until('it paused', 30, async () => (await queue()).list.find((e) => e.id === id)?.userPaused)
    const had = await settled(folder)
    log({ paused: title, file, sizeNow: had[file.name], inAll: sum(had), hero: shown, lists: Object.keys(had).filter((f) => /resume/i.test(f)), ...run() })
    save({ paused: file.name })
    await press('Resume download')
    await goesOn(folder, file.name, had, 'it goes on inside the file after Pause and Resume')
  },
  quit: async () => {
    const { folder, paused } = load()
    markLog()
    const file = await inBigFile(folder, process.argv[5] ? [] : [paused]) // with MB given, the same file will do
    const shown = await hero()
    const pid = alive('gamelib-shell.exe')
    execFileSync('taskkill', ['/PID', pid])
    // GameLib asks first, as a download runs.
    let question = null
    await until('GameLib gone', 60, async () => {
      if (!alive('gamelib-shell.exe')) return true
      // The text first: once Yes is pressed, the page may be gone before it answers.
      question ??= await page(() => { const d = [...document.querySelectorAll('[role=dialog], dialog')].find((e) => e.offsetParent || e.open); return [...(d?.querySelectorAll('button') ?? [])].some((b) => /^(yes|quit|exit)/i.test(b.innerText.trim())) ? d.innerText.replace(/\s*\n\s*/g, ' | ') : null }).catch(() => null)
      if (question) await page(() => void setTimeout(() => [...document.querySelectorAll('[role=dialog] button, dialog button')].find((b) => /^(yes|quit|exit)/i.test(b.innerText.trim()))?.click(), 50)).catch(() => {})
    })
    const had = await settled(folder)
    save({ quit: file.name, had })
    check('GameLib ended, and the download with it', !alive(PROGRAM), { file, sizeNow: had[file.name], inAll: sum(had), hero: shown, question })
  },
  again: async () => {
    const { folder, quit, had } = load()
    await go('#/download-manager')
    await sleep(3000)
    const q = await queue()
    log({ afterStart: q, hero: await hero() })
    if (!alive(PROGRAM)) await press('Resume download')
    await goesOn(folder, quit, had, 'it goes on inside the file after quitting GameLib')
    await finished()
  },
}
try {
  await parts[part]()
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), ...run(), queue: await queue().catch(() => null), hero: await hero().catch(() => null), notices: await notices().catch(() => null), log: logLines(/ERROR|WARN/).slice(-6).map((l) => l.slice(0, 220)) })
}
finish()
