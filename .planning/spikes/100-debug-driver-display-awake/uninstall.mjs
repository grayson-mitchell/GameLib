// LIVE-CHECKS E16 on macOS: a running game is not uninstalled while another one runs too; once both are closed it is.
// It turns on "Delete Steam games directly in GameLib" for the run and puts it back.
// Usage: node uninstall.mjs refuse | remove | install (put LIMBO back)
import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { homedir } from 'node:os'
import { page, sleep, until } from './drive.mjs'
import { check, finish, log, logLines, main, markLog, notices, open, processes, start, stop } from './games.mjs'

const [LOW, HIGH] = ['40700', '48000'] // Machinarium, LIMBO: the one with the higher app id is uninstalled
const apps = `${homedir()}/Library/Application Support/Steam/steamapps`
// The folder itself can stay: Steam leaves files it did not download (.DS_Store, installscript.vdf).
const onDisk = () => ({ game: existsSync(`${apps}/common/Limbo/LIMBO.app`), manifest: existsSync(`${apps}/appmanifest_${HIGH}.acf`) })
const both = (want) => Object.values(onDisk()).every((v) => v === want)
const KEY = 'enableSteamNativeDelete'
const readKey = () => page(async (k) => (await window.api.requestAppSettings())[k], KEY)
const setKey = async (value) => {
  await page((key, value) => window.api.setSetting({ appName: 'default', key, value }), KEY, value)
  await until(`${KEY}=${value}`, 5, async () => (await readKey()) === value)
}
const click = (selector, text) =>
  page(
    (selector, text) => {
      const el = [...document.querySelectorAll(selector)].find((x) => x.offsetParent && new RegExp(text, 'i').test(x.innerText.trim()))
      if (!el) throw `no "${text}" among: ${[...document.querySelectorAll(selector)].map((x) => x.innerText.trim()).join(' | ')}`
      el.click()
    },
    selector,
    text,
  )
const danger = () =>
  page(() => {
    const b = document.querySelector('.dangerButton')
    return b && { text: b.innerText, off: b.ariaDisabled === 'true', why: b.title }
  })

const part = process.argv[2]
const was = await readKey()
try {
  if (!both(part !== 'install') || processes(LOW).length || processes(HIGH).length)
    throw new Error('LIMBO is not in the state this part needs, or a game runs')
  await setKey(true)
  if (part === 'refuse') {
    await start(LOW)
    await start(HIGH)
    check('both games run', processes(LOW).length && processes(HIGH).length)
    await click('[role=tab]', '^install')
    await sleep(500)
    const button = await danger()
    check('the Uninstall button is off while the game runs', button?.off, button)
    // The button cannot be pressed, so the refusal behind it is asked directly, as the box would.
    markLog()
    await page((id) => void window.api.uninstall(id, 'steam', false, false, true), HIGH)
    await until('the refusal', 20, () => logLines(/Refused to uninstall/).length)
    await sleep(1000)
    check('E16 refused while both run', /is running\. Quit it/.test(await notices()) && both(true) && processes(HIGH).length, {
      notice: await notices(),
      log: logLines(/uninstall/i).map((l) => l.slice(30)),
      ...onDisk(),
    })
    // The refusal tells the page that LIMBO is done, so its Stop is gone (todo of 2027-01-01) and the game is ended here.
    check('LIMBO still reads as playing after the refusal', /stop|playing/i.test(await main()), await main())
    execFileSync('pkill', ['-f', 'common/Limbo/'])
    await stop(LOW)
  }
  if (part === 'remove') {
    await open(HIGH)
    await click('[role=tab]', '^install')
    await sleep(500)
    markLog()
    await click('.dangerButton', '^uninstall')
    const box = (
      await until('the box', 10, () =>
        page(() => {
          const d = [...document.querySelectorAll('[role=dialog], dialog')].find((x) => /uninstall/i.test(x.innerText))
          return d?.querySelectorAll('button').length > 1 && d.innerText
        }),
      )
    ).got
    log({ box })
    await sleep(1000)
    await click('[role=dialog] button, dialog button', '^(yes|uninstall)')
    const { ms } = await until('LIMBO removed', 45, async () => both(false) && /^install/i.test(await main()))
    check('E16 removed once both are closed', both(false), {
      ms,
      ...onDisk(),
      button: await main(),
      log: logLines(/uninstall|deleting|files left/i).map((l) => l.slice(30)),
    })
  }
  if (part === 'install') {
    await open(HIGH)
    await page(() => document.querySelector('button.mainBtn').click())
    const { ms } = await until('LIMBO installed', 100, async () => both(true) && /^play/i.test(await main()))
    check('LIMBO is back', both(true), { ms, ...onDisk() })
  }
} catch (e) {
  check('the run finished', false, {
    error: String(e),
    button: await main().catch(() => null),
    notices: await notices().catch(() => null),
    ...onDisk(),
  })
  for (const id of [LOW, HIGH]) if (processes(id).length) await stop(id).catch(() => log({ stillRunning: id }))
}
await setKey(was)
log({ setting: KEY, putBackTo: await readKey() })
finish()
