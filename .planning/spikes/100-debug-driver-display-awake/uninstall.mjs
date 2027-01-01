// LIVE-CHECKS E16 on macOS: a running game is not uninstalled while another one runs too; once both are closed it is.
// It turns on "Delete Steam games directly in GameLib" for the run and puts it back.
// Usage: node uninstall.mjs refuse | remove | install (put LIMBO back)
// LIVE-CHECKS E6 on Windows: node uninstall.mjs running. Avernum 6, started from Steam, is not uninstalled while it runs. Steam must
// run too: GameLib then deletes nothing itself, so a refusal that fails ends in Steam's question and not in a lost game.
// LIVE-CHECKS E5 on Windows: node uninstall.mjs closed <appId>, with Steam closed, REALLY DELETES that game. Then start Steam and run
// node uninstall.mjs listed <appId>.
// LIVE-CHECKS E12 on Windows: node uninstall.mjs closed <appId> <file in the game's folder> first tries it with that file locked.
// LIVE-CHECKS E9 on Windows: node uninstall.mjs unadopted <appId>, with Steam running and the game not installed, installs the game and
// deletes it before Steam has picked it up.
import { execFileSync, spawn } from 'node:child_process'
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs'
import { homedir } from 'node:os'
import { basename, dirname } from 'node:path'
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
      // Yes is off, and the name and the text are not final, until GameLib knows who will delete the game.
      const yes = [...(d?.querySelectorAll('button') ?? [])].find((b) => /^(yes|uninstall)/i.test(b.innerText.trim()))
      return yes && !yes.disabled && d.innerText
    }),
  )
  log({ box: got })
  await sleep(1000)
}

/** One value of Steam's key in the registry, such as `RunningAppID`. */
const steamValue = (name) =>
  execFileSync('reg', ['query', 'HKCU\\Software\\Valve\\Steam', '/v', name], { encoding: 'utf8' }).match(/REG_\w+\s+(.*?)\s*$/m)[1]

const libraryList = () => readFileSync(`${steamValue('SteamPath')}/steamapps/libraryfolders.vdf`, 'utf8')
/** The `steamapps` folders of all Steam libraries. */
const steamapps = () => [...libraryList().matchAll(/"path"\s+"([^"]+)"/g)].map((m) => `${m[1].replaceAll('\\\\', '/')}/steamapps`)
const manifestOf = (id) => steamapps().map((s) => `${s}/appmanifest_${id}.acf`).find((f) => existsSync(f))
const steamRuns = () => execFileSync('tasklist', ['/FI', 'IMAGENAME eq steam.exe', '/NH'], { encoding: 'utf8' }).includes('steam.exe')

/** Another program that has the file open for itself alone. Returns what ends it. */
const lock = async (file) => {
  const script = "$f = [IO.File]::Open($env:LOCK_FILE, 'Open', 'Read', 'None'); 'locked'; [void][Console]::In.ReadLine(); $f.Close()"
  const holder = spawn('powershell.exe', ['-NoProfile', '-Command', script], { env: { ...process.env, LOCK_FILE: file }, windowsHide: true, stdio: ['pipe', 'pipe', 'inherit'] })
  const ended = new Promise((r) => holder.on('exit', r))
  let said = ''
  holder.stdout.on('data', (d) => (said += d))
  await until('the lock', 20, () => {
    if (holder.exitCode !== null) throw new Error('the file could not be locked')
    return said.includes('locked')
  })
  return () => (holder.stdin.end('\n'), ended)
}

const withLock = async ({ folder, manifest, file }) => {
  const count = () => readdirSync(folder, { recursive: true, withFileTypes: true }).filter((e) => e.isFile()).length
  const filesBefore = count()
  const release = await lock(`${folder}/${file}`)
  try {
    markLog()
    await openBox()
    await click('[role=dialog] button, dialog button', '^(yes|uninstall)')
    const { ms } = await until('the failure', 30, () => logLines(/Failed to remove native install/).length)
    await sleep(2000)
    const lines = logLines(/remove_copy|Failed to remove/).map((l) => l.slice(30))
    const button = await main()
    const seen = { ms, button, notices: await notices(), filesBefore, filesLeft: count(), lines }
    check('E12 failed after two tries, and the game is still listed', lines.filter((l) => /try [12] failed/.test(l)).length === 2 && existsSync(manifest) && /^play/i.test(button), seen)
    check('E12 the log names the locked file', lines.some((l) => l.includes(file)), file)
  } finally {
    await release()
  }
}

const whileClosed = async (id, file) => {
  const manifest = manifestOf(id)
  if (!manifest || steamRuns() || processes(id).length) throw new Error('not installed, Steam runs, or the game runs')
  const [, name] = readFileSync(manifest, 'utf8').match(/"installdir"\s+"([^"\\/]+)"/)
  const library = dirname(manifest)
  const folder = `${library}/common/${name}`
  const cache = `${library}/shadercache/${id}`
  const others = () => [...readdirSync(library), ...readdirSync(`${library}/common`)].filter((n) => n !== name && n !== basename(manifest)).sort().join('|')
  const steamLog = `${steamValue('SteamPath')}/logs/console_log.txt`
  const [othersBefore, logBefore, hadCache] = [others(), statSync(steamLog).size, existsSync(cache)]
  if (!existsSync(folder)) throw new Error('the folder is not there')
  await open(id)
  const route = await page((id) => window.api.getSteamDeleteRoute(id), id)
  log({ uninstall: id, folder: name, button: await main(), route })
  if (route.gamelibDelete !== true || route.delegated !== false) throw new Error('GameLib would not delete it itself')
  await click('[role=tab]', '^install')
  await sleep(500)
  const row = file ? 'E12 freed:' : 'E5'
  if (file) await withLock({ folder, manifest, file })
  markLog()
  await openBox()
  await click('[role=dialog] button, dialog button', '^(yes|uninstall)')
  const { ms } = await until('the game removed', 45, async () => !existsSync(folder) && !existsSync(manifest) && /^install/i.test(await main()))
  await sleep(2000)
  check(`${row} folder and manifest gone, GameLib offers Install`, !existsSync(folder) && !existsSync(manifest), {
    ms,
    button: await main(),
    notices: await notices(),
    log: logLines(/uninstall|deleting|files left|removed/i).map((l) => l.slice(30)),
  })
  check(`${row} nothing else in that library changed`, others() === othersBefore && existsSync(cache) === hadCache, { shadercache: existsSync(cache) })
  check(`${row} Steam stayed closed`, !steamRuns() && statSync(steamLog).size === logBefore)
}

