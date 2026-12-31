// LIVE-CHECKS F7: the "Launch without Steam" switch in the settings of installed Steam games. It is off, with its reason behind the (i),
// for a game with Steam DRM, on offer for one without, and no game shows an empty Steam card. It reads only and starts nothing.
// GameLib's own verdict says which case a game is. Usage: node steam-card.mjs <appId> ...
import { page, sleep, until } from './drive.mjs'
import { check, finish, log, open } from './games.mjs'

const card = () =>
  page(() => {
    const c = [...document.querySelectorAll('.settingsCard')].find((x) => x.querySelector('.settingsCard__title')?.innerText.trim() === 'Steam')
    const input = c?.querySelector('#launchWithoutSteam')
    return {
      shown: !!c?.offsetParent,
      empty: !!c && c.children.length < 2,
      switch: input && (input.disabled ? 'off' : 'on offer'),
      info: !!c?.querySelector('.helpLink'),
      reason: c?.querySelector('.poppedElement')?.innerText.trim() ?? null,
    }
  })
const dialog = () => page(() => !!document.querySelector('.settingsCard')?.closest('[role=dialog]'))

const seenKinds = new Set()
for (const id of process.argv.slice(2)) {
  try {
    await open(id)
    const verdict = await page((id) => window.api.steamDirectLaunchVerdict(id), id)
    const title = await page(() => document.querySelector('h1')?.innerText.trim())
    const hasSettings = await page(() => {
      const b = document.querySelector('.settings-icon')
      b?.click()
      return !!b
    })
    if (!hasSettings) {
      log({ id, title, verdict, noSettingsButton: true })
      continue
    }
    await until('the settings', 10, dialog)
    await page(() => document.querySelector('[role=dialog] [role=tab]').click())
    // The verdict reaches the card after the dialog is open.
    await sleep(700)
    if ((await card()).info) await page(() => [...document.querySelectorAll('.settingsCard')].find((x) => x.querySelector('#launchWithoutSteam')).querySelector('.helpLink').click())
    await sleep(300)
    const seen = await card()
    const drm = verdict.reason === 'steam-drm'
    const right = drm ? seen.switch === 'off' && /uses Steam DRM/.test(seen.reason ?? '') : verdict.applies ? seen.switch === 'on offer' : !seen.shown
    check(`F7 ${title} (${id})`, right && !(seen.shown && seen.empty), { verdict, ...seen })
    seenKinds.add(drm ? 'drm' : verdict.applies ? 'on offer' : 'hidden')
    await page(() => document.querySelector('[role=dialog] button[aria-label=close]').click())
    await until('the settings closed', 5, async () => !(await dialog()))
  } catch (e) {
    check(`the run finished for ${id}`, false, String(e))
  }
}
check('a game with DRM and one without were seen', seenKinds.has('drm') && seenKinds.has('on offer'), [...seenKinds])
finish()
