// LIVE-CHECKS F9, F10, F12 on macOS: scripts, Launch without Steam and launch arguments, for a Mac game and a bridge game.
// On Windows F9 only, with the parts direct (Avernum 5 and 6 without Steam) and steam (Avernum 6 through Steam). F1 there with the
// part closed, which must be named and needs Steam closed.
// LIMBO needs Steam (it ends at once without it), so Machinarium is the Mac game without Steam.
// Usage: node launch.mjs <folder for the script's record> [direct|bridge|steam|crash ...], one part at a time or all
import { execFileSync } from 'node:child_process'
import { chmodSync, existsSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { page, running, sleep, until, windows } from './drive.mjs'
import { check, finish, log, logLines, main, markLog, notices, open, press, processes, set, start, stop } from './games.mjs'

const [MAC, DIRECT, BRIDGE] = ['48000', '40700', '206040']
const WINDOWS = ['206060', '206040']
const GAMES = windows ? WINDOWS : [MAC, DIRECT, BRIDGE]
const parts = process.argv.slice(3)
const wanted = (part) => !parts.length || parts.includes(part)
// The parts below the Windows ones need games and tools of the Mac.
const onMac = (part) => !windows && wanted(part)
const dir = process.argv[2]
const record = `${dir}/scripts-ran.txt`
const script = windows ? resolve(dir, 'hook.cmd') : `${dir}/hook.sh`
// In a .cmd the record comes first: `echo ...206040>> file` would read the 0 as a stream number.
writeFileSync(
  script,
  windows
    ? `@echo off\r\n>> "${resolve(record)}" echo %HEROIC_GAME_SCRIPT_STAGE% %HEROIC_GAME_APP_NAME%\r\n`
    : `#!/bin/sh\necho "$HEROIC_GAME_SCRIPT_STAGE $HEROIC_GAME_APP_NAME" >> "${record}"\n`
)
chmodSync(script, 0o755)
const ran = () => (existsSync(record) ? readFileSync(record, 'utf8').trim().split(/\r?\n/) : [])
const ARG = '-gamelib-check'
const delivered = (seconds) =>
  execFileSync('/usr/bin/log', ['show', '--last', `${seconds}s`, '--info', '--predicate', 'process == "NotificationCenter"'], { encoding: 'utf8' })
    .split('\n')
    .filter((l) => /addDelivered for com\.(apple\.Terminal|gamelib)/.test(l))
/** Play, Stop, Play and a quit in the game, with Steam closed all the time. */
const withSteamClosed = async (id) => {
  const steam = () => running('/Steam/steam.exe').length
  // Steam writes here whenever it starts, so a start between two looks is seen too.
  const steamLog = 'C:/Program Files (x86)/Steam/logs/console_log.txt'
  const size = () => statSync(steamLog).size
  if (steam()) throw new Error('Steam is running')
  const before = size()
  const steamStayedClosed = () => !steam() && size() === before
  await set(id, { ...NONE, launchWithoutSteam: true })
  for (const end of ['Stop', 'a quit in the game']) {
    markLog()
    await start(id)
    const button = await main()
    check(`F1 before ${end}: playing, Steam closed`, processes(id).length && /playing/i.test(button) && steamStayedClosed(), { button, notices: await notices() })
    if (end === 'Stop') await stop(id)
    else {
      // GameLib takes a game that ends within 15 s for one that needs Steam.
      await sleep(13000)
      // Asks the window to close, as its X does.
      for (const l of processes(id)) execFileSync('taskkill', ['/PID', l.split(' ')[0]])
      await until('the end is seen', 45, async () => !processes(id).length && /^play/i.test(await main()))
    }
    await sleep(2000)
    const lines = logLines(/launch process exited|offer/).map((l) => l.slice(30))
    check(`F1 ${end}: the end is seen, Steam closed`, lines.some((l) => l.includes('launch process exited')) && steamStayedClosed(), { button: await main(), lines, notices: await notices() })
  }
}
const NONE = { beforeLaunchScriptPath: '', afterLaunchScriptPath: '', launcherArgs: '', launchWithoutSteam: false }

const play = async (id, name, values, extra) => {
  rmSync(record, { force: true })
  await set(id, { ...NONE, ...values })
  markLog()
  await start(id)
  const commands = processes(id)
  if (values.launcherArgs) check(`F12 ${name}: the argument reached the game`, commands.some((c) => c.includes(values.launcherArgs)), commands.map((c) => c.slice(-90)))
  if (values.launchWithoutSteam) {
    const lines = logLines(/without Steam|via the .* route|steam:\/\//)
    check(`F10 ${name}: started without Steam`, lines.some((l) => l.includes(`${id} without Steam`)) && !lines.some((l) => /fell back|normal Steam launch|steam:\/\//.test(l)), lines.map((l) => l.slice(50)))
  }
  await extra?.()
  const during = ran()
  await stop(id)
  await sleep(2000)
  // Operator rule of 2026-12-27: no script when the launch is handed to the Steam app.
  const handedOver = (windows || id !== BRIDGE) && !values.launchWithoutSteam
  const [first, last] = handedOver ? [[], []] : [[`before ${id}`], [`before ${id}`, `after ${id}`]]
  if (values.beforeLaunchScriptPath) check(`F9 ${name}: ${handedOver ? 'no script runs' : 'each script ran once'}`, String(during) === String(first) && String(ran()) === String(last), { during, after: ran() })
}
const scripts = { beforeLaunchScriptPath: script, afterLaunchScriptPath: script }

try {
  if (GAMES.some((id) => processes(id).length)) throw new Error('a game is already running')
  if (windows) {
    if (wanted('direct')) for (const id of WINDOWS) await play(id, `${id} without Steam`, { ...scripts, launchWithoutSteam: true })
    if (wanted('steam')) await play(WINDOWS[0], `${WINDOWS[0]} through Steam`, scripts)
    if (parts.includes('closed')) await withSteamClosed(WINDOWS[0])
  }
  if (onMac('direct')) await play(DIRECT, 'Mac game without Steam', { ...scripts, launchWithoutSteam: true, launcherArgs: ARG })
  if (onMac('bridge')) await play(BRIDGE, 'bridge game without Steam', { ...scripts, launchWithoutSteam: true, launcherArgs: ARG })
  if (onMac('bridge')) await play(BRIDGE, 'bridge game', { ...scripts, launcherArgs: ARG })

  if (onMac('steam')) {
    await set(MAC, { ...NONE, launcherArgs: '-a "never closed' })
    markLog()
    await open(MAC)
    await press('^play')
    await until('the refusal', 15, () => logLines(/not launched: its launch arguments/).length)
    await sleep(3000)
    // GameLib writes no line for this notification, so macOS is asked. A dev build's notifications belong to Terminal.
    const told = delivered(6)
    check('F12 unclosed quote: told, not started, Play is back', told.length && /^play/i.test(await main()) && !processes(MAC).length, { button: await main(), told: told.length, log: logLines(/not launched/).map((l) => l.slice(30)) })

    await play(MAC, 'Mac game through Steam, arguments cleared', scripts, () => {
      const urls = logLines(/steam:\/\//)
      check('F12 empty arguments: the plain link', urls.some((l) => l.includes(`rungameid/${MAC}`)) && !urls.some((l) => l.includes('steam://run/')), urls.map((l) => l.slice(30)))
    })
  }

  if (onMac('crash')) {
    rmSync(record, { force: true })
    await set(MAC, { ...NONE, ...scripts, launchWithoutSteam: true })
    await open(MAC)
    await press('^play')
    await until('the offer to play with Steam', 30, async () => /probably needs the Steam app/.test(await notices()))
    await sleep(5000)
    check('F9 a game that ends at once: each script ran once', String(ran()) === `before ${MAC},after ${MAC}`, ran())
    await page(() => [...document.querySelectorAll('button')].find((b) => /^not now$/i.test(b.innerText.trim()))?.click())
  }
} catch (e) {
  check('the run finished', false, { error: String(e), button: await main().catch(() => null), notices: await notices().catch(() => null) })
  for (const id of GAMES) if (processes(id).length) await stop(id).catch(() => log({ stillRunning: id }))
}
for (const id of GAMES) await set(id, NONE).catch((e) => log({ notReset: id, e: String(e) }))
finish()
