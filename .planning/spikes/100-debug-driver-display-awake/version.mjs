// LIVE-CHECKS G7 on Windows: a GOG game is pinned to an older version with Change version…, stays so, and is unpinned again.
// Windows asks for permission for GOG's setup after each install and change.
// Usage: node version.mjs pin <appId> <older version, as 1.0.5>    installs the newest version first, in the default folder
//        then close GameLib and start it again
//        node version.mjs kept <appId> <older version>             still pinned after a refresh, and what Modify… offers
//        node version.mjs unpin <appId>                            back to the newest
//        node queue.mjs uninstall <appId>                          takes it away again
import { existsSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { go, page, sleep, until } from './drive.mjs'
import { check, finish, log, logLines, main, markLog, notices } from './games.mjs'

const [part, id, older] = process.argv.slice(2)
const info = () => page(async (id) => { const g = await window.api.getGameInfo(id, 'gog'); return { title: g.title, installed: !!g.is_installed, folder: g.install?.install_path, version: g.install?.version, build: g.install?.buildId, pinned: !!g.install?.pinnedVersion, language: g.install?.language } }, id)
const queue = () => page(async (id) => { const q = await window.api.getDMQueueInformation(); return { mine: q.elements.filter((e) => e.params.appName === id).map((e) => ({ type: e.type, build: e.params.build })), ended: q.finished.filter((e) => e.params.appName === id).map((e) => [e.type, e.status]) } }, id)
/** The build that GOG's own file in the game's folder names. */
const onDisk = (folder) => { const f = join(folder, `goggame-${id}.info`); return existsSync(f) ? JSON.parse(readFileSync(f, 'utf8')).buildId : null }
const openPage = async (want) => {
  await go('#/')
  await sleep(500)
  await go(`#/gamepage/gog/${id}`)
  await until('the page', 20, async () => (await page((id) => location.hash.endsWith(id), id)) && want.test(await main()))
  await sleep(1500)
}
const tab = async () => { await openPage(/^play/i); await page(() => [...document.querySelectorAll('[role=tab]')].find((x) => /^install/i.test(x.innerText.trim())).click()); await until('the version', 20, () => row('Version')) ; await sleep(1500) }
const row = (label) => page((label) => { const r = [...document.querySelectorAll('.fact')].find((r) => r.querySelector('.fact__label')?.innerText.trim().toLowerCase() === label.toLowerCase()); return r ? { text: r.querySelector('.fact__value').innerText.trim(), buttons: [...r.querySelectorAll('button')].map((b) => ({ text: b.innerText.trim(), off: b.disabled || b.ariaDisabled === 'true' })) } : null }, label)
const press = (label, button) => page((label, button) => { const r = [...document.querySelectorAll('.fact')].find((r) => r.querySelector('.fact__label')?.innerText.trim().toLowerCase() === label.toLowerCase()); const b = [...(r?.querySelectorAll('button') ?? [])].find((b) => b.innerText.trim().startsWith(button)); if (!b || b.disabled) throw `no ${button}`; b.click() }, label, button)
const dialog = () => page(() => { const d = [...document.querySelectorAll('[role=dialog], dialog')].find((e) => e.offsetParent || e.open); return d ? { text: d.innerText.replace(/\s*\n\s*/g, ' | '), tabs: [...d.querySelectorAll('[role=tab]')].map((x) => x.innerText.trim()), keep: d.querySelector('#buildsSelectorToggle')?.checked ?? null, buttons: [...d.querySelectorAll('button')].map((b) => b.innerText.trim()).filter(Boolean) } : null })
const inDialog = (want) => page((want) => { const d = [...document.querySelectorAll('[role=dialog], dialog')].find((e) => e.offsetParent || e.open); const b = [...d.querySelectorAll('button')].find((b) => new RegExp(want, 'i').test(b.innerText.trim())); if (!b) throw `no ${want}`; b.click() }, want)
const ended = async (what) => { await until(`${what} in the queue`, 40, async () => (await queue()).mine.length); const sent = (await queue()).mine[0]; await until(`the end of the ${what}`, 560, async () => !(await queue()).mine.length); await sleep(4000); return sent }
const errors = () => logLines(/WARN|ERROR/).filter((l) => !/Connectiv/.test(l)).slice(-5).map((l) => l.slice(0, 200))

const pin = async () => {
  if ((await info()).installed) log({ note: 'installed already' })
  else {
    await openPage(/^install/i)
    await page(() => document.querySelector('button.mainBtn').click())
    const base = (await page(() => window.api.requestAppSettings())).defaultInstallPath.replaceAll('/', '\\')
    await until('the install dialog', 60, () => page((base) => { const d = [...document.querySelectorAll('[role=dialog], dialog')].find((e) => e.offsetParent || e.open); const b = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^install$/i.test(b.innerText.trim())); return b && !b.disabled && /free of [\d.]+ [GT]iB/.test(d.innerText) && document.querySelector('#setinstallpath').value.replaceAll('/', '\\') === base ? (b.click(), true) : null }, base))
    await ended('install')
  }
  const newest = await info()
  log({ installed: newest, onDisk: onDisk(newest.folder) })
  await tab()
  log({ version: await row('Version') })
  await press('Version', 'Change version')
  await until('the switch', 40, async () => (await dialog())?.keep === false)
  await page(() => document.querySelector('#buildsSelectorToggle').click())
  await sleep(1000)
  // A MUI list opens on mouse down.
  await page(() => { const s = document.querySelector('.ModifyInstall__version [role=combobox]'); s.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, button: 0 })) })
  const offered = (await until('the list of versions', 10, () => page(() => { const o = [...document.querySelectorAll('[role=option]')].map((x) => x.innerText.trim()); return o.length ? o : null }))).got
  await page((older) => [...document.querySelectorAll('[role=option]')].find((x) => x.innerText.includes(`Version ${older} `)).click(), older)
  await sleep(1000)
  const chosen = await dialog()
  markLog()
  await inDialog('^apply$')
  const sent = await ended('change')
  const now = await info()
  await tab()
  const shown = await row('Version')
  check('G7 the older version is installed and pinned', now.version === older && now.pinned && now.build !== newest.build && onDisk(now.folder) === now.build && sent.type === 'update' && sent.build === now.build, { offered, chosen: chosen.text, sent, now, onDisk: onDisk(now.folder), ended: (await queue()).ended, errors: errors() })
  check('G7 the row says so, and Update is greyed', /pinned to an older version/.test(shown.text) && shown.buttons.find((b) => b.text === 'Update')?.off, shown)
}

