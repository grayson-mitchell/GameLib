// LIVE-CHECKS I11: with a wrong date on this computer, the page of a game that is not installed names the date as the cause.
// Start it first, then change the date: it waits for that, opens the page and writes down what is shown, until the sizes are there. A
// person changes the date, puts it back and presses Retry. Going back a year does it too, and browsers keep their cookies.
// Usage: node wrong-date.mjs <runner> <app id> <minutes>
import { go, page, sleep } from './drive.mjs'
import { check, finish, log, logLines, markLog } from './games.mjs'

const [runner, id, minutes] = process.argv.slice(2)
const t0 = performance.now()
const offset = Date.now() - t0
const wrong = () => Math.abs(Date.now() - performance.now() - offset) > 30 * 86400_000
const inTime = () => performance.now() - t0 < Number(minutes) * 60_000
const shown = () =>
  page(() => ({
    sentence: document.body.innerText.split(/\n+/).filter((l) => /certificate|date and time|couldn.t load/i.test(l)).join(' | '),
    sizes: [...document.body.innerText.matchAll(/[^\n]*[\d.]+ [KMGT]i?B[^\n]*/g)].map((m) => m[0].trim()).join(' | '),
    retry: [...document.querySelectorAll('button, a')].filter((b) => b.offsetParent && /retry|try again/i.test(b.innerText)).map((b) => b.innerText.trim()).join(),
  }))
log({ waitingForTheDate: new Date().toISOString() })
while (!wrong() && inTime()) await sleep(500)
if (wrong()) {
  log({ dateIsNow: new Date().toISOString() })
  await sleep(2000)
  markLog()
  await go(`#/gamepage/${runner}/${id}`)
  let last = ''
  let named = false
  let sizes = false
  while (inTime() && !(named && sizes)) {
    const now = { dateWrong: wrong(), ...(await shown().catch((e) => ({ error: String(e) }))) }
    if (JSON.stringify(now) !== last) log(now)
    last = JSON.stringify(now)
    named ||= now.dateWrong && /certificate was rejected.*date and time/i.test(now.sentence ?? '')
    sizes = !now.dateWrong && !now.retry && !!now.sizes
    await sleep(700)
  }
  const lines = logLines(/certificate/i).map((l) => l.slice(0, 260))
  check('I11 the page named the date as the cause', named, { lines })
  check('I11 the sizes came after the date was right again', sizes)
} else check('I11 the date was changed', false)
finish()
