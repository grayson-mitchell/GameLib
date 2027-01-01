// Notices beside an open store page (todo 2026-12-30-in-app-notices-are-hidden-behind-store-pages): raises test notices, opens each store
// page and says here what to look at. A person only watches: the page cannot see the native store view that lies over it.
// Usage: node notices.mjs [seconds per step, 6 by default]
// A store page silences the driver, so the whole round runs on timers in the page and answers through gamelib.log.
// It presses no button of GameLib but the notices' X and the dialog's, and changes no game or setting. Start GameLib again before another round.
import { page, sleep } from './drive.mjs'
import { check, finish, log, logLines, markLog } from './games.mjs'

const seconds = Number(process.argv[2] ?? 6)
const TAG = '[NOTICE-CHECK]'

/** Runs in the page, so it uses nothing from this file. */
const round = (ms, tag) => {
  const api = window.__gamelibNotices
  if (!api) throw 'no __gamelibNotices: this is not a dev build'
  if (document.querySelector('.noticeStackToast')) throw 'a real notice is up: dismiss it first'
  const wait = (ms) => new Promise((r) => setTimeout(r, ms))
  const say = (o) => window.api.logInfo(`${tag} ${JSON.stringify(o)}`)
  const go = (hash) => void (location.hash = hash)
  const box = (selector) => document.querySelector(selector)?.getBoundingClientRect()
  const seen = () => {
    const [slot, stack] = [box('.WebView__embedSlot'), box('.noticeStack')]
    return {
      notices: document.querySelectorAll('.noticeStackToast').length,
      slotBottom: slot && Math.round(slot.bottom),
      slotHeight: slot && Math.round(slot.height),
      stackTop: stack && Math.round(stack.top),
      scrolls: !!document.querySelector('.noticeStack--capped'),
      storeHidden: !!document.querySelector('[data-placeholder-reason^="suppressed"]'),
      window: innerHeight
    }
  }
  const apart = (s) => s.slotHeight > 0 && s.slotBottom <= s.stackTop
  const step = async (name, look, test) => {
    say({ look })
    await wait(ms)
    const s = seen()
    say({ check: name, pass: !!test(s), seen: s })
    return s
  }
  const dismiss = async () => {
    document.querySelectorAll('.noticeStackDismiss').forEach((x) => x.click())
    await wait(1500)
  }
  const run = async () => {
    // The driver still has to read this function's answer, and a store page would silence it.
    await wait(2000)
    api.removal()
    // Epic has no store view on Windows and Linux, only a panel of the page. It is not last, so the steps after it have a store.
    for (const store of ['steam', 'epic', 'gog', 'amazon']) {
      go(`#/store/${store}`)
      await step(`${store}: opened with two notices up`, `${store.toUpperCase()}: two notices, whole and readable, under the store page`, (s) => s.notices === 2 && !s.storeHidden && (apart(s) || (store === 'epic' && s.slotBottom === undefined)))
    }
    const small = seen().slotHeight
    await dismiss()
    const { slotHeight: full } = await step('no notices left', 'The notices are gone and the store page fills the space again', (s) => s.notices === 0 && s.slotHeight > small)
    api.removal()
    await step('two notices over an open store', 'Two notices again: the store page moves up. Is the movement acceptable?', (s) => s.notices === 2 && apart(s) && s.slotHeight < full)
    api.removal()
    api.removal()
    api.readOnly()
    await step('many notices', 'Many notices: at most half the window. If they scroll, try the wheel and the scrollbar', (s) => s.notices === 6 && apart(s) && s.window - s.stackTop <= s.window / 2 + 40)
    await dismiss()
    go('#/')
    await wait(1500)
    window.dispatchEvent(new Event('gamelib:show-about-dialog'))
    await wait(500)
    go('#/store/steam')
    await step('a store opened behind a dialog', 'The About box over an empty store page: the store must NOT cover it', (s) => s.storeHidden)
    document.querySelector('[role=dialog] [aria-label=close]')?.click()
    await step('the dialog closed', 'The box is gone and the store page shows', (s) => !s.storeHidden && !document.querySelector('[role=dialog]'))
  }
  run()
    .catch((e) => say({ check: 'the round finished', pass: false, seen: String(e) }))
    .finally(() => {
      go('#/')
      say({ end: true })
    })
}

markLog()
await page(round, seconds * 1000, TAG)
let told = 0
let ended = false
for (const limit = Date.now() + (seconds * 9 + 40) * 1000; !ended && Date.now() < limit; await sleep(200)) {
  // The last line may be half written, so only whole answers count.
  const lines = logLines(/\[NOTICE-CHECK\] .*\}\s*$/)
  for (const line of lines.slice(told)) {
    const o = JSON.parse(line.slice(line.indexOf(TAG) + TAG.length))
    if (o.look) log(o)
    else if (o.check) check(o.check, o.pass, o.seen)
    else ended = true
  }
  told = lines.length
}
if (!ended) check('the round finished', false, 'no end in gamelib.log')
log({ note: 'pass = the layout only. Whether the store view itself stayed clear of the notices and the box is for you to say.' })
finish()