const kept = async () => {
  const before = await info()
  // Both ask the stores and can outlast the 10 s of one call to the page, so their answer is fetched afterwards.
  await page(() => { window.g7 = null; window.api.refreshLibrary('gog').then(() => window.api.checkGameUpdates()).then((offers) => { window.g7 = { offers } }, (e) => { window.g7 = { error: String(e) } }); return true })
  const answer = (await until('the refresh and the update check', 90, () => page(() => window.g7))).got
  if (answer.error) throw new Error(answer.error)
  const offers = answer.offers
  await sleep(2000)
  await tab()
  const shown = await row('Version')
  const flat = JSON.stringify(offers)
  check('G7 still pinned after a restart and a refresh, with no update on offer', before.pinned && before.version === older && (await info()).pinned && /pinned to an older version/.test(shown.text) && shown.buttons.find((b) => b.text === 'Update')?.off && !flat.includes(id), { before, offers, shown })
  await press('Size', 'Modify')
  await until('the dialog', 40, async () => (await dialog())?.tabs.length)
  const modify = await dialog()
  markLog()
  await inDialog('^(apply|confirm|save|ok)').catch((e) => log({ modify, e: String(e) }))
  await sleep(6000)
  const now = await info()
  check('G7 Modify… shows only language and DLC, and keeps the version', String(modify.tabs).toLowerCase() === 'language,dlc' && modify.keep === null && now.version === older && now.pinned && !(await queue()).mine.length, { modify, now })
}

const unpin = async () => {
  const before = await info()
  await tab()
  await press('Version', 'Change version')
  await until('the switch', 40, async () => (await dialog())?.keep === true)
  await page(() => document.querySelector('#buildsSelectorToggle').click())
  await sleep(1000)
  const chosen = await dialog()
  markLog()
  await inDialog('^apply$')
  const sent = await ended('update')
  const now = await info()
  await tab()
  const shown = await row('Version')
  check('G7 unpinning updates it to the newest', before.pinned && !now.pinned && now.version !== before.version && onDisk(now.folder) === now.build && /up to date/.test(shown.text), { before, chosen: chosen.text, sent, now, onDisk: onDisk(now.folder), shown, ended: (await queue()).ended, errors: errors() })
}

markLog()
try {
  if (!['pin', 'kept', 'unpin'].includes(part) || !/^\d+$/.test(id ?? '') || (part !== 'unpin' && !older)) throw new Error('see the usage at the top')
  await { pin, kept, unpin }[part]()
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), info: await info().catch(() => null), dialog: await dialog().catch(() => null), notices: await notices().catch(() => null), errors: errors() })
}
finish()
