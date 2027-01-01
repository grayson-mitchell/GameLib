// LIVE-CHECKS F11, and F13 with `watch` alone, on Windows: a person starts a Steam game with launch arguments, and this writes down the arguments the game really got,
// what GameLib shows and what Steam logs. Read-only, but for `set`, which fills in the field.
// Usage: node args-watch.mjs set <appId> [arguments] | node args-watch.mjs watch <appId> <minutes>
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, statSync } from 'node:fs'
import { page, sleep } from './drive.mjs'
import { log, logLines, markLog, open, processes, set } from './games.mjs'

const [part, id, value] = process.argv.slice(2)
if (part === 'set') {
  await set(id, { launcherArgs: value ?? '' })
  await open(id)
  log({ set: id, launcherArgs: value ?? '' })
  process.exit(0)
}
const steamLog = 'C:/Program Files (x86)/Steam/logs/console_log.txt'
const command = (pid) =>
  execFileSync('powershell.exe', ['-NoProfile', '-Command', `(Get-CimInstance Win32_Process -Filter "ProcessId=${Number(pid)}").CommandLine`], { encoding: 'utf8' }).trim()
let size = statSync(steamLog).size
const steamSays = () => {
  const text = readFileSync(steamLog)
  const fresh = text.length < size ? text : text.subarray(size)
  size = text.length
  return fresh.toString('utf8').split(/\r?\n/).filter((l) => l.includes(id)).map((l) => l.slice(0, 260))
}
markLog()
const manifest = [...readFileSync('C:/Program Files (x86)/Steam/steamapps/libraryfolders.vdf', 'utf8').matchAll(/"path"\s+"([^"]+)"/g)]
  .map((m) => `${m[1].replaceAll('\\\\', '/')}/steamapps/appmanifest_${id}.acf`)
  .find((f) => existsSync(f))
// For F13: what the manifest says while Steam updates the game before it starts it.
const fields = () => Object.fromEntries(['StateFlags', 'BytesToDownload', 'BytesDownloaded', 'BytesToStage', 'BytesStaged'].map((k) => [k, Number(readFileSync(manifest, 'utf8').match(new RegExp(`"${k}"\\s+"(\\d+)"`))?.[1])]))
let last = {}
let told = 0
const seen = new Map()
for (const end = Date.now() + Number(value ?? 5) * 60000; Date.now() < end; await sleep(300)) {
  const pids = processes(id).map((l) => l.split(' ')[0])
  for (const pid of pids) if (!seen.has(pid)) seen.set(pid, command(pid))
  const now = {
    manifest: fields(),
    game: pids.map((p) => seen.get(p)),
    ...(await page(() => ({
      route: location.hash,
      button: document.querySelector('button.mainBtn')?.innerText.trim(),
      notices: [...document.querySelectorAll('.noticeStack, [role=dialog]')].map((x) => x.innerText.replace(/\s*\n\s*/g, ' | ').slice(0, 400)).join(' || '),
    })).catch((e) => ({ error: String(e) }))),
  }
  const changed = Object.fromEntries(Object.entries(now).filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(last[k])))
  const said = steamSays()
  const lines = logLines(new RegExp(`${id}|steam://|watch|launch`, 'i')).filter((l) => !/BLANKPROBE/.test(l))
  const fresh = lines.slice(told).map((l) => l.slice(0, 260))
  told = lines.length
  if (Object.keys(changed).length || said.length || fresh.length) log({ at: new Date().toTimeString().slice(0, 8), ...changed, ...(said.length && { steam: said }), ...(fresh.length && { gamelib: fresh }) })
  last = now
}
