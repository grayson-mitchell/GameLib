// LIVE-CHECKS H6 on Windows: a Verify that ends while GameLib is in front is told in the app only; one that ends while another
// window is in front also gives a notification of Windows, with the same words.
// It takes the front for about half a minute and gives it back: do not type meanwhile.
// Usage: node verify-front.mjs <runner> <appId>    an installed game that is not damaged
import { execFileSync } from 'node:child_process'
import { go, page, sleep, until } from './drive.mjs'
import { check, finish, logLines, main, markLog, notices } from './games.mjs'
import { helper } from './quit-box.mjs'
import { toasts } from './toasts.mjs'

const [runner, id] = process.argv.slice(2)
let ui
try {
  const pids = [...execFileSync('tasklist', ['/FI', 'IMAGENAME eq gamelib-shell.exe', '/NH', '/FO', 'CSV'], { encoding: 'utf8' }).matchAll(/"gamelib-shell\.exe","(\d+)"/g)].map((m) => m[1])
  if (pids.length !== 1) throw new Error('not exactly one GameLib')
  const title = await page(async (id, runner) => (await window.api.getGameInfo(id, runner)).title, id, runner)
  await go(`#/gamepage/${runner}/${id}`)
  await until('the page', 20, async () => (await page((id) => location.hash.endsWith(id), id)) && /^play/i.test(await main()))
  await sleep(runner === 'nile' ? 15000 : 1500)
  await page(() => [...document.querySelectorAll('[role=tab]')].find((x) => /^install/i.test(x.innerText.trim())).click())
  ui = await helper(pids[0], 'front.ps1')
  const run = async (other) => {
    await until('no message of before', 15, async () => { await page(() => document.querySelectorAll('.noticeStackDismiss').forEach((b) => b.click())); return !(await notices()).includes(title) })
    const first = await ui.ask('app')
    if (!first.isGameLib) throw new Error(`GameLib did not come to the front: ${first.front}`)
    markLog()
    const t = Date.now()
    await until('Verify', 10, () => page(() => { const b = [...document.querySelectorAll('button, a')].find((x) => x.offsetParent && /^verify$/i.test(x.innerText.trim())); return b && !b.disabled ? (b.click(), true) : null }))
    const during = other ? await ui.ask('other') : first
    // The front is read again at the end: what counts is who has it when Verify ends.
    await until('the end of Verify', 200, () => logLines(/Finished repairing/).length)
    const atEnd = await ui.ask('who')
    await sleep(2500)
    const back = other ? await ui.ask('app') : atEnd
    await sleep(1000)
    const inApp = (await notices()).split('\n').map((l) => l.trim()).filter(Boolean)
    return { ms: Date.now() - t, during, atEnd, back, inApp, told: toasts(t, /./s).filter((x) => x.includes(title)), log: logLines(/notify\(\)/).map((l) => l.slice(0, 110)) }
  }
  const stay = await run(false)
  check('H6 GameLib in front: the message in the app only', stay.atEnd.isGameLib && stay.inApp.includes('All files verified') && !stay.told.length && !stay.log.length, stay)
  const away = await run(true)
  check('H6 another window in front: a notification, and the same words in the app', !away.atEnd.isGameLib && away.inApp.includes('All files verified') && away.told.length === 1 && away.told[0] === `${title}: All files verified`, away)
} catch (e) {
  check('the run finished', false, { error: String(e.stack ?? e), notices: await notices().catch(() => null) })
}
await ui?.ask('end').catch(() => {})
ui?.end()
finish()
