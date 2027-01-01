// LIVE-CHECKS H3 on Windows: Verify of an Epic game while another Epic game downloads is refused with a message that says why.
// The download is cancelled again, and its files are deleted. Then the same Verify works.
// Usage: node verify-busy.mjs <appId to download, not installed> <appId to verify, installed>
import { existsSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { go, page, sleep, until } from './drive.mjs'
import { check, finish, logLines, main, markLog, notices } from './games.mjs'
import { toasts } from './toasts.mjs'

const [big, small] = process.argv.slice(2)
const runner = 'legendary'
const info = (id) => page(async (id, runner) => { const g = await window.api.getGameInfo(id, runner); return { title: g?.title, installed: !!g?.is_installed } }, id, runner)
const queue = () => page(async () => { const q = await window.api.getDMQueueInformation(); return { state: q.state, list: q.elements.map((e) => e.params.appName) } })
const openPage = async (id, want) => {
  await go(`#/gamepage/${runner}/${id}`)
  await until('the page', 20, async () => (await page((id) => location.hash.endsWith(id), id)) && want.test(await main()))
  await sleep(1000)
}
const click = (selector, want) => page((selector, want) => { const b = [...document.querySelectorAll(selector)].find((b) => new RegExp(want, 'i').test(b.innerText.trim() || b.title)); return b && !b.disabled ? (b.click(), true) : null }, selector, want)
const verify = async () => {
  await openPage(small, /^play/i)
  await click('[role=tab]', '^install')
  const shown = new Set()
  const old = await notices()
  markLog()
  const t = Date.now()
  await until('Verify', 10, () => click('button, a', '^verify$'))
  await until('an outcome', 60, async () => { const n = (await notices()).trim(); if (n && n !== old.trim()) shown.add(n.replace(/\s*\n\s*/g, ' | ')); return [...shown].some((x) => /task|verified|failed/i.test(x)) && Date.now() - t > 1500 })
  await sleep(1500)
  return { ms: Date.now() - t, shown: [...shown], told: toasts(t - 1000, /./s), log: logLines(/repair|verif|already|running/i).filter((l) => !/Connectiv|Progress/.test(l)).slice(-5).map((l) => l.slice(11, 200)) }
}
let base, known
const cancel = async () => {
  if (!(await queue()).list.includes(big)) return
  await go('#/download-manager')
  await sleep(1500)
  await click('.downloadHero button', 'cancel$')
  await until('the question', 10, () => click('[role=dialog] button, dialog button', '^delete files$'))
  await until('an empty queue', 30, async () => !(await queue()).list.length)
  await sleep(3000)
}
try {
  const [a, b] = [await info(big), await info(small)]
  if (a.installed || !b.installed || (await queue()).list.length) throw new Error('see the usage at the top; the queue must be empty')
  base = (await page(() => window.api.requestAppSettings())).defaultInstallPath
  known = readdirSync(base)
  await openPage(big, /^install/i)
  await page(() => document.querySelector('button.mainBtn').click())
  // The window offers the folder of the last download, which may be on a drive that is gone.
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
  const sent = (await until('the queue', 30, () => page((id) => window.api.getDMQueueInformation().then((q) => q.elements.find((e) => e.params.appName === id)?.params.path), big))).got
  if (sent.replaceAll('\\', '/') !== base.replaceAll('\\', '/')) throw new Error(`it went to ${sent}`)
  markLog()
  await until('the download to move', 90, () => logLines(/Progress for/).length > 2)
  const busy = await verify()
  const q = await queue()
  check('H3 Verify says that another task is still running', /another task .*is still running/i.test([...busy.shown, ...busy.told].join('\n')), busy)
  check('the download goes on', q.list[0] === big && q.state === 'running', q)
  await cancel()
  check('the download is cancelled and its files are gone', JSON.stringify(readdirSync(base)) === JSON.stringify(known) && !(await info(big)).installed, { base: readdirSync(base) })
  const free = await verify()
  check('the same Verify works once nothing downloads', /All files verified/.test([...free.shown, ...free.told].join('\n')), free)
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), notices: await notices().catch(() => null), log: logLines(/WARN|ERROR|repair/i).slice(-6).map((l) => l.slice(0, 220)) })
  await cancel().catch(() => {})
}
finish()