/** Steam's own answer to "is it installed", which it writes to its log. The registry's Installed stays 1 for games that are long gone. */
const steamState = async (id) => {
  const steam = steamValue('SteamPath')
  const steamLog = () => readFileSync(`${steam}/logs/console_log.txt`, 'utf8')
  const before = steamLog().length
  execFileSync(`${steam}/steam.exe`, [`+app_status ${id}`])
  const { got } = await until("Steam's answer", 15, () => steamLog().slice(before).match(/install state: (.*?)\s*$/m)?.[1])
  return got
}

/** After `closed`: a signed-in Steam does not have the game, and neither has GameLib. */
const afterwards = async (id) => {
  const user = () => Number(execFileSync('reg', ['query', 'HKCU\\Software\\Valve\\Steam\\ActiveProcess', '/v', 'ActiveUser'], { encoding: 'utf8' }).match(/REG_DWORD\s+(\S+)/)[1])
  await until('Steam signed in', 60, () => steamRuns() && user())
  // Steam reads its libraries and may start repairs in this time.
  await sleep(20000)
  const state = await steamState(id)
  const seen = { manifest: !!manifestOf(id), inLibraryList: libraryList().includes(`"${id}"`), state }
  check('E5 Steam does not list it', !seen.manifest && !seen.inLibraryList && state === 'uninstalled', seen)
  await open(id)
  check('E5 GameLib still offers Install', /^install/i.test(await main()), await main())
}

const unadopted = async (id) => {
  const steamPid = () => execFileSync('tasklist', ['/FI', 'IMAGENAME eq steam.exe', '/NH', '/FO', 'CSV'], { encoding: 'utf8' }).match(/"steam\.exe","(\d+)"/i)?.[1]
  const pid = steamPid()
  if (!pid || manifestOf(id)) throw new Error('Steam is closed, or the game is installed')
  await open(id)
  if (!/^install/i.test(await main())) throw new Error('GameLib does not offer Install')
  markLog()
  await page(() => document.querySelector('button.mainBtn').click())
  const { ms: installMs } = await until('the install', 90, () => logLines(new RegExp(`Finished Installation of ${id}`)).length && manifestOf(id))
  await sleep(3000)
  const manifest = manifestOf(id)
  const folder = `${dirname(manifest)}/common/${readFileSync(manifest, 'utf8').match(/"installdir"\s+"([^"\\/]+)"/)[1]}`
  const installed = await steamState(id)
  const adoption = logLines(/adoption/).map((l) => l.slice(30))
  check('E9 installed by GameLib, and Steam does not know it', existsSync(folder) && installed === 'uninstalled' && steamPid() === pid, { installMs, steam: installed, button: await main(), notices: await notices(), adoption })
  log({ route: await page((id) => window.api.getSteamDeleteRoute(id), id) })

  const steamLog = () => readFileSync(`${steamValue('SteamPath')}/logs/console_log.txt`, 'utf8')
  const before = steamLog().length
  await open(id)
  await click('[role=tab]', '^install')
  await sleep(500)
  markLog()
  await openBox()
  await click('[role=dialog] button, dialog button', '^(yes|uninstall)')
  const { ms } = await until('the game removed', 45, async () => !existsSync(folder) && !manifestOf(id) && /^install/i.test(await main()))
  // Long enough for a request to Steam to show up in Steam's log.
  await sleep(3000)
  const asked = steamLog().slice(before).split(/\r?\n/).filter((l) => /uninstall/i.test(l))
  check('E9 GameLib asked and deleted it, and Steam was not asked', !existsSync(folder) && !manifestOf(id) && !asked.length && steamPid() === pid, {
    ms,
    asked,
    button: await main(),
    notices: await notices(),
    log: logLines(/uninstall|deleting|removed|adopt/i).map((l) => l.slice(30)),
  })
  const after = await steamState(id)
  check('E9 Steam does not list it afterwards', after === 'uninstalled', after)
}

const whileRunning = async (id) => {
  const steam = steamValue('SteamPath')
  const installed = () => !!manifestOf(id)
  const steamLog = () => readFileSync(`${steam}/logs/console_log.txt`, 'utf8')
  if (!installed() || !steamRuns() || steamValue('RunningAppID') !== '0x0') throw new Error('not installed, Steam is closed, or a game runs')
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
const onWindows = { running: () => whileRunning('206060'), closed: whileClosed, listed: afterwards, unadopted }
if (windows || onWindows[part]) {
  try {
    if (!windows || !onWindows[part]) throw new Error('running, closed, listed and unadopted are the parts for Windows, the others are for macOS')
    if (part !== 'running' && !/^\d+$/.test(process.argv[3] ?? '')) throw new Error('give the app id')
    await onWindows[part](...process.argv.slice(3))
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
