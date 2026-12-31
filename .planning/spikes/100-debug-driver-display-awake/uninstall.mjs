// LIVE-CHECKS E16 on macOS: a running game is not uninstalled while another one runs too; once both are closed it is.
// It turns on "Delete Steam games directly in GameLib" for the run and puts it back.
// Usage: node uninstall.mjs refuse | remove | install (put LIMBO back)
// LIVE-CHECKS E6 on Windows: node uninstall.mjs running. Avernum 6, started from Steam, is not uninstalled while it runs. Steam must
// run too: GameLib then deletes nothing itself, so a refusal that fails ends in Steam's question and not in a lost game.
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { page, sleep, until, windows } from './drive.mjs'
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

const openBox = async () => {
  await click('.dangerButton', '^uninstall')
  const { got } = await until('the box', 10, () =>
    page(() => {
      const d = [...document.querySelectorAll('[role=dialog], dialog')].find((x) => /uninstall/i.test(x.innerText))
      return d?.querySelectorAll('button').length > 1 && d.innerText
    }),
  )
  log({ box: got })
  await sleep(1000)
}

/** One value of Steam's key in the registry, such as `RunningAppID`. */
const steamValue = (name) =>
  execFileSync('reg', ['query', 'HKCU\\Software\\Valve\\Steam', '/v', name], { encoding: 'utf8' }).match(/REG_\w+\s+(.*?)\s*$/m)[1]

const whileRunning = async (id) => {
  const steam = steamValue('SteamPath')
  const libraries = [...readFileSync(`${steam}/steamapps/libraryfolders.vdf`, 'utf8').matchAll(/"path"\s+"([^"]+)"/g)].map((m) => m[1].replaceAll('\\\\', '/'))
  const installed = () => libraries.some((l) => existsSync(`${l}/steamapps/appmanifest_${id}.acf`))
  const steamLog = () => readFileSync(`${steam}/logs/console_log.txt`, 'utf8')
  const steamIsUp = execFileSync('tasklist', ['/FI', 'IMAGENAME eq steam.exe', '/NH'], { encoding: 'utf8' }).includes('steam.exe')
  if (!installed() || !steamIsUp || steamValue('RunningAppID') !== '0x0') throw new Error('not installed, Steam is closed, or a game runs')
  const before = steamLog().length
  try {
    await open(id)
    await click('[role=tab]', '^install')
    execFileSync(`${steam}/steam.exe`, [`steam://rungameid/${id}`])
    await until('the game', 40, () => processes(id).length && Number(steamValue('RunningAppID')) === Number(id))
    await sleep(4000)
    log({ startedFromSteam: id, button: await main(), uninstall: await danger() })
    markLog()
    if ((await danger())?.off) {
      check('the Uninstall button is off while the game runs', true)
      await page((id) => void window.api.uninstall(id, 'steam', false, false, true), id)
    } else {
      await openBox()
      await click('[role=dialog] button, dialog button', '^(yes|uninstall)')
    }
    const { got: notice } = await until('the refusal', 20, async () => {
      const now = await notices()
      return /is running\. Quit it/.test(now) && now
    })
    // Long enough for a request to Steam to show up in Steam's log.
    await sleep(3000)
    const asked = steamLog().slice(before).split(/\r?\n/).filter((l) => /uninstall/i.test(l))
    check('E6 refused, and Steam was not asked', !asked.length && installed() && processes(id).length && logLines(/Refused to uninstall/).length === 1, {
      notice,
      asked,
      installed: installed(),
      alive: processes(id).length,
      button: await main(),
      log: logLines(/uninstall/i).map((l) => l.slice(30)),
    })
  } finally {
    // Closes the window, as its X would: GameLib may show no Stop for a game it did not start.
    for (const l of processes(id)) execFileSync('taskkill', ['/PID', l.split(' ')[0]])
    await until('the game ended', 20, () => !processes(id).length)
  }
  check('still installed afterwards', installed())
}

const part = process.argv[2]
if (windows || part === 'running') {
  try {
    if (!windows || part !== 'running') throw new Error('running is the part for Windows, the others are for macOS')
    await whileRunning('206060')
  } catch (e) {
    check('the run finished', false, { error: String(e), button: await main().catch(() => null), notices: await notices().catch(() => null) })
  }
  finish()
}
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
    await openBox()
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
