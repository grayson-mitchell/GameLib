// LIVE-CHECKS E1 to E4, E7 and E11 on Windows: a person uninstalls a Steam game, and this writes down what changes, and when.
// It only reads, but for `prepare`, which gives the game settings in GameLib, so that there is a file to erase.
// Usage: node uninstall-watch.mjs prepare <appId> | node uninstall-watch.mjs watch <appId> <minutes>
import { execFileSync } from 'node:child_process'
import { existsSync, readFileSync, statSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { page, sleep } from './drive.mjs'
import { log, logLines, markLog, set } from './games.mjs'

const [part, id, minutes] = process.argv.slice(2)
if (!/^\d+$/.test(id ?? '')) throw new Error('give the app id')
const steam = execFileSync('reg', ['query', 'HKCU\\Software\\Valve\\Steam', '/v', 'SteamPath'], { encoding: 'utf8' }).match(/REG_SZ\s+(.*?)\s*$/m)[1]
const libraries = () => [...readFileSync(`${steam}/steamapps/libraryfolders.vdf`, 'utf8').matchAll(/"path"\s+"([^"]+)"/g)].map((m) => `${m[1].replaceAll('\\\\', '/')}/steamapps`)
const manifest = () => libraries().map((l) => `${l}/appmanifest_${id}.acf`).find((f) => existsSync(f))
const settingsFile = join(process.env.APPDATA, 'gamelib', 'GamesConfig', `${id}.json`)
const steamLog = `${steam}/logs/console_log.txt`

if (part === 'prepare') {
  await set(id, { launcherArgs: '-e1' })
  log({ prepared: id, settingsFile: existsSync(settingsFile) })
  process.exit(0)
}

let folder
let logSize = statSync(steamLog).size
const look = async () => {
  const m = manifest()
  // Steam takes the manifest away first or last, so the folder's name is kept.
  if (m) folder = `${dirname(m)}/common/${readFileSync(m, 'utf8').match(/"installdir"\s+"([^"\\/]+)"/)?.[1]}`
  const files = { manifest: !!m, state: m && readFileSync(m, 'utf8').match(/"StateFlags"\s+"(\d+)"/)?.[1], folder: !!folder && existsSync(folder), settings: existsSync(settingsFile) }
  const gamelib = await page(async (id) => {
    const shown = (x) => x.offsetParent !== null || getComputedStyle(x).position === 'fixed'
    return {
      route: location.hash,
      installed: !!(await window.api.getGameInfo(id, 'steam'))?.is_installed,
      button: document.querySelector('button.mainBtn')?.innerText.trim(),
      boxes: [...document.querySelectorAll('[role=dialog], dialog')].filter(shown).map((x) => x.innerText.replace(/\s*\n\s*/g, ' | ').slice(0, 400)),
      notices: [...document.querySelectorAll('.noticeStack')].map((x) => x.innerText.replace(/\s*\n\s*/g, ' | ')).join(' || '),
    }
  }, id).catch((e) => ({ error: String(e) }))
  return { ...files, ...gamelib }
}
const steamSays = () => {
  const text = readFileSync(steamLog)
  const fresh = text.subarray(logSize).toString('utf8')
  logSize = text.length
  return fresh.split(/\r?\n/).filter((l) => l.includes(id) || /uninstall/i.test(l))
}

markLog()
let last = {}
let told = 0
for (const end = Date.now() + Number(minutes ?? 5) * 60000; Date.now() < end; await sleep(300)) {
  const now = await look()
  const changed = Object.fromEntries(Object.entries(now).filter(([k, v]) => JSON.stringify(v) !== JSON.stringify(last[k])))
  const said = steamSays()
  const lines = logLines(/uninstall|reconcile.*uninstalling: [^n]|removed|did not|didn't/i)
  const fresh = lines.slice(told).map((l) => l.slice(0, 220))
  told = lines.length
  if (Object.keys(changed).length || said.length || fresh.length) log({ at: new Date().toTimeString().slice(0, 8), ...changed, ...(said.length && { steam: said }), ...(fresh.length && { gamelib: fresh }) })
  last = now
}
